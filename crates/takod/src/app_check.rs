use std::io;
use std::mem;
use std::os::fd::BorrowedFd;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use subtle::ConstantTimeEq;
use tako_platform::caller::{AuditToken, SocketEnd, waiting_bytes};
use tako_platform::system_protection::SystemProtection;
use tako_protocol::types::ClientKind;
use tako_protocol::{RpcError, method};

use crate::only_holder::becomes_true;

#[cfg(debug_assertions)]
mod development;
mod refusal;

use refusal::Refusal;

const CODE_BYTES: usize = 32;
const TEAM_ID_CHARACTERS: usize = 10;
const APP_BUNDLE_ID: &str = "io.github.andresousadotpt.tako";
const NOTIFIER_BUNDLE_ID: &str = "io.github.andresousadotpt.tako.notifier";
const TEAM_ID: Option<&str> = option_env!("TAKO_TEAM_ID");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    App,
    Notifier,
}

impl Program {
    pub fn of(client: ClientKind) -> Program {
        match client {
            ClientKind::Notifier => Program::Notifier,
            ClientKind::App | ClientKind::Cli | ClientKind::Test => Program::App,
        }
    }

    pub fn that_may_call(method: &str) -> Option<Program> {
        if method::is_only_for_the_notifier(method) {
            Some(Program::Notifier)
        } else {
            method::is_only_for_the_app(method).then_some(Program::App)
        }
    }

    fn bundle_id(self) -> &'static str {
        match self {
            Program::App => APP_BUNDLE_ID,
            Program::Notifier => NOTIFIER_BUNDLE_ID,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppRule {
    Signed {
        requirement: String,
    },
    #[cfg(debug_assertions)]
    Development(std::path::PathBuf),
    #[cfg(debug_assertions)]
    InBuildFolder,
    #[cfg(debug_assertions)]
    ThisProcess,
    NoProgram,
}

impl AppRule {
    pub fn of_this_build(program: Program) -> AppRule {
        match TEAM_ID {
            Some(team) => AppRule::signed_by(team, program),
            None => AppRule::without_signature(program),
        }
    }

    fn signed_by(team: &str, program: Program) -> AppRule {
        let is_team_id = team.len() == TEAM_ID_CHARACTERS
            && team.bytes().all(|byte| byte.is_ascii_alphanumeric());
        if !is_team_id {
            return AppRule::NoProgram;
        }
        let bundle_id = program.bundle_id();
        AppRule::Signed {
            requirement: format!(
                r#"anchor apple generic and identifier "{bundle_id}" and certificate leaf[subject.OU] = "{team}""#
            ),
        }
    }

    #[cfg(debug_assertions)]
    fn without_signature(program: Program) -> AppRule {
        development::next_to_takod(program)
    }

    #[cfg(not(debug_assertions))]
    fn without_signature(_: Program) -> AppRule {
        AppRule::NoProgram
    }

    fn check(&self, caller: &AuditToken) -> Result<(), Refusal> {
        match self {
            AppRule::Signed { requirement } => {
                caller.meets(requirement)?;
                if caller.runs_only_signed_code()? {
                    Ok(())
                } else {
                    Err(Refusal::because(
                        "the app's process can hold code from another program",
                    ))
                }
            }
            #[cfg(debug_assertions)]
            AppRule::Development(app) => development::check_app(caller, app),
            #[cfg(debug_assertions)]
            AppRule::InBuildFolder => Err(Refusal::NotTheDevelopmentApp(
                "takod runs from a build folder",
            )),
            #[cfg(debug_assertions)]
            AppRule::ThisProcess => development::check_this_process(caller),
            AppRule::NoProgram => Err(Refusal::because(
                "this build has no app that may use terminals",
            )),
        }
    }
}

enum Stage {
    NotChecked,
    CodeSent { caller: AuditToken, code: String },
    IsApp(AuditToken),
}

pub struct AppGate {
    rule: AppRule,
    system_protection: Arc<dyn SystemProtection>,
    stage: Stage,
    bytes_sent_too_early: usize,
}

impl AppGate {
    pub fn new(rule: AppRule, system_protection: Arc<dyn SystemProtection>) -> AppGate {
        AppGate {
            rule,
            system_protection,
            stage: Stage::NotChecked,
            bytes_sent_too_early: 0,
        }
    }

    pub fn note_line(&mut self, bytes: usize) -> SentBefore {
        let was_early = self.bytes_sent_too_early > 0;
        self.bytes_sent_too_early = self.bytes_sent_too_early.saturating_sub(bytes);
        SentBefore(was_early)
    }

    pub async fn send_code(
        &mut self,
        socket: BorrowedFd<'_>,
        wanted: Option<&str>,
    ) -> Result<String, RpcError> {
        self.stage = Stage::NotChecked;
        let caller = AuditToken::of_last_caller(socket).map_err(refuse)?;
        let caller_end = SocketEnd::of_caller(socket).map_err(refuse)?;
        let rule = self.rule.clone();
        let system_protection = Arc::clone(&self.system_protection);
        let when_off = Refusal::without_system_protection(wanted);
        tokio::task::spawn_blocking(move || {
            check_program(&rule, &caller, caller_end)?;
            require_system_protection(&*system_protection, when_off)
        })
        .await
        .map_err(|error| Refusal::from(io::Error::other(error)))
        .flatten()
        .map_err(|error| refuse_caller(&caller, error))?;
        let code = new_code().map_err(refuse)?;
        self.stage = Stage::CodeSent {
            caller,
            code: code.clone(),
        };
        Ok(code)
    }

    pub async fn take_answer(
        &mut self,
        socket: BorrowedFd<'_>,
        answer: &str,
        bytes_read_ahead: usize,
    ) -> Result<(), RpcError> {
        let Stage::CodeSent { caller, code } = mem::replace(&mut self.stage, Stage::NotChecked)
        else {
            return Err(refuse(Refusal::because("no code was sent")));
        };
        require_same_caller(socket, &caller)?;
        if !bool::from(code.as_bytes().ct_eq(answer.as_bytes())) {
            return Err(refuse_caller(
                &caller,
                Refusal::because("the code is wrong"),
            ));
        }
        let app_end = SocketEnd::of_caller(socket).map_err(refuse)?;
        if !becomes_true(|| caller.is_only_holder_of(app_end)).await {
            return Err(refuse_caller(
                &caller,
                Refusal::because("the app isn't the only holder of its connection"),
            ));
        }
        let waiting = waiting_bytes(socket).map_err(refuse)?;
        self.bytes_sent_too_early = bytes_read_ahead.saturating_add(waiting);
        self.stage = Stage::IsApp(caller);
        Ok(())
    }

    pub fn admit(
        &self,
        socket: BorrowedFd<'_>,
        SentBefore(was_early): SentBefore,
    ) -> Result<AuditToken, RpcError> {
        let Stage::IsApp(caller) = &self.stage else {
            return Err(refuse(Refusal::because("the caller isn't checked yet")));
        };
        require_same_caller(socket, caller)?;
        if was_early {
            return Err(refuse_caller(
                caller,
                Refusal::because("the request came before the check was done"),
            ));
        }
        Ok(*caller)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SentBefore(bool);

fn check_program(
    rule: &AppRule,
    caller: &AuditToken,
    caller_end: SocketEnd,
) -> Result<(), Refusal> {
    rule.check(caller)?;
    if caller.has_as_standard_stream(caller_end)? {
        return Err(Refusal::because(
            "the connection is the app's input or output",
        ));
    }
    Ok(())
}

fn require_system_protection(
    protection: &dyn SystemProtection,
    when_off: Refusal,
) -> Result<(), Refusal> {
    if protection.is_on()? {
        Ok(())
    } else {
        Err(when_off)
    }
}

fn require_same_caller(socket: BorrowedFd<'_>, expected: &AuditToken) -> Result<(), RpcError> {
    let caller = AuditToken::of_last_caller(socket).map_err(refuse)?;
    if caller == *expected {
        Ok(())
    } else {
        Err(refuse_caller(
            &caller,
            Refusal::because("the caller changed"),
        ))
    }
}

fn new_code() -> io::Result<String> {
    let mut bytes = [0; CODE_BYTES];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn refuse(refusal: impl Into<Refusal>) -> RpcError {
    let refusal = refusal.into();
    tracing::warn!(%refusal, "refused a request only the app may send");
    refusal.answer()
}

fn refuse_caller(caller: &AuditToken, refusal: Refusal) -> RpcError {
    tracing::warn!(process = caller.process_id(), %refusal, "refused a request only the app may send");
    refusal.answer()
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;

    use tako_protocol::code;
    use tako_testkit::FixedSystemProtection;

    use super::*;

    fn run<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn gate(rule: AppRule) -> AppGate {
        AppGate::new(rule, Arc::new(FixedSystemProtection::On))
    }

    fn gate_for_this_program() -> AppGate {
        gate(AppRule::ThisProcess)
    }

    fn connection_with_one_byte() -> (UnixStream, UnixStream) {
        let (mut ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(b"a").unwrap();
        ours.read_exact(&mut [0; 1]).unwrap();
        (ours, theirs)
    }

    fn assert_refused<T>(result: Result<T, RpcError>) {
        assert_eq!(result.err().unwrap().code, code::ONLY_THE_APP);
    }

    #[test]
    fn a_signed_rule_needs_a_real_team_id() {
        let AppRule::Signed { requirement } = AppRule::signed_by("ABCDE12345", Program::App) else {
            panic!("a team ID gives a signed rule");
        };
        let app = format!(r#"identifier "{APP_BUNDLE_ID}""#);
        assert!(requirement.contains(&app) && requirement.contains("ABCDE12345"));
        for team in ["", "ABC", "ABCDE1234\"", "ABCDE123456"] {
            let rule = AppRule::signed_by(team, Program::App);
            assert_eq!(rule, AppRule::NoProgram, "{team}");
        }
    }

    #[test]
    fn the_notifier_isnt_the_app() {
        let AppRule::Signed { requirement } = AppRule::signed_by("ABCDE12345", Program::Notifier)
        else {
            panic!("a team ID gives a signed rule");
        };
        let notifier = format!(r#"identifier "{NOTIFIER_BUNDLE_ID}""#);
        assert!(requirement.contains(&notifier));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_app_passes_with_the_right_code() {
        let (ours, _theirs) = connection_with_one_byte();
        let mut gate = gate_for_this_program();
        let code = run(gate.send_code(ours.as_fd(), None)).unwrap();
        run(gate.take_answer(ours.as_fd(), &code, 0)).unwrap();
        let line = gate.note_line(10);
        gate.admit(ours.as_fd(), line).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_code_works_once_and_only_when_it_is_right() {
        let (ours, _theirs) = connection_with_one_byte();
        let mut gate = gate_for_this_program();
        assert_refused(run(gate.take_answer(ours.as_fd(), "", 0)));
        let code = run(gate.send_code(ours.as_fd(), None)).unwrap();
        assert_refused(run(gate.take_answer(ours.as_fd(), "wrong", 0)));
        assert_refused(run(gate.take_answer(ours.as_fd(), &code, 0)));
        let line = gate.note_line(10);
        assert_refused(gate.admit(ours.as_fd(), line));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn another_program_and_a_build_with_no_app_get_no_code() {
        let (ours, _theirs) = connection_with_one_byte();
        for rule in [
            AppRule::Development(PathBuf::from("/bin/cat")),
            AppRule::Development(PathBuf::from("/no/such/program")),
            AppRule::signed_by("ABCDE12345", Program::App),
            AppRule::NoProgram,
        ] {
            assert_refused(run(gate(rule).send_code(ours.as_fd(), None)));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_app_gets_no_code_unless_system_protection_is_on() {
        let (ours, _theirs) = connection_with_one_byte();
        for (protection, expected) in [
            (
                FixedSystemProtection::Off,
                RpcError::system_protection_is_off(),
            ),
            (FixedSystemProtection::Unknown, RpcError::only_the_app()),
        ] {
            let mut gate = AppGate::new(AppRule::ThisProcess, Arc::new(protection));
            assert_eq!(run(gate.send_code(ours.as_fd(), None)), Err(expected));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_line_sent_before_the_check_was_done_is_refused() {
        let (ours, mut theirs) = connection_with_one_byte();
        let mut gate = gate_for_this_program();
        let code = run(gate.send_code(ours.as_fd(), None)).unwrap();
        theirs.write_all(b"0123456789").unwrap();
        run(gate.take_answer(ours.as_fd(), &code, 5)).unwrap();
        for (bytes, is_early) in [(5, true), (10, true), (5, false)] {
            let line = gate.note_line(bytes);
            assert_eq!(gate.admit(ours.as_fd(), line).is_err(), is_early);
        }
    }

    #[test]
    fn a_socket_with_no_token_is_refused() {
        let file = File::open("/dev/null").unwrap();
        assert_refused(run(gate_for_this_program().send_code(file.as_fd(), None)));
    }
}
