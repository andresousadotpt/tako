use std::iter;
use std::rc::Rc;

use gpui::{
    App, AppContext, Bounds, Context, Div, IntoElement, ParentElement, Render, ScrollHandle,
    SharedString, Styled, Window, WindowBounds, WindowOptions, div, px, size,
};
use gpui_component::input::{InputState, TextareaState};
use tako_protocol::bot::{BotId, Face};
use tako_protocol::language_server::Severity;
use tako_protocol::story::{Why, WhyFrom};
use tako_protocol::trust::{DiffLine, LineChange};

use crate::appearance;
use crate::labels;
use crate::labels::usage::{ALMOST_FULL, COMPACTS_ON_ITS_OWN};
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, button, shortcut_hint};
use crate::parts::call_row::{self, CallRow, Side, call_row, note_row};
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::parts::completion_list::{
    NameRow, WIDTH as LIST_WIDTH, completion_list, docs_beside_the_list, line_of_docs, name_row,
};
use crate::parts::context_card::{ContextCard, UsageRows, context_card};
use crate::parts::context_ring::context_ring;
use crate::parts::covered::{covered_cards, covered_code, covered_steps, covered_text};
use crate::parts::dialog::{dialog_box, title_line};
use crate::parts::diff_line::diff_line;
use crate::parts::dropdown::{dropdown, dropdown_button};
use crate::parts::empty_tab::empty_tab;
use crate::parts::error_band::{ErrorBand, PATH_INDENT, error_band};
use crate::parts::error_line::{ASK_AN_AGENT, ask_button, error_line};
use crate::parts::face::face;
use crate::parts::field::{labeled, one_line, several_lines};
use crate::parts::file_header::{FileNote, file_header, file_row, repo_note};
use crate::parts::fix_menu::{FixGroup, fix_menu, fix_row};
use crate::parts::hidden_characters::hidden_characters_note;
use crate::parts::hover_card;
use crate::parts::key_cap::key_cap;
use crate::parts::link_box::{Place, link_box};
use crate::parts::menu::{MenuRow, MenuSwitch, menu_box, menu_row, menu_switch};
use crate::parts::model_cell::model_cell;
use crate::parts::notice::{Notice, notice};
use crate::parts::pin::{PinText, pin};
use crate::parts::place_list::{self, Head, PlaceLine};
use crate::parts::problem_card::problem_card;
use crate::parts::problem_row::{ProblemLine, problem_row};
use crate::parts::pull_request_chip::pull_request_chip;
use crate::parts::question_card::{
    question_card, question_field, question_title, question_trouble,
};
use crate::parts::radio_list::{RadioRow, RowStyle, radio_list};
use crate::parts::reason_card::reason_card;
use crate::parts::repo_badge::{BadgeSize, all_repos_badge, badge_chip, folder_chip, repo_badge};
use crate::parts::segments::{segment, segments};
use crate::parts::signature_card::{Piece, signature_card};
use crate::parts::stage_strip::{StageLook, StagePill, StageStrip, WayBack};
use crate::parts::status_line::{StatusNote, StatusTone, status_button, status_line};
use crate::parts::step_mark::{StepMark, step_mark};
use crate::parts::story_row::{heading_row, side_effect_file_row, side_effect_row};
use crate::parts::story_why::why_row;
use crate::parts::tabs::{tab, tab_bar};
use crate::parts::tag::{TagKind, tag};
use crate::parts::toggle::toggle;
use crate::parts::tree::{self, TreeRow};
use crate::parts::unsaved_dot::unsaved_dot;
use crate::pins::PinMark;
use crate::story_list::LineCounts;
use crate::story_order::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{self, TakoTheme, hsla};

pub const WIDTH: f32 = 1200.0;
pub const HEIGHT: f32 = 3900.0;

const REPOS: [&str; 4] = ["sync-service", "web", "api", "infra"];

#[derive(Default)]
pub struct PartsSheet;

impl Render for PartsSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<PartsSheet>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_6()
            .p_8()
            .bg(hsla(palette.background))
            .text_color(hsla(palette.text))
            .child(div().text_role(TextRole::Title, cx).child("Shared parts"))
            .child(
                div()
                    .flex()
                    .gap_8()
                    .child(type_sample(cx))
                    .child(controls(cx)),
            )
            .child(
                row()
                    .items_start()
                    .gap_8()
                    .child(badges_and_ring(cx))
                    .child(tags_step_marks_and_pins(cx))
                    .child(section("Faces of bots", faces(cx), cx)),
            )
            .child(stages(window, cx))
            .child(notices(cx))
            .child(
                row()
                    .items_start()
                    .gap_8()
                    .child(cards(cx))
                    .child(pull_request_parts(cx)),
            )
            .child(
                row()
                    .items_start()
                    .gap_8()
                    .child(an_error_line(cx))
                    .child(hidden_characters_in_a_field(cx)),
            )
            .child(
                row()
                    .items_start()
                    .gap_8()
                    .child(tabs_and_file_headers(cx))
                    .child(diff_story_rows(cx)),
            )
            .child(
                row()
                    .items_start()
                    .gap_8()
                    .child(an_empty_tab(cx))
                    .child(a_link_box(cx))
                    .child(covered_results(cx)),
            )
            .child(a_question_card(window, cx))
            .child(fields(window, cx))
            .child(editor_parts(cx))
            .child(language_server_parts(cx))
            .child(places(cx))
            .child(calls(cx))
            .child(problems(cx))
            .child(signatures_and_reasons(cx))
            .child(completion_lists(cx))
            .child(menus_of_fixes(cx))
            .child(trees(cx))
    }
}

fn section(title: &'static str, content: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(cx.palette().muted))
                .child(title),
        )
        .child(content)
}

fn an_error_line(cx: &App) -> Div {
    let error = "Failed on Mon 14 Dec at 09:00: infra: remote rejected (auth), exit 1";
    section(
        "Error with Ask an agent",
        error_line("sheet-ask", error, Rc::new(|_, _, _| {}), cx).w(px(680.)),
        cx,
    )
}

fn hidden_characters_in_a_field(cx: &App) -> Div {
    let id = "sheet-hidden-characters".to_string();
    let note = labels::hidden_characters_in(labels::RULE, "run(npm\u{200b} test *)");
    section(
        "Hidden characters",
        div().children(hidden_characters_note(id, note, cx)),
        cx,
    )
}

fn row() -> Div {
    div().flex().items_center().gap_3()
}

fn type_sample(cx: &App) -> Div {
    let palette = cx.palette();
    let line = |role: TextRole, text: &'static str| div().text_role(role, cx).child(text);
    section(
        "Type",
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(line(TextRole::Title, "Inter Bold 20 · page title"))
            .child(line(TextRole::Hero, "What are we working on?"))
            .child(line(TextRole::Heading, "Add retry to sync client"))
            .child(line(TextRole::Label, "Inter SemiBold 13 · labels"))
            .child(line(TextRole::Body, "Inter Regular 13 · body"))
            .child(line(TextRole::Message, "Inter Regular 14 · the transcript"))
            .child(
                line(TextRole::Detail, "Inter Regular 12 · muted detail")
                    .text_color(hsla(palette.muted)),
            )
            .child(
                line(TextRole::Small, "Inter Regular 11 · counts and hints")
                    .text_color(hsla(palette.muted)),
            )
            .child(line(TextRole::Section, "Needs you").text_color(hsla(palette.muted)))
            .child(line(
                TextRole::Mono,
                "JetBrains Mono 12 · paths, code, logs",
            ))
            .child(line(TextRole::MonoSmall, "feat/retry-sync")),
        cx,
    )
}

fn controls(cx: &App) -> Div {
    section(
        "Controls",
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                row()
                    .child(button(
                        "sheet-secondary",
                        "Button",
                        ButtonKind::Secondary,
                        cx,
                    ))
                    .child(button("sheet-waiting", "Loading…", ButtonKind::Waiting, cx))
                    .child(button("sheet-primary", "Button", ButtonKind::Primary, cx))
                    .child(button("sheet-danger", "Button", ButtonKind::Danger, cx))
                    .child(button("sheet-disabled", "Button", ButtonKind::Disabled, cx))
                    .child(
                        button("sheet-ghost", "New session", ButtonKind::Ghost, cx)
                            .child(shortcut_hint("⌘N", cx)),
                    ),
            )
            .child(
                row()
                    .child(toggle("sheet-toggle-on", true, cx))
                    .child(toggle("sheet-toggle-off", false, cx))
                    .child(dropdown("sheet-dropdown", "Auto", cx))
                    .child(dropdown_button(
                        "sheet-dropdown-button",
                        "Sonnet 5.5",
                        None,
                        cx,
                    ))
                    .child(key_cap("esc", cx)),
            )
            .child(model_cell("Sonnet 5.5 · low", "from the arm", cx)),
        cx,
    )
}

fn badges_and_ring(cx: &App) -> Div {
    section(
        "Repo badges, folder chips, and the context ring",
        row()
            .children(REPOS.map(|repo| repo_badge(repo, BadgeSize::Small, cx)))
            .children(REPOS.map(|repo| repo_badge(repo, BadgeSize::Large, cx)))
            .child(repo_badge("sync-service", BadgeSize::ExtraLarge, cx))
            .child(repo_badge("sync-service", BadgeSize::Largest, cx))
            .child(folder_chip(
                "sync-service",
                Some(SharedString::from("feat/retry-sync")),
                cx,
            ))
            .child(folder_chip("web", None, cx))
            .child(badge_chip("web", cx))
            .child(all_repos_badge(BadgeSize::Medium, cx))
            .child(context_ring(0.42, cx))
            .child(context_ring(0.86, cx)),
        cx,
    )
}

fn faces(cx: &App) -> Div {
    let bot = BotId {
        repo: None,
        name: "pr-watcher".to_string(),
    };
    let all = [
        Face::Robot,
        Face::Cat,
        Face::Ghost,
        Face::Frog,
        Face::Initials,
    ];
    row().children(all.map(|shown| face(&bot, &shown, 32., cx)))
}

fn tags_step_marks_and_pins(cx: &App) -> Div {
    let marks = [
        StepMark::Done,
        StepMark::DoneWithACompare,
        StepMark::Running,
        StepMark::Waiting,
        StepMark::Skipped,
    ];
    section(
        "Tags, step marks, and pins",
        row()
            .child(tag("Close · 1 surprise", TagKind::Filled, cx))
            .child(tag("Gap", TagKind::Outline, cx))
            .child(tag("Not checked", TagKind::Quiet, cx))
            .children(marks.map(|mark| step_mark(mark, cx)))
            .child(pin(
                "sheet-guess".into(),
                PinMark::RightGuess,
                PinText::Name,
                cx,
            ))
            .child(pin(
                "sheet-surprise".into(),
                PinMark::Surprise,
                PinText::NameAndLineGone,
                cx,
            )),
        cx,
    )
}

fn stages(window: &Window, cx: &App) -> Div {
    let pills = [
        ("Read", StageLook::Done),
        ("You", StageLook::Done),
        ("Write", StageLook::Now),
        ("Test", StageLook::Failed),
        ("Review", StageLook::NeedsYou),
        ("Keep", StageLook::Next),
    ];
    let strip = StageStrip {
        name: Some("Feature loop".into()),
        pills: pills
            .map(|(label, look)| StagePill {
                label: label.into(),
                look,
            })
            .to_vec(),
        way_back: Some(WayBack {
            from: 4,
            to: 2,
            label: "Round 1 of 2".into(),
        }),
    };
    section("Stage strip", strip.render(window, cx), cx)
}

fn notices(cx: &App) -> Div {
    let shown = Notice {
        dot: cx.palette().soon,
        title: "Your turn".into(),
        lines: vec!["Write the change, then press Continue.".into()],
    };
    let go_on = button("sheet-notice", "Continue", ButtonKind::Primary, cx);
    section(
        "Notice",
        notice(shown, vec![go_on.into_any_element()], cx),
        cx,
    )
}

fn pull_request_parts(cx: &App) -> Div {
    let boxes = [
        CheckBoxState::On,
        CheckBoxState::Off,
        CheckBoxState::Locked { is_checked: true },
        CheckBoxState::Locked { is_checked: false },
        CheckBoxState::CantBeOn,
    ];
    let boxes = boxes
        .into_iter()
        .enumerate()
        .map(|(place, state)| check_box(("sheet-check-box", place), state, cx));
    section(
        "Check boxes and pull request chips",
        row()
            .children(boxes)
            .child(pull_request_chip("api", "api #212", cx))
            .child(pull_request_chip("web", "web", cx)),
        cx,
    )
}

fn cards(cx: &App) -> Div {
    section(
        "Context card",
        row()
            .items_start()
            .child(context_card(
                ContextCard {
                    arm: "Writer".into(),
                    model: "Codex default · high · from the arm".into(),
                    usage: UsageRows {
                        context: Some(("84k / 200k".into(), 0.42)),
                        used_in_task: Some("236k tokens".into()),
                        note: Some(COMPACTS_ON_ITS_OWN.into()),
                    },
                },
                cx,
            ))
            .child(context_card(
                ContextCard {
                    arm: "Reader".into(),
                    model: "Sonnet 5.5 · low · from the arm".into(),
                    usage: UsageRows {
                        context: Some(("172k / 200k".into(), 0.86)),
                        used_in_task: Some("410k tokens".into()),
                        note: Some(ALMOST_FULL.into()),
                    },
                },
                cx,
            )),
        cx,
    )
}

fn tabs_and_file_headers(cx: &App) -> Div {
    let counts = FileNote::Counts(LineCounts {
        added: 9,
        removed: 2,
    });
    section(
        "Tabs and file headers",
        div()
            .w(px(580.))
            .child(
                tab_bar(cx)
                    .child(tab("sheet-tab-on", "Diff", Some("+9 −2".into()), true, cx))
                    .child(tab("sheet-tab-off", "Files", None, false, cx))
                    .child(
                        tab("sheet-tab-unsaved", "Editor", None, false, cx)
                            .child(unsaved_dot("sheet-unsaved", cx)),
                    ),
            )
            .child(div().flex().py_2().child(segments(
                [
                    segment("sheet-segment-on", "Chat", true, cx),
                    segment("sheet-segment-off", "Runs", false, cx),
                ],
                cx,
            )))
            .child(file_header(
                "sync-service",
                "src/sync/client.ts".into(),
                Vec::new(),
                Some(counts.clone()),
                cx,
            ))
            .child(diff_failed(cx))
            .child(file_header(
                "web",
                "src/components/SyncBanner.tsx".into(),
                Vec::new(),
                Some(FileNote::WorkingOnIt("Writer is on it".into())),
                cx,
            ))
            .child(repo_note(
                "api",
                "8,211 files changed. tako lists the first 5,000.".into(),
                cx,
            ))
            .child(div().p_2().child(file_row(
                "api",
                "dist/chunks/0001.js".into(),
                Some(counts),
                cx,
            ))),
        cx,
    )
}

fn diff_story_rows(cx: &App) -> Div {
    let why = Why {
        text: "Add retry with backoff to the sync client.".to_string(),
        repo: None,
        from: WhyFrom::Prompt,
    };
    let counts = FileNote::Counts(LineCounts {
        added: 1,
        removed: 1,
    });
    section(
        "The rows of a diff story",
        div()
            .w(px(520.))
            .child(why_row(1, &[why], cx))
            .child(heading_row(2, Section::SideEffects, cx))
            .child(side_effect_row(
                "sync-service",
                "4 new tests, 1 changed mock".into(),
                false,
                cx,
            ))
            .child(side_effect_file_row(
                "sync-service",
                "src/sync/index.ts".into(),
                Vec::new(),
                Some(counts),
                true,
                None,
                cx,
            )),
        cx,
    )
}

fn an_empty_tab(cx: &App) -> Div {
    let new_terminal = button(
        "sheet-new-terminal",
        labels::new_terminal_in("sync-service"),
        ButtonKind::Secondary,
        cx,
    );
    section(
        "Empty tab",
        empty_tab(
            labels::NO_CHANGES,
            labels::NO_CHANGES_MEANS,
            vec![new_terminal.into_any_element()],
            cx,
        ),
        cx,
    )
}

fn a_question_card(window: &mut Window, cx: &mut App) -> Div {
    let field = window.use_keyed_state("question-field", cx, |window, cx| {
        InputState::new(window, cx).placeholder(labels::explain::IN_ONE_SENTENCE)
    });
    let trouble = "tako couldn't send your sentence. No space left on device.";
    let card = question_card(cx)
        .w(px(560.))
        .child(question_title(labels::explain::EXPLAIN_IT_BACK, cx))
        .child(question_field(&field, 38., false, cx).mt(px(8.)))
        .child(question_trouble(trouble.to_string(), cx));
    section("Question card", card, cx)
}

fn fields(window: &mut Window, cx: &mut App) -> Div {
    let name = window.use_keyed_state("one-line", cx, |window, cx| {
        InputState::new(window, cx).default_value("pr-watcher")
    });
    let goal = window.use_keyed_state("several-lines", cx, |window, cx| {
        TextareaState::new(window, cx)
            .auto_grow(2, 6)
            .default_value("Watch my open PRs.\nFix what fails.")
    });
    let name = one_line("sheet-one-line", &name, TextRole::Body, window, cx);
    let goal = several_lines("sheet-several-lines", &goal, window, cx);
    let both = div()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(460.))
        .child(labeled("Name", name, cx))
        .child(labeled("Goal", goal, cx));
    section("Field", both, cx)
}

fn covered_results(cx: &App) -> Div {
    let kinds = div()
        .flex()
        .flex_col()
        .gap_3()
        .w(px(460.))
        .child(covered_code(cx))
        .child(covered_steps(cx))
        .child(covered_cards(cx))
        .child(covered_text(cx));
    section("Covered result", kinds, cx)
}

fn a_link_box(cx: &App) -> Div {
    let place = Place {
        left: 0.,
        top: 0.,
        lines: vec!["https://example.com/docs/retries".to_string()],
        left_out: 0,
    };
    section(
        "Link box",
        link_box(place, "Click opens it in your browser", cx),
        cx,
    )
}

fn editor_parts(cx: &App) -> Div {
    let failed = Banner {
        tone: Tone::Error,
        title: "tako can't save lib/net.ts: permission denied.".into(),
        detail: "Your text stays here, not saved.".into(),
        ask_error: None,
    };
    let ask = button(
        "sheet-ask-about-save",
        ASK_AN_AGENT,
        ButtonKind::Secondary,
        cx,
    );
    let menu = menu_box("sheet-menu", 218., cx)
        .child(menu_row(
            MenuRow {
                id: "sheet-cut",
                label: "Cut",
                keys: "⌘X",
                is_on: false,
            },
            cx,
        ))
        .child(menu_row(
            MenuRow {
                id: "sheet-paste",
                label: "Paste",
                keys: "⌘V",
                is_on: true,
            },
            cx,
        ))
        .child(menu_switch(
            MenuSwitch {
                id: "sheet-hints",
                label: "Inlay hints",
                is_on: true,
                is_checked: false,
            },
            cx,
        ))
        .child(menu_switch(
            MenuSwitch {
                id: "sheet-hints-on",
                label: "Inlay hints",
                is_on: true,
                is_checked: true,
            },
            cx,
        ))
        .child(menu_switch(
            MenuSwitch {
                id: "sheet-hints-gray",
                label: "Inlay hints",
                is_on: false,
                is_checked: false,
            },
            cx,
        ));
    let changed = Banner {
        tone: Tone::Question,
        title: "Writer changed this file.".into(),
        detail: "You have unsaved text.".into(),
        ask_error: None,
    };
    let answers = vec![
        button("sheet-compare", "Compare", ButtonKind::Primary, cx),
        button("sheet-keep", "Keep mine", ButtonKind::Secondary, cx),
        button("sheet-take", "Take theirs", ButtonKind::Secondary, cx),
    ];
    let question = dialog_box("sheet-dialog", 400., cx)
        .child(title_line(cx).child("Save your text in 1 file?"))
        .child("If you don't save, you lose what you typed since the last save.");
    section(
        "Banner, status line, menu, and dialog",
        row()
            .items_start()
            .child(
                div()
                    .w(px(460.))
                    .child(banner(failed, vec![ask], cx))
                    .child(banner(changed, answers, cx))
                    .child(status_line(
                        "Ln 1, Col 1".into(),
                        Some(StatusNote::plain("Plain mode, large file")),
                        None,
                        cx,
                    )),
            )
            .child(menu)
            .child(question),
        cx,
    )
}

fn language_server_parts(cx: &App) -> Div {
    let choices = [
        (
            "In your folder",
            "Only on your own code.",
            false,
            false,
            true,
        ),
        (
            "In your folder and in worktrees",
            "Also on code an arm just wrote.",
            true,
            false,
            true,
        ),
        (
            "A choice with a risk",
            "Without a permission prompt.",
            false,
            true,
            true,
        ),
        (
            "An answer you can't pick",
            "It says why.",
            false,
            false,
            false,
        ),
    ];
    let rows = choices.map(|(label, detail, is_picked, is_a_risk, can_pick)| RadioRow {
        label: label.into(),
        detail: detail.into(),
        is_picked,
        is_a_risk,
        can_pick,
    });
    let note = |tone, text: &'static str, command: Option<&'static str>, act| {
        let button = status_button("sheet-status-button", act, |_, _, _| {}, cx);
        let note = StatusNote {
            text: text.into(),
            tone,
            command: command.map(SharedString::from),
            button: Some(button),
            on_click: None,
        };
        status_line(
            "Ln 1, Col 1".into(),
            Some(note),
            Some("Ghost prediction on".into()),
            cx,
        )
    };
    let install = Some("npm install -g typescript");
    let lines = [
        (LineChange::Same, "[toolchain]"),
        (LineChange::Removed, "channel = \"1.92.0\""),
        (LineChange::Added, "channel = \"nightly\""),
    ];
    let lines = lines.map(|(change, text)| {
        let text = text.to_string();
        diff_line(&DiffLine { change, text }, true, px(19.), cx)
    });
    let about = crate::markdown::markdown(
        "sheet-hover",
        SharedString::from("```typescript\nfunction sleep(ms: number): Promise<void>\n```"),
    );
    let actions = vec![
        hover_card::main_action("F12", "Go to definition", cx),
        hover_card::other_action("⇧F12", "Find uses", cx),
    ];
    section(
        "Radio list, status notes, diff lines, and hover card",
        row()
            .items_start()
            .child(
                radio_list(
                    "sheet-radio",
                    RowStyle::Plain,
                    rows,
                    Rc::new(|_, _, _| {}),
                    cx,
                )
                .w(px(300.)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w(px(460.))
                    .child(note(
                        StatusTone::Plain,
                        "TypeScript 7 isn't installed",
                        install,
                        "Copy",
                    ))
                    .child(note(
                        StatusTone::Bad,
                        "rust-analyzer stopped",
                        None,
                        "Try again",
                    ))
                    .child(div().flex().flex_col().children(lines)),
            )
            .child(hover_card::hover_card(
                about,
                Some("lib/time.ts · used in 4 places".into()),
                actions,
                cx,
            )),
        cx,
    )
}

fn places(cx: &App) -> Div {
    let title = |count: Option<&'static str>| {
        let close = place_list::close_button("sheet-close-places", cx);
        let head = Head {
            title: "Uses of",
            name: Some("sleep".into()),
            switch: None,
            count: count.map(SharedString::from),
        };
        place_list::head(head, close, cx)
    };
    let line = |number: &'static str, text: &'static str, is_picked| {
        let start = text.find("sleep").unwrap_or_default();
        let line = PlaceLine {
            number: number.into(),
            text: text.into(),
            lit: iter::once(start..start + "sleep".len()).collect(),
            colors: Vec::new(),
            is_picked,
        };
        place_list::place_row(line, cx)
    };
    let badge = "github.com/acme/sync-service";
    let rows = div()
        .child(place_list::file_row(
            Some(badge),
            "lib/net.ts".into(),
            2,
            true,
            cx,
        ))
        .child(line("2", "import { sleep } from \"./time\"", false))
        .child(line("15", "await sleep(interval)", true));
    let failed = place_list::Message {
        title: "tako can't find the uses".into(),
        detail: "TypeScript stopped before it answered.".into(),
        buttons: vec![
            button("sheet-find-again", "Try again", ButtonKind::Secondary, cx),
            button(
                "sheet-ask-about-uses",
                ASK_AN_AGENT,
                ButtonKind::Secondary,
                cx,
            ),
        ],
        error: None,
    };
    let shown = |head, body| {
        div()
            .flex()
            .flex_col()
            .justify_end()
            .w(px(560.))
            .h(px(180.))
            .child(place_list::place_list(head, body, cx).h_full())
    };
    section(
        "List of places",
        row()
            .items_start()
            .child(shown(title(Some("2 in 1 file")), rows.into_any_element()))
            .child(shown(
                title(None),
                place_list::message(failed, cx).into_any_element(),
            )),
        cx,
    )
}

fn calls(cx: &App) -> Div {
    let sides = [
        Side {
            id: "sheet-callers",
            name: "Callers",
            is_picked: true,
        },
        Side {
            id: "sheet-callees",
            name: "Callees",
            is_picked: false,
        },
    ];
    let head = Head {
        title: "Calls of",
        name: Some("flush".into()),
        switch: Some(call_row::switch(sides, cx)),
        count: Some("2".into()),
    };
    let head = place_list::head(head, place_list::close_button("sheet-close-calls", cx), cx);
    let call = |level, name: &'static str, place: &'static str, is_picked| CallRow {
        level,
        name: name.into(),
        badge: Some("github.com/acme/sync-service".to_string()),
        place: place.into(),
        is_picked,
    };
    let arrow = |id: &'static str, is_open| Some(tree::chevron(id.into(), is_open, cx));
    let rows = call_row::rows_box()
        .child(call_row(
            call(0, "startSync", "src/sync/start.ts:18", true),
            arrow("sheet-open-level", true),
            cx,
        ))
        .child(call_row(
            call(1, "main", "src/main.ts:42", false),
            arrow("sheet-closed-level", false),
            cx,
        ))
        .child(note_row(0, "Shows 2 of 1,204.".into(), cx));
    let list = place_list::place_list(head, rows.into_any_element(), cx).h_full();
    section(
        "Rows of calls",
        row().child(div().w(px(560.)).h(px(180.)).child(list)),
        cx,
    )
}

fn problems(cx: &App) -> Div {
    let line = |severity, number: &'static str, message: &'static str, code, is_picked| {
        let line = ProblemLine {
            severity,
            number: number.into(),
            message: message.into(),
            code: Some(SharedString::from(code)),
            is_picked,
        };
        problem_row(line, cx)
    };
    let (error, code) = ("Property 'retries' does not exist.", "ts(2339)");
    let rows = div()
        .w(px(560.))
        .child(line(Severity::Error, "22", error, code, true))
        .child(line(
            Severity::Warning,
            "9",
            "unused import: `std::fmt`",
            "unused_imports",
            false,
        ))
        .child(line(
            Severity::Hint,
            "3",
            "'Props' is declared but never used.",
            "ts(6196)",
            false,
        ));
    let card = |severity, message: &'static str, code: &'static str| {
        let fixes = hover_card::main_action("⌘.", "Quick fixes", cx);
        let next = hover_card::other_action("F8", "Next problem", cx);
        problem_card(
            severity,
            message.into(),
            Some(code.into()),
            [fixes, next],
            cx,
        )
        .w(px(340.))
    };
    section(
        "Problem rows and problem cards",
        row()
            .items_start()
            .child(rows)
            .child(card(Severity::Error, error, code))
            .child(card(
                Severity::Warning,
                "unused import: `std::fmt`",
                "unused_imports",
            )),
        cx,
    )
}

fn signatures_and_reasons(cx: &App) -> Div {
    let piece = |text: &'static str, is_lit| Piece {
        text: text.into(),
        is_lit,
        ..Piece::default()
    };
    let signature = vec![
        piece("withRetry(", false),
        piece("run: Task", true),
        piece(", tries?: number): void", false),
    ];
    let docs = "Tries a call again when it fails.";
    let waits = "Press ⌃Space again when it's done.";
    section(
        "Signature card and reason cards",
        row()
            .items_start()
            .child(signature_card(vec![signature], Some(docs.into()), cx))
            .child(reason_card("No names found".into(), None, cx))
            .child(reason_card(
                "rust-analyzer is reading the repo…".into(),
                Some(waits.into()),
                cx,
            )),
        cx,
    )
}

fn completion_lists(cx: &App) -> Div {
    let name = |name: &'static str, detail: &'static str, is_picked| {
        let row = NameRow {
            name: name.into(),
            lit: iter::once(0..2).collect(),
            detail: Some(detail.into()),
            is_picked,
        };
        name_row(row, cx)
    };
    let rows = [
        name("withRetry", "<T>(fn, tries?): Promise<T>", true),
        name("width", "number", false),
        name("window", "Window", false),
    ];
    let count = rows.len();
    let rows = div().flex().flex_col().w_full().children(rows);
    let code = "function withRetry<T>(\n  fn: () => Promise<T>, tries = 3\n)";
    let docs = "Tries a call again when it fails. Waits longer each time.";
    let tallest = px(240.);
    section(
        "Completion list and its docs",
        row()
            .items_start()
            .child(completion_list(rows, count, LIST_WIDTH, cx))
            .child(docs_beside_the_list(
                Some(code.into()),
                Some(crate::markdown::markdown("completion-docs-sample", docs)),
                LIST_WIDTH,
                tallest,
                cx,
            ))
            .child(line_of_docs(docs.into(), LIST_WIDTH, cx)),
        cx,
    )
}

fn menus_of_fixes(cx: &App) -> Div {
    let quick_fixes = [
        "Change spelling to 'tries'",
        "Add import from './time'",
        "Add 'retries' to type 'QueueOptions' with an optional value",
    ];
    let refactorings = ["Extract into variable", "Extract into function"];
    let titles = quick_fixes.into_iter().chain(refactorings).enumerate();
    let rows = titles
        .map(|(index, title)| fix_row(index, title.into(), index == 0, cx).into_any_element());
    let mut quick_fixes_first: Vec<_> = rows.collect();
    let refactorings = quick_fixes_first.split_off(quick_fixes.len());
    let groups = vec![
        FixGroup {
            heading: "Quick fixes",
            rows: quick_fixes_first,
        },
        FixGroup {
            heading: "Refactorings",
            rows: refactorings,
        },
    ];
    section(
        "Menu of quick fixes and refactorings",
        row().child(fix_menu(groups, &ScrollHandle::new(), px(400.), cx)),
        cx,
    )
}

fn trees(cx: &App) -> Div {
    let row = |level, name: &'static str, word, lit, is_picked| {
        let row = TreeRow {
            level,
            name: name.into(),
            lit,
            word,
            is_picked,
        };
        let has_levels = level == 0;
        let chevron = has_levels.then(|| tree::chevron(name.into(), true, cx));
        tree::tree_row(row, chevron, cx)
    };
    let rows = [
        row(0, "QueueOptions", "interface", None, false),
        row(1, "maxItems", "property", Some(3..8), true),
        row(0, "SyncQueue", "class", None, false),
        row(1, "items", "property", Some(0..5), false),
    ];
    let count = rows.len();
    let field = |text: &'static str| {
        let text = div().text_role(TextRole::Body, cx).child(text);
        tree::field_box(text, cx)
    };
    section(
        "Tree",
        self::row()
            .items_start()
            .gap_8()
            .child(
                tree::tree_box(cx)
                    .child(field("items"))
                    .child(tree::rows_box(div().children(rows), count))
                    .child(tree::footer("A line below the rows.".into(), cx)),
            )
            .child(tree::tree_box(cx).child(field("flsh")).child(tree::message(
                "No name matches “flsh”".into(),
                Some("A line that says more.".into()),
                cx,
            ))),
        cx,
    )
}

fn diff_failed(cx: &App) -> Div {
    let band = ErrorBand {
        title: "tako couldn't load this diff",
        text: "fatal: unable to read tree 8f3c1a2e".into(),
        text_role: TextRole::MonoSmall,
        output: None,
        indent: PATH_INDENT,
        ask_error: None,
    };
    let buttons = vec![
        button("sheet-try-again", "Try again", ButtonKind::Secondary, cx),
        ask_button("sheet-ask-about", Rc::new(|_, _, _| {}), cx),
    ];
    error_band(band, buttons, cx)
}

pub fn open(cx: &mut App) {
    gpui_component::init(cx);
    theme::init(cx);
    appearance::init(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(WIDTH), px(HEIGHT)),
            cx,
        ))),
        ..WindowOptions::default()
    };
    let opening = cx.open_window(options, |_, cx| cx.new(|_| PartsSheet));
    cx.spawn(async move |_| {
        if let Err(error) = opening.await {
            eprintln!("tako-app: can't open the parts sheet: {error}");
        }
    })
    .detach();
}
