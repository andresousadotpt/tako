use std::os::fd::AsFd;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use tako_protocol::file::FileSearchTextResult;
use tako_protocol::frame::{Frame, FrameError, MAX_LINE_BYTES};
use tako_protocol::terminal::AppCheckCode;
use tako_protocol::types::{ClientKind, Empty, HelloParams, HelloResult, StopReason};
use tako_protocol::{Message, PROTOCOL, Request, Response, RpcError, VERSION, method};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until};

use crate::activity_methods;
use crate::app_check::{AppGate, Program, SentBefore};
use crate::arm_file_methods;
use crate::arm_methods;
use crate::arm_off_methods;
use crate::ask_methods;
use crate::attach_methods::{self, Caller};
use crate::bot_memory_methods;
use crate::bot_methods;
use crate::business_knowledge_methods;
use crate::clients::{self, ConnectionId, Outbox};
use crate::comeback_methods;
use crate::daemon::Daemon;
use crate::definition_methods;
use crate::diff_methods;
use crate::file_methods;
use crate::first_commit_methods;
use crate::folder_methods;
use crate::framing::read_frame;
use crate::ghost_prediction_methods;
use crate::git_host_methods;
use crate::index_methods;
use crate::language_server_methods;
use crate::language_servers::NewestSymbolSearch;
use crate::learner_methods;
use crate::learning;
use crate::learning_session;
use crate::learning_session_methods;
use crate::loop_change_methods;
use crate::loop_methods;
use crate::mcp;
use crate::mcp_methods;
use crate::mode_methods;
use crate::note_methods;
use crate::notification_methods;
use crate::only_holder::close_unless_only_holder;
use crate::params::field;
use crate::peer;
use crate::practice_methods;
use crate::progress_methods;
use crate::pull_request_methods;
use crate::pull_request_story;
use crate::repo_methods;
use crate::repo_settings_methods;
use crate::rule_methods;
use crate::save_as_methods;
use crate::schedule_methods;
use crate::secrets::SecretCall;
use crate::session_delete;
use crate::session_methods;
use crate::storage;
use crate::story_methods;
use crate::task_methods;
use crate::terminal_methods::{self, AttachRequest};
use crate::text_search_methods::TextSearches;
use crate::trust_methods;
use crate::usage_methods;
use crate::worktree_methods;
use crate::{agent_catalog_methods, agent_fetch, agent_methods};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitingHello,
    Mismatched,
    Ready,
}

pub async fn serve_connection(daemon: Arc<Daemon>, stream: UnixStream) {
    if !is_allowed(&daemon, &stream) {
        return;
    }
    let Some(stream) = close_unless_only_holder(stream).await else {
        return;
    };
    let process = process_of(&stream);
    let (read_half, write_half) = stream.into_split();
    let (outbox, lines) = mpsc::unbounded_channel();
    let writer = tokio::spawn(write_lines(write_half, lines));
    let mut reader = BufReader::new(read_half);
    let mut connection = Connection {
        id: daemon.next_connection_id(),
        process,
        daemon: Arc::clone(&daemon),
        outbox,
        phase: Phase::AwaitingHello,
        program: Program::App,
        gate: gate_for(Program::App, &daemon),
        text_searches: TextSearches::default(),
        symbol_search: NewestSymbolSearch::default(),
    };
    let attach = connection.run(&mut reader).await;
    attach_methods::unlock_ended(&daemon);
    daemon.forget(connection.id);
    language_server_methods::connection_ended(&daemon, connection.id);
    ghost_prediction_methods::connection_ended(&daemon);
    drop(connection);
    let Ok(mut writer) = writer.await else {
        return;
    };
    match attach {
        Some(attach) => terminal_methods::hand_over(&daemon, attach, reader, writer),
        None => {
            let _ = writer.shutdown().await;
        }
    }
}

fn gate_for(program: Program, daemon: &Daemon) -> AppGate {
    let config = daemon.config();
    let rule = match program {
        Program::App => &config.app_rule,
        Program::Notifier => &config.notifier_rule,
    };
    AppGate::new(rule.clone(), Arc::clone(&config.system_protection))
}

fn process_of(stream: &UnixStream) -> Option<u32> {
    let process = stream.peer_cred().ok()?.pid()?;
    u32::try_from(process).ok()
}

fn is_allowed(daemon: &Daemon, stream: &UnixStream) -> bool {
    match stream.peer_cred() {
        Ok(peer) if peer::is_same_user(peer.uid(), daemon.config().user_id) => true,
        Ok(peer) => {
            tracing::warn!(
                user = peer.uid(),
                process = ?peer.pid(),
                "refused a connection from another user"
            );
            false
        }
        Err(error) => {
            tracing::warn!(%error, "refused a connection with no peer user");
            false
        }
    }
}

async fn write_lines(
    mut writer: OwnedWriteHalf,
    mut lines: mpsc::UnboundedReceiver<Vec<u8>>,
) -> OwnedWriteHalf {
    while let Some(line) = lines.recv().await {
        if writer.write_all(&line).await.is_err() {
            break;
        }
    }
    writer
}

async fn stopped(stop: &mut watch::Receiver<Option<StopReason>>) {
    let _ = stop.wait_for(Option::is_some).await;
}

struct Connection {
    id: ConnectionId,
    process: Option<u32>,
    daemon: Arc<Daemon>,
    outbox: Outbox,
    phase: Phase,
    program: Program,
    gate: AppGate,
    text_searches: TextSearches,
    symbol_search: NewestSymbolSearch,
}

impl Connection {
    fn caller(&self) -> Caller {
        Caller {
            connection: self.id,
            process: self.process,
        }
    }

    async fn run(&mut self, reader: &mut BufReader<OwnedReadHalf>) -> Option<AttachRequest> {
        let mut stop = self.daemon.subscribe_stop();
        let hello_deadline = Instant::now() + self.daemon.config().hello_timeout;
        loop {
            let frame = tokio::select! {
                frame = read_frame(reader, MAX_LINE_BYTES) => frame,
                () = stopped(&mut stop) => return None,
                () = sleep_until(hello_deadline), if self.phase == Phase::AwaitingHello => {
                    tracing::info!("closed a connection that sent no hello");
                    return None;
                }
            };
            match frame {
                Ok(Frame::Line(line)) => {
                    let attach = self.handle_line(&line, reader).await;
                    if attach.is_some() {
                        return attach;
                    }
                }
                Ok(Frame::Closed) | Err(FrameError::Io(_)) => return None,
                Err(FrameError::TooLong) => {
                    let error = RpcError::invalid_request(format!(
                        "A line is over {MAX_LINE_BYTES} bytes."
                    ));
                    clients::send(&self.outbox, &Response::failure(None, error));
                    return None;
                }
            }
        }
    }

    async fn handle_line(
        &mut self,
        line: &[u8],
        reader: &BufReader<OwnedReadHalf>,
    ) -> Option<AttachRequest> {
        let sent_before = self.gate.note_line(line.len() + 1);
        match Message::parse(line) {
            Ok(Message::Request(request)) => match request.method.as_str() {
                method::APP_CHECK_START | method::APP_CHECK_FINISH => {
                    self.check_app(request, reader).await;
                }
                method => match Program::that_may_call(method) {
                    Some(program) => {
                        let sender = (program, sent_before);
                        return self.handle_checked_request(request, sender, reader);
                    }
                    None => self.handle_request(request),
                },
            },
            Ok(Message::Response(response)) => self.daemon.deliver_reply(self.id, response),
            Ok(Message::Notification(_)) => {}
            Err(error) => clients::send(&self.outbox, &Response::failure(None, error)),
        }
        None
    }

    async fn check_app(&mut self, request: Request, reader: &BufReader<OwnedReadHalf>) {
        let id = request.id;
        if let Err(error) = self.check_phase(&request.method) {
            return self.reply::<Empty>(id, Err(error));
        }
        let read_half: &UnixStream = reader.get_ref().as_ref();
        let socket = read_half.as_fd();
        if request.method == method::APP_CHECK_START {
            let wanted: Option<String> = field(request.params.as_ref(), "method").unwrap_or(None);
            let code = self.gate.send_code(socket, wanted.as_deref()).await;
            return self.reply(id, code.map(|code| AppCheckCode { code }));
        }
        let passed = match field::<String>(request.params.as_ref(), "code") {
            Ok(code) => {
                let bytes_read_ahead = reader.buffer().len();
                self.gate.take_answer(socket, &code, bytes_read_ahead).await
            }
            Err(error) => Err(error),
        };
        self.reply(id, passed.map(|()| Empty {}));
    }

    fn handle_checked_request(
        &mut self,
        request: Request,
        (wanted, sent_before): (Program, SentBefore),
        reader: &BufReader<OwnedReadHalf>,
    ) -> Option<AttachRequest> {
        let read_half: &UnixStream = reader.get_ref().as_ref();
        let admitted = self
            .check_phase(&request.method)
            .and_then(|()| self.check_program(wanted))
            .and_then(|()| self.gate.admit(read_half.as_fd(), sent_before));
        let id = request.id;
        let attach = match admitted {
            Ok(app) if request.method == method::TERMINAL_ATTACH => {
                terminal_methods::attach(&self.daemon, id, app, request.params.as_ref())
            }
            Ok(_) => {
                self.handle_request(request);
                return None;
            }
            Err(error) => Err(error),
        };
        match attach {
            Ok(attach) => Some(attach),
            Err(error) => {
                self.reply::<Empty>(id, Err(error));
                None
            }
        }
    }

    fn check_program(&self, wanted: Program) -> Result<(), RpcError> {
        if self.program == wanted {
            Ok(())
        } else {
            Err(RpcError::only_the_app())
        }
    }

    fn handle_request(&mut self, request: Request) {
        let id = request.id;
        if let Err(error) = self.check_phase(&request.method) {
            self.reply::<Empty>(id, Err(error));
            return;
        }
        let params = request.params.as_ref();
        match request.method.as_str() {
            method::HELLO => self.hello(id, params),
            method::PING => self.reply(id, Ok(Empty {})),
            method::STATUS => self.reply(id, Ok(self.daemon.status())),
            method::QUIT_WHEN_IDLE => {
                self.reply(id, Ok(Empty {}));
                self.daemon.quit_when_idle();
            }
            method::STOP_ALL => {
                self.reply(id, Ok(self.daemon.stop_all_work()));
                self.daemon.stop(StopReason::StopAll);
            }
            method::SESSION_OPEN => self.open_session(id, params),
            method::NOTIFICATION_LISTEN => {
                self.reply(id, Ok(notification_methods::listen(&self.daemon, self.id)));
            }
            method::NOTIFICATION_CLICKED => {
                let clicked = notification_methods::clicked(&self.daemon, params);
                self.reply(id, clicked);
            }
            method::NOTIFICATION_CAN_POST => {
                self.reply(id, Ok(notification_methods::can_post(&self.daemon)));
            }
            method::APP_IN_FRONT => {
                let told = notification_methods::in_front(&self.daemon, self.id, params);
                self.reply(id, told);
            }
            method::SESSION_LIST => self.reply(id, Ok(self.daemon.list_sessions())),
            method::SECRET_SET | method::SECRET_CHECK | method::SECRET_DELETE => {
                self.answer_secret_call(id, &request.method, params);
            }
            method::SETTINGS_GET => self.reply(id, Ok(self.daemon.settings())),
            method::SETTINGS_SET => self.reply(id, self.daemon.set_setting(params)),
            method::REPO_IDENTIFY => self.reply_later(
                id,
                storage::identify_repo(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::REPO_BRANCH => self.reply_later(
                id,
                repo_methods::branch(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::REPO_LIST => self.reply(id, Ok(self.daemon.list_repos())),
            method::REPO_SETTINGS_LIST => {
                self.reply_later(id, repo_settings_methods::list(Arc::clone(&self.daemon)))
            }
            method::REPO_SETTINGS_SET => self.reply_later(
                id,
                repo_settings_methods::set(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::FILE_CHECK => self.reply(id, file_methods::check(&self.daemon, params)),
            method::FILE_FIND => self.reply_later(
                id,
                file_methods::find(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::FILE_SEARCH_TEXT => self.search_text(id, params),
            method::FILEVAULT_CHECK => {
                self.reply_later(id, storage::check_filevault(Arc::clone(&self.daemon)))
            }
            method::DOCS_SEARCH => self.reply_later(
                id,
                index_methods::search_docs(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::CODE_SEARCH => self.reply_later(
                id,
                index_methods::search_code(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_LIST => self.reply_later(
                id,
                note_methods::list(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_GET => self.reply_later(
                id,
                note_methods::get(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_LIST_FILTERS => {
                self.reply_later(id, note_methods::list_filters(Arc::clone(&self.daemon)))
            }
            method::NOTE_CREATE => self.reply_later(
                id,
                note_methods::create(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_FIND_LINKS => self.reply_later(
                id,
                note_methods::find_links(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_LINK => self.reply_later(
                id,
                note_methods::link(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_DELETE => self.reply_later(
                id,
                note_methods::delete(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_RESTORE => self.reply_later(
                id,
                note_methods::restore(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::NOTE_SAVE_ANSWER => self.reply_later(
                id,
                note_methods::save_answer(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::INDEX_STATUS => self.reply(id, Ok(self.daemon.look_at_the_index())),
            method::INDEX_REBUILD => self.reply(id, Ok(self.daemon.rebuild_index())),
            method::INDEX_READ_AGAIN => self.reply(id, self.daemon.read_again(params)),
            method::ARM_FILE_LIST => self.reply_later(
                id,
                arm_file_methods::list(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_FILE_SET_OFF => self.reply_later(
                id,
                arm_off_methods::set_off(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::DEFINITION_CREATE => self.reply_later(
                id,
                definition_methods::create(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_LIST => self.reply_later(id, bot_methods::list(Arc::clone(&self.daemon))),
            method::BOT_RUN => self.reply_later(
                id,
                bot_methods::run(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_SEND => self.reply_later(
                id,
                bot_methods::send(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_ALLOW_AND_RUN => self.reply_later(
                id,
                bot_methods::allow_and_run(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_ANSWER => self.reply_later(
                id,
                bot_methods::answer(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_STOP => self.reply_later(
                id,
                bot_methods::stop(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_SET_ON => self.reply_later(
                id,
                bot_methods::set_on(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_ADD => self.reply_later(
                id,
                bot_methods::add(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_SAVE => self.reply_later(
                id,
                bot_methods::save(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_SET_FACE => self.reply_later(
                id,
                bot_methods::set_face(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_DELETE => self.reply_later(
                id,
                bot_methods::delete(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_MEMORY_CHANGE => self.reply_later(
                id,
                bot_memory_methods::change_fact(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_MEMORY_FORGET => self.reply_later(
                id,
                bot_memory_methods::forget_fact(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_RUNS => self.reply(id, bot_methods::runs(&self.daemon, params)),
            method::BOT_MEMORY_LIST => self.reply_later(
                id,
                bot_memory_methods::list(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_MEMORY_KEEP => self.reply_later(
                id,
                bot_memory_methods::keep(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_MEMORY_DROP => self.reply_later(
                id,
                bot_memory_methods::drop(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BOT_MEMORY_UNDO => self.reply_later(
                id,
                bot_memory_methods::undo(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SANDBOX_CHECK => {
                self.reply_later(id, bot_methods::check_sandbox(Arc::clone(&self.daemon)))
            }
            method::SCHEDULE_LIST => {
                self.reply_later(id, schedule_methods::list(Arc::clone(&self.daemon)))
            }
            method::SCHEDULE_RUNS => self.reply_later(
                id,
                schedule_methods::runs(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCHEDULE_LOG => self.reply_later(
                id,
                schedule_methods::log(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCHEDULE_SAW_RUN => self.reply_later(
                id,
                schedule_methods::saw_run(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCHEDULE_RUN_NOW => self.reply_later(
                id,
                schedule_methods::run_now(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCHEDULE_STOP => self.reply(id, schedule_methods::stop(&self.daemon, params)),
            method::SCHEDULE_SET_ON => self.reply_later(
                id,
                schedule_methods::set_on(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCHEDULE_READ_CRON => {
                self.reply(id, schedule_methods::read_cron(&self.daemon, params));
            }
            method::SCHEDULE_ADD => self.reply_later(
                id,
                schedule_methods::add(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCHEDULE_DELETE => self.reply_later(
                id,
                schedule_methods::delete(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LOOP_LIST => self.reply_later(
                id,
                loop_methods::list(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LOOP_READ => self.reply_later(
                id,
                loop_change_methods::read(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LOOP_CHANGE => self.reply_later(
                id,
                loop_change_methods::change(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::AGENT_LIST => {
                self.reply_later(id, agent_methods::list(Arc::clone(&self.daemon)))
            }
            method::AGENT_FETCH => self.reply_later(
                id,
                agent_fetch::fetch(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::AGENT_STOP_FETCH => {
                self.reply(id, agent_fetch::stop_fetch(&self.daemon, params))
            }
            method::AGENT_REMOVE => self.reply_later(
                id,
                agent_catalog_methods::remove(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::AGENT_USED_BY => self.reply_later(
                id,
                agent_catalog_methods::used_by(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::AGENT_CATALOG => {
                self.reply_later(id, agent_catalog_methods::catalog(Arc::clone(&self.daemon)))
            }
            method::TASK_CHANGE_PLAN => self.reply_later(
                id,
                task_methods::change_plan(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_START => self.reply_later(
                id,
                task_methods::start(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_GO_ON => self.reply_later(
                id,
                task_methods::go_on(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_ANSWER => self.reply(id, learning::answer(&self.daemon, params)),
            method::TASK_EXPLAIN => self.reply(id, learning::explain_back(&self.daemon, params)),
            method::TASK_BLANK => self.reply_later(
                id,
                learning::answer_blank(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_PRETEST => self.reply_later(
                id,
                learning_session::answer_pretest(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_TRACE => self.reply_later(
                id,
                learning_session::answer_trace(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_TIME => {
                self.reply(id, learning_session::count_time(&self.daemon, params));
            }
            method::TASK_DUE => self.reply_later(
                id,
                learning_session::end_due_items(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TASK_RETRO => self.reply(id, learning::answer_retro(&self.daemon, params)),
            method::TASK_CLOSE_COMPARE => {
                self.reply(id, learning::close_compare(&self.daemon, params))
            }
            method::TERMINAL_OPEN => self.reply_later(
                id,
                terminal_methods::open(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::TERMINAL_LIST => self.reply(id, terminal_methods::list(&self.daemon, params)),
            method::TERMINAL_RESIZE => {
                self.reply(id, terminal_methods::resize(&self.daemon, params))
            }
            method::TERMINAL_SET_COLORS => {
                self.reply(id, terminal_methods::set_colors(&self.daemon, params))
            }
            method::TERMINAL_CLEAR => self.reply(id, terminal_methods::clear(&self.daemon, params)),
            method::TERMINAL_CLOSE => self.reply(id, terminal_methods::close(&self.daemon, params)),
            method::LANGUAGE_SERVER_OPEN => {
                let opened = language_server_methods::open(&self.daemon, self.id, params);
                self.reply_later(id, language_server_methods::state(opened));
            }
            method::LANGUAGE_SERVER_EDIT => {
                self.reply(id, language_server_methods::edit(&self.daemon, params))
            }
            method::LANGUAGE_SERVER_SAVE => {
                self.reply(id, language_server_methods::save(&self.daemon, params))
            }
            method::LANGUAGE_SERVER_CLOSE => {
                self.reply(id, language_server_methods::close(&self.daemon, params))
            }
            method::LANGUAGE_SERVER_PLACES => {
                let asked = language_server_methods::ask_places(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::places(daemon, asked));
            }
            method::LANGUAGE_SERVER_HOVER => {
                let asked = language_server_methods::ask_hover(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::hover(daemon, asked));
            }
            method::LANGUAGE_SERVER_SAME_SYMBOL => {
                let asked = language_server_methods::ask_same_symbol(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::same_symbol(daemon, asked));
            }
            method::LANGUAGE_SERVER_SYMBOLS => {
                let asked = language_server_methods::ask_symbols(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::symbols(daemon, asked));
            }
            method::LANGUAGE_SERVER_FIND_SYMBOLS => {
                let newest = &mut self.symbol_search;
                let search = language_server_methods::search_symbols(&self.daemon, newest, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::found_symbols(daemon, search));
            }
            method::LANGUAGE_SERVER_COMPLETE => {
                let asked = language_server_methods::ask_completion(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::completion(daemon, asked));
            }
            method::LANGUAGE_SERVER_COMPLETION_DOCS => {
                let asked = language_server_methods::ask_completion_docs(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::completion_docs(daemon, asked));
            }
            method::LANGUAGE_SERVER_SIGNATURE => {
                let asked = language_server_methods::ask_signature(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::signature(daemon, asked));
            }
            method::LANGUAGE_SERVER_FIXES => {
                let asked = language_server_methods::ask_fixes(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::fixes(daemon, asked));
            }
            method::LANGUAGE_SERVER_CAN_RENAME => {
                let asked = language_server_methods::ask_can_rename(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::can_rename(daemon, asked));
            }
            method::LANGUAGE_SERVER_MAKE_EDITS => {
                let asked = language_server_methods::ask_edits(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::edits(daemon, asked));
            }
            method::LANGUAGE_SERVER_CALLS => {
                let asked = language_server_methods::ask_calls(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::calls(daemon, asked));
            }
            method::LANGUAGE_SERVER_COLORS => {
                let asked = language_server_methods::ask_colors(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::colors(daemon, asked));
            }
            method::LANGUAGE_SERVER_HINTS => {
                let asked = language_server_methods::ask_hints(&self.daemon, params);
                let daemon = Arc::clone(&self.daemon);
                self.reply_later(id, language_server_methods::hints(daemon, asked));
            }
            method::GHOST_PREDICTION_ASK => self.reply_later(
                id,
                ghost_prediction_methods::ask(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LANGUAGE_SERVER_CHOICES => self.reply_later(
                id,
                language_server_methods::choices(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LANGUAGE_SERVER_CHOOSE => self.reply_later(
                id,
                language_server_methods::choose(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LANGUAGE_SERVER_CHOICES_IN_A_REPO => self.reply_later(
                id,
                language_server_methods::choices_in_a_repo(
                    Arc::clone(&self.daemon),
                    params.cloned(),
                ),
            ),
            method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO => self.reply_later(
                id,
                language_server_methods::choose_in_a_repo(
                    Arc::clone(&self.daemon),
                    params.cloned(),
                ),
            ),
            method::LANGUAGE_SERVER_START => {
                let started = language_server_methods::start(&self.daemon, params);
                self.reply_later(id, language_server_methods::state(started));
            }
            method::ERROR_ASK => self.reply_later(
                id,
                ask_methods::ask(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_START => self.reply_later(
                id,
                arm_methods::start(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_PROMPT => self.reply_later(
                id,
                arm_methods::prompt(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_CANCEL => self.reply(id, arm_methods::cancel(&self.daemon, params)),
            method::ARM_HISTORY => self.reply_later(
                id,
                arm_methods::history(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_STOP => self.reply_later(
                id,
                arm_methods::stop(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_START_AGAIN => self.reply_later(
                id,
                comeback_methods::start_again(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::ARM_ATTACH => self.reply_later(
                id,
                attach_methods::attach(Arc::clone(&self.daemon), self.caller(), params.cloned()),
            ),
            method::ARM_CLI_STARTED => self.reply(
                id,
                attach_methods::cli_started(&self.daemon, self.id, params),
            ),
            method::ARM_DETACH => self.reply_later(
                id,
                attach_methods::detach(Arc::clone(&self.daemon), self.id, params.cloned()),
            ),
            method::ACTIVITY_LIST => self.reply(id, activity_methods::list(&self.daemon, params)),
            method::LEARNER_AREA => self.reply_later(
                id,
                learner_methods::area(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNER_REPOS => {
                self.reply_later(id, learner_methods::repos(Arc::clone(&self.daemon)));
            }
            method::LEARNER_GRAPH => self.reply_later(
                id,
                learner_methods::graph(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNER_REPLAY => {
                self.reply_later(id, learner_methods::replay(Arc::clone(&self.daemon)));
            }
            method::LEARNER_MAP => self.reply_later(
                id,
                learner_methods::map(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNER_KNOW => self.reply_later(
                id,
                learner_methods::know(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNER_CLEAR => self.reply_later(
                id,
                learner_methods::clear(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNER_READ => self.reply(id, learner_methods::read(&self.daemon, params)),
            method::LEARNER_WROTE => self.reply(id, learner_methods::wrote(&self.daemon, params)),
            method::LEARNING_SUGGEST => self.reply_later(
                id,
                learning_session_methods::suggest(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNING_DISMISS => {
                self.reply(id, learning_session_methods::dismiss(&self.daemon, params));
            }
            method::PROGRESS_MONTH => {
                self.reply_later(id, progress_methods::month(Arc::clone(&self.daemon)));
            }
            method::PRACTICE_LIST => {
                self.reply_later(id, practice_methods::list(Arc::clone(&self.daemon)));
            }
            method::PRACTICE_ANSWER => self.reply_later(
                id,
                practice_methods::answer(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PRACTICE_OFFER => self.reply_later(
                id,
                practice_methods::offer(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PRACTICE_QUICK_ITEM => self.reply_later(
                id,
                practice_methods::quick_item(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PRACTICE_SKIP => self.reply_later(
                id,
                practice_methods::skip(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PRACTICE_STOP_TEST => {
                self.reply(id, practice_methods::stop_test(&self.daemon, params));
            }
            method::PRACTICE_SET_ASIDE => self.reply_later(
                id,
                practice_methods::set_aside(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PRACTICE_SOURCE => self.reply_later(
                id,
                practice_methods::source(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PRACTICE_OPEN_DRILL => self.reply_later(
                id,
                practice_methods::open_drill(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::LEARNER_DEBT => self.reply(id, Ok(learner_methods::debt(&self.daemon))),
            method::LEARNER_REMINDER => {
                self.reply(id, learner_methods::reminder(&self.daemon, params))
            }
            method::LEARNER_REMINDED => {
                self.reply(id, learner_methods::reminded(&self.daemon, params))
            }
            method::LEARNER_STATE => self.reply(id, Ok(learner_methods::state(&self.daemon))),
            method::LEARNER_RESET => self.reply(id, learner_methods::reset(&self.daemon)),
            method::BUSINESS_KNOWLEDGE_LIST => {
                self.reply(id, business_knowledge_methods::list(&self.daemon, params))
            }
            method::BUSINESS_KNOWLEDGE_FIND => self.reply_later(
                id,
                business_knowledge_methods::find(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::BUSINESS_KNOWLEDGE_KEEP => {
                self.reply(id, business_knowledge_methods::keep(&self.daemon, params))
            }
            method::BUSINESS_KNOWLEDGE_TAKE_BACK => self.reply(
                id,
                business_knowledge_methods::take_back(&self.daemon, params),
            ),
            method::USAGE_LOG_SUM => self.reply(id, usage_methods::sum(&self.daemon, params)),
            method::SESSION_GET => self.reply(id, session_methods::get(&self.daemon, params)),
            method::SESSION_ADD_FOLDER => self.reply_later(
                id,
                session_methods::add_folder(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SESSION_SET_MODE => self.reply_later(
                id,
                mode_methods::set_session_mode(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SESSION_SET_MODEL => {
                self.reply(id, session_methods::set_model(&self.daemon, params))
            }
            method::SESSION_RENAME => self.reply(id, session_methods::rename(&self.daemon, params)),
            method::SESSION_STOP => self.reply_later(
                id,
                arm_methods::stop_session(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PERMISSION_ANSWER => {
                self.reply(id, arm_methods::answer_permission(&self.daemon, params))
            }
            method::PERMISSION_LIST => {
                self.reply(id, arm_methods::list_permissions(&self.daemon, params))
            }
            method::REPO_TRUST_GET => self.reply_later(
                id,
                trust_methods::get(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::REPO_TRUST_GET_FILE => self.reply_later(
                id,
                trust_methods::get_file(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::REPO_TRUST_SET => self.reply_later(
                id,
                trust_methods::set(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PERMISSION_RULE_LIST => {
                self.reply(id, rule_methods::list(&self.daemon, params))
            }
            method::PERMISSION_RULE_ADD => self.reply(id, rule_methods::add(&self.daemon, params)),
            method::PERMISSION_RULE_REMOVE => {
                self.reply(id, rule_methods::remove(&self.daemon, params))
            }
            method::MCP_SERVER_LIST => self.reply_later(
                id,
                mcp_methods::list(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_ADD => self.reply_later(
                id,
                mcp_methods::add(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_REMOVE => self.reply_later(
                id,
                mcp_methods::remove(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_COPY => self.reply_later(
                id,
                mcp_methods::copy(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_ADD_TO_AGENT => self.reply_later(
                id,
                mcp_methods::add_to_agent(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_REPORT_SIGN_IN => self.reply_later(
                id,
                mcp_methods::report_sign_in(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_SIGN_IN => self.reply_later(
                id,
                mcp_methods::sign_in(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::MCP_SERVER_RECONNECT => self.reply_later(
                id,
                mcp_methods::reconnect(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SESSION_DELETE => self.reply_later(
                id,
                session_delete::delete(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::STORY_GET => self.reply_later(
                id,
                story_methods::get(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::FOLDER_UNDO => self.reply_later(
                id,
                folder_methods::undo(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::FOLDER_REDO => self.reply_later(
                id,
                folder_methods::redo(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::REPO_FIRST_COMMIT => self.reply_later(
                id,
                first_commit_methods::first_commit(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::REPO_MAKE => self.reply_later(
                id,
                first_commit_methods::make(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::SCRATCH_SAVE_AS => self.reply_later(
                id,
                save_as_methods::save_as(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::DIFF_GET => self.reply_later(
                id,
                diff_methods::get(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::GIT_HOST_CHECK => self.reply_later(
                id,
                git_host_methods::check(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::GIT_HOST_SET => self.reply_later(
                id,
                git_host_methods::set(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_GET => self.reply_later(
                id,
                pull_request_methods::get(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_CHECK_ENDED => self.reply_later(
                id,
                pull_request_methods::check_ended(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_EDIT => self.reply_later(
                id,
                pull_request_methods::edit(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_OPEN => self.reply_later(
                id,
                pull_request_methods::open(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_CHECK_SUMMARY => self.reply_later(
                id,
                pull_request_methods::check_summary(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_STOP_CHECK => self.reply_later(
                id,
                pull_request_methods::stop_check(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_KEEP_WORKTREE => self.reply_later(
                id,
                pull_request_methods::keep_worktree(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_DELETE_WORKTREE => self.reply_later(
                id,
                pull_request_methods::delete_worktree(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::PULL_REQUEST_READ => {
                self.reply(id, pull_request_story::read(&self.daemon, params));
            }
            method::PULL_REQUEST_READ_AGAIN => {
                self.reply(id, pull_request_story::read_again(&self.daemon, params));
            }
            method::PULL_REQUEST_SHOW_NEW_COMMITS => self.reply_later(
                id,
                pull_request_story::show_new_commits(Arc::clone(&self.daemon), params.cloned()),
            ),
            method::WORKTREE_WATCH => self.reply_later(
                id,
                worktree_methods::watch(Arc::clone(&self.daemon), self.id, params.cloned()),
            ),
            other => self.reply::<Empty>(id, Err(RpcError::method_not_found(other))),
        }
    }

    fn check_phase(&self, method: &str) -> Result<(), RpcError> {
        let allowed = match self.phase {
            Phase::AwaitingHello => method == method::HELLO,
            Phase::Mismatched => method::is_stable_core(method),
            Phase::Ready => true,
        };
        if allowed {
            Ok(())
        } else {
            Err(RpcError::hello_first())
        }
    }

    fn hello(&mut self, id: u64, params: Option<&Value>) {
        let hello = match read_hello(params) {
            Ok(hello) => hello,
            Err(error) => return self.reply::<Empty>(id, Err(error)),
        };
        self.becomes(Program::of(hello.client));
        let protocol_matches = hello.protocol == PROTOCOL;
        self.phase = if protocol_matches {
            Phase::Ready
        } else {
            Phase::Mismatched
        };
        let to_show =
            self.daemon
                .register(self.id, hello.client, protocol_matches, self.outbox.clone());
        if protocol_matches {
            self.reply(id, Ok(hello_result()));
        } else {
            let error = RpcError::protocol_mismatch(hello.protocol, self.daemon.mismatch_data());
            self.reply::<Empty>(id, Err(error));
        }
        if let Some(wanted) = to_show {
            let daemon = Arc::clone(&self.daemon);
            tokio::spawn(async move { daemon.show_in_app(wanted).await });
        }
    }

    fn becomes(&mut self, program: Program) {
        if self.program != program {
            self.program = program;
            self.gate = gate_for(program, &self.daemon);
        }
    }

    fn open_session(&self, id: u64, params: Option<&Value>) {
        let opening = session_methods::open(Arc::clone(&self.daemon), params.cloned());
        self.reply_later(id, opening);
    }

    fn search_text(&mut self, id: u64, params: Option<&Value>) {
        let search = match self.text_searches.next(&self.daemon, params) {
            Ok(search) => search,
            Err(error) => return self.reply::<Empty>(id, Err(error)),
        };
        let outbox = self.outbox.clone();
        tokio::task::spawn_blocking(move || match search.compile() {
            Ok(search) => {
                send_reply(&outbox, id, Ok(FileSearchTextResult { search: search.id }));
                search.run(&outbox);
            }
            Err(error) => send_reply::<Empty>(&outbox, id, Err(error)),
        });
    }

    fn answer_secret_call(&self, id: u64, method: &str, params: Option<&Value>) {
        let call = match SecretCall::read(method, params) {
            Ok(call) => call,
            Err(error) => return self.reply::<Empty>(id, Err(error)),
        };
        let store = Arc::clone(&self.daemon.config().secrets);
        let outbox = self.outbox.clone();
        let daemon = Arc::clone(&self.daemon);
        tokio::spawn(async move {
            let changes_store = call.changes_store();
            let result = call.run(store).await;
            let changed = changes_store && result.is_ok();
            send_reply(&outbox, id, result);
            if changed {
                mcp::yours::notify_changed(&daemon).await;
            }
        });
    }

    fn reply<T: Serialize>(&self, id: u64, result: Result<T, RpcError>) {
        send_reply(&self.outbox, id, result);
    }

    fn reply_later<T: Serialize>(
        &self,
        id: u64,
        result: impl Future<Output = Result<T, RpcError>> + Send + 'static,
    ) {
        let outbox = self.outbox.clone();
        tokio::spawn(async move { send_reply(&outbox, id, result.await) });
    }
}

fn read_hello(params: Option<&Value>) -> Result<HelloParams, RpcError> {
    Ok(HelloParams {
        protocol: field(params, "protocol")?,
        client: field::<ClientKind>(params, "client")?,
        version: field(params, "version")?,
    })
}

fn hello_result() -> HelloResult {
    HelloResult {
        protocol: PROTOCOL,
        version: VERSION.to_string(),
        pid: std::process::id(),
    }
}

fn send_reply<T: Serialize>(outbox: &Outbox, id: u64, result: Result<T, RpcError>) {
    let response = match result.and_then(to_result) {
        Ok(value) => Response::success(id, value),
        Err(error) => Response::failure(Some(id), error),
    };
    clients::send(outbox, &response);
}

fn to_result<T: Serialize>(result: T) -> Result<Value, RpcError> {
    serde_json::to_value(result).map_err(|error| RpcError::internal(error.to_string()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use std::io::{Read, Write};
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream as BlockingStream;

    use tako_protocol::frame;

    use super::*;
    use crate::config::Config;

    async fn answer_to_ping(is_held_twice: bool) -> String {
        let daemon = Arc::new(Daemon::new(Config::new(PathBuf::from("/unused"))));
        let (mut client, accepted) = BlockingStream::pair().unwrap();
        let _copy = is_held_twice.then(|| accepted.try_clone().unwrap());
        let ping = frame::encode_line(&Request::new(1, method::PING, None)).unwrap();
        client.write_all(&ping).unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        accepted.set_nonblocking(true).unwrap();
        serve_connection(daemon, UnixStream::from_std(accepted).unwrap()).await;
        let mut answer = String::new();
        client.read_to_string(&mut answer).unwrap();
        answer
    }

    #[tokio::test]
    async fn takod_answers_only_as_the_only_holder_of_its_end() {
        assert!(answer_to_ping(false).await.contains("\"id\":1"));
        #[cfg(target_os = "macos")]
        assert_eq!(answer_to_ping(true).await, "");
    }
}
