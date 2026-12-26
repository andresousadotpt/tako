use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Global, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    div, px,
};
use tako_crash::{CrashReport, CrashReports};
use tako_platform::kept_text;

use crate::connection::Connection;
use crate::editor::question::SaveQuestion;
use crate::parts::button::{ButtonKind, button};
use crate::parts::question::{QuestionDialog, question_dialog};
use crate::restart_question::RestartQuestion;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LAST_CRASH_ASKED_ABOUT: &str = "last_crash_asked_about";
const TITLE: &str = "tako crashed last time";
const SEND_THIS_REPORT: &str =
    "Send this report? It opens a GitHub issue draft in your browser, and you can still change it.";
const WHAT_IT_HOLDS: &str =
    "This is all it holds: a stack trace, with secrets removed. GitHub issues are public.";
const WHERE_IT_STAYS: &str = "Don't send keeps it in ~/.tako/crashes. To always or never send, go to Settings, Privacy and data.";
const DONT_SEND: &str = "Don't send";
const OPEN_GITHUB_DRAFT: &str = "Open GitHub draft";
const WIDTH: f32 = 680.;
const TALLEST_REPORT: f32 = 256.;
const REPORT_LINE: f32 = 17.;

pub trait LastAsked {
    fn name(&self) -> Option<String>;
    fn keep(&self, name: &str);
}

pub struct KeptOnThisMac;

impl LastAsked for KeptOnThisMac {
    fn name(&self) -> Option<String> {
        kept_text::read(LAST_CRASH_ASKED_ABOUT)
    }

    fn keep(&self, name: &str) {
        kept_text::keep(LAST_CRASH_ASKED_ABOUT, name);
    }
}

struct Crashes {
    home: PathBuf,
    last_asked: Rc<dyn LastAsked>,
}

impl Global for Crashes {}

pub fn ask_about_crashes_in(home: PathBuf, last_asked: impl LastAsked + 'static, cx: &mut App) {
    cx.set_global(Crashes {
        home,
        last_asked: Rc::new(last_asked),
    });
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Crash {
    name: String,
    draft: CrashReport,
}

struct Asking {
    crash: Crash,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

pub struct CrashQuestion {
    connection: Entity<Connection>,
    save_question: Entity<SaveQuestion>,
    restart_question: Entity<RestartQuestion>,
    found: Option<Crash>,
    asking: Option<Asking>,
    _subscriptions: [Subscription; 3],
}

impl CrashQuestion {
    pub fn new(
        connection: Entity<Connection>,
        save_question: Entity<SaveQuestion>,
        restart_question: Entity<RestartQuestion>,
        window: &mut Window,
        cx: &mut Context<CrashQuestion>,
    ) -> CrashQuestion {
        let subscriptions = [
            cx.observe_in(&connection, window, |question, _, window, cx| {
                question.follow_the_setting(window, cx)
            }),
            cx.observe_in(&save_question, window, |question, _, window, cx| {
                question.follow_the_setting(window, cx)
            }),
            cx.observe_in(&restart_question, window, |question, _, window, cx| {
                question.follow_the_setting(window, cx)
            }),
        ];
        look_for_a_crash(window, cx);
        CrashQuestion {
            connection,
            save_question,
            restart_question,
            found: None,
            asking: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn is_asking(&self) -> bool {
        self.asking.is_some()
    }

    fn follow_the_setting(&mut self, window: &mut Window, cx: &mut Context<CrashQuestion>) {
        let Some(setting) = self.connection.read(cx).crash_reports() else {
            return;
        };
        let another_question_waits =
            self.save_question.read(cx).is_asking() || self.restart_question.read(cx).is_asking();
        if another_question_waits {
            return;
        }
        let Some(crash) = self.found.take() else {
            return;
        };
        match setting {
            CrashReports::Ask => self.ask(crash, window, cx),
            CrashReports::Always => open_the_draft(&crash, cx),
            CrashReports::Never => asked_about(&crash, cx),
        }
    }

    fn ask(&mut self, crash: Crash, window: &mut Window, cx: &mut Context<CrashQuestion>) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.asking = Some(Asking {
            crash,
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn answered(
        &mut self,
        then: fn(&Crash, &mut App),
        window: &mut Window,
        cx: &mut Context<CrashQuestion>,
    ) {
        let Some(asking) = self.asking.take() else {
            return;
        };
        then(&asking.crash, cx);
        if let Some(before) = asking.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn question(
        &self,
        asking: &Asking,
        window: &Window,
        cx: &Context<CrashQuestion>,
    ) -> AnyElement {
        let shown = QuestionDialog {
            id: "crash-question",
            width: WIDTH,
            title: TITLE.into(),
            text: SEND_THIS_REPORT.into(),
            rows: Some(what_goes_out(&asking.crash.draft, cx).into_any_element()),
            buttons: vec![
                button("crash-dont-send", DONT_SEND, ButtonKind::Secondary, cx)
                    .debug_selector(|| "crash-dont-send".to_string())
                    .on_click(cx.listener(|question, _, window, cx| {
                        question.answered(asked_about, window, cx)
                    })),
                button(
                    "crash-open-draft",
                    OPEN_GITHUB_DRAFT,
                    ButtonKind::Primary,
                    cx,
                )
                .debug_selector(|| "crash-open-draft".to_string())
                .on_click(cx.listener(|question, _, window, cx| {
                    question.answered(open_the_draft, window, cx)
                })),
            ],
        };
        let question = cx.weak_entity();
        let on_escape = move |window: &mut Window, cx: &mut App| {
            question
                .update(cx, |question, cx| {
                    question.answered(asked_about, window, cx)
                })
                .ok();
        };
        question_dialog(shown, &asking.focus, on_escape, window, cx)
    }
}

fn look_for_a_crash(window: &Window, cx: &mut Context<CrashQuestion>) {
    let Some(crashes) = cx.try_global::<Crashes>() else {
        return;
    };
    let (home, last_asked) = (crashes.home.clone(), crashes.last_asked.name());
    let looking = cx.background_spawn(async move { newest_crash(&home, last_asked.as_deref()) });
    cx.spawn_in(window, async move |question, cx| {
        let found = looking.await;
        question
            .update_in(cx, |question, window, cx| {
                question.found = found;
                question.follow_the_setting(window, cx);
            })
            .ok();
    })
    .detach();
}

fn newest_crash(home: &Path, last_asked: Option<&str>) -> Option<Crash> {
    let newest = tako_crash::reports(home).ok()?.into_iter().next()?;
    let name = newest.file_name()?.to_string_lossy().into_owned();
    if last_asked.is_some_and(|asked| name.as_str() <= asked) {
        return None;
    }
    let report = CrashReport::parse(&fs::read_to_string(&newest).ok()?)?;
    Some(Crash {
        name,
        draft: tako_crash::draft(&report),
    })
}

fn asked_about(crash: &Crash, cx: &mut App) {
    if let Some(crashes) = cx.try_global::<Crashes>() {
        crashes.last_asked.keep(&crash.name);
    }
}

fn open_the_draft(crash: &Crash, cx: &mut App) {
    asked_about(crash, cx);
    cx.open_url(&tako_crash::send_url(&crash.draft));
}

fn what_goes_out(draft: &CrashReport, cx: &App) -> Div {
    let palette = cx.palette();
    let made_by = format!(
        "tako {} ({}) · macOS {}",
        draft.tako_version, draft.program, draft.macos_version
    );
    let report = div()
        .id("crash-report")
        .max_h(px(TALLEST_REPORT))
        .overflow_y_scroll()
        .px_3()
        .py(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::MonoSmall, cx)
        .line_height(px(REPORT_LINE))
        .text_color(hsla(palette.text_soft))
        .child(div().text_color(hsla(palette.muted)).child(made_by))
        .child(draft.trace.trim_end().to_string());
    let notes = div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .child(WHAT_IT_HOLDS)
        .child(WHERE_IT_STAYS);
    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(report)
        .child(notes)
}

impl Render for CrashQuestion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<CrashQuestion>) -> impl IntoElement {
        let question = self
            .asking
            .as_ref()
            .map(|asking| self.question(asking, window, cx));
        div().absolute().children(question)
    }
}
