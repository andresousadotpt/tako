use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, Context, Div, ElementId, FontWeight, InteractiveElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px, relative,
};
use tako_protocol::definition::{CopyOf, DefinitionKind, DefinitionPlace};
use tako_protocol::model::ModelSource;
use tako_protocol::storage::FileError;
use tako_terminal::visible;

use super::arm_rows::{ArmRow, ReadArm};
use super::labels::{self, Limit, ShownModel, shown_model};
use super::loop_rows::{LoopRow, ReadLoop, Stop};
use super::new_file::Original;
use super::{ArmsPage, MenuOf};
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::menu::on_enter_or_space;
use crate::parts::model_cell::model_cell;
use crate::parts::toggle::toggle;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ARM_WIDTHS: [f32; 6] = [0.265, 0.14, 0.196, 0.14, 0.14, 0.119];
const LOOP_WIDTHS: [f32; 4] = [0.16, 0.51, 0.15, 0.18];
const SIDE: f32 = 14.;
const HEAD_HEIGHT: f32 = 29.;
const ROW_HEIGHT: f32 = 52.;
const LOOP_ROW_HEIGHT: f32 = 56.;
const CELL_GAP: f32 = 8.;
const ROW: &str = "definition";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tone {
    Quiet,
    Blue,
    Off,
}

pub fn is_from_a_repo(place: &DefinitionPlace) -> bool {
    matches!(place, DefinitionPlace::Repo { .. })
}

impl ArmsPage {
    pub(super) fn arms_table(&self, cx: &Context<ArmsPage>) -> Div {
        let query = self.search.read(cx).value().trim().to_string();
        let is_found = |row: &ArmRow| {
            let query = query.to_lowercase();
            [&row.name, &row.shown_name]
                .iter()
                .any(|name| name.to_lowercase().contains(&query))
        };
        let mut groups = self.arm_groups(cx);
        for group in &mut groups {
            group.rows.retain(is_found);
        }
        groups.retain(|group| query.is_empty() || !group.rows.is_empty());
        if groups.is_empty() && !query.is_empty() {
            return div().child(
                div()
                    .debug_selector(|| "no-arm-matches".to_string())
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(labels::no_arm_matches(&query)),
            );
        }
        let is_grouped = groups.len() > 1;
        let tables = groups.iter().map(|group| {
            let has_rows = !group.rows.is_empty();
            let rows = group
                .rows
                .iter()
                .map(|row| self.arm_row(row, group.folder.as_deref(), cx));
            let table = table(&labels::ARM_COLUMNS, &ARM_WIDTHS, rows, cx);
            self.with_heading(
                is_grouped,
                group.folder.as_deref(),
                has_rows.then_some(table),
                cx,
            )
        });
        div().flex().flex_col().gap(px(20.)).children(tables)
    }

    pub(super) fn loops_table(&self, cx: &Context<ArmsPage>) -> Div {
        let groups = self.loop_groups(cx);
        let is_grouped = groups.len() > 1;
        let tables = groups.iter().map(|group| {
            let has_rows = !group.rows.is_empty();
            let rows = group.rows.iter().map(|row| self.loop_row(row, cx));
            let table = table(&labels::LOOP_COLUMNS, &LOOP_WIDTHS, rows, cx);
            self.with_heading(
                is_grouped,
                group.folder.as_deref(),
                has_rows.then_some(table),
                cx,
            )
        });
        div().flex().flex_col().gap(px(20.)).children(tables)
    }

    fn with_heading(
        &self,
        is_grouped: bool,
        folder: Option<&Path>,
        table: Option<Div>,
        cx: &Context<ArmsPage>,
    ) -> Div {
        let heading = is_grouped.then(|| {
            let name = match folder {
                Some(folder) => labels::repo(&self.name_of(folder, cx)),
                None => labels::GLOBAL.to_string(),
            };
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().muted))
                .child(name)
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .children(heading)
            .children(self.trust_bar(folder, cx))
            .children(table)
    }

    fn repo_of(&self, place: &DefinitionPlace, cx: &Context<ArmsPage>) -> String {
        match place {
            DefinitionPlace::Repo { folder, .. } => self.name_of(folder, cx),
            DefinitionPlace::Yours { .. } | DefinitionPlace::Shipped => String::new(),
        }
    }

    fn arm_row(&self, row: &ArmRow, folder: Option<&Path>, cx: &Context<ArmsPage>) -> Div {
        match &row.read {
            Ok(read) => self.read_arm(row, read, folder, cx),
            Err(error) => {
                let from = labels::place(&row.place, "arms", &self.repo_of(&row.place, cx));
                self.broken_row(&row.shown_name, from, error, cx)
            }
        }
    }

    fn read_arm(
        &self,
        row: &ArmRow,
        read: &ReadArm,
        folder: Option<&Path>,
        cx: &Context<ArmsPage>,
    ) -> Div {
        let palette = cx.palette();
        let connection = self.connection.read(cx);
        let own = read.fields.model.as_ref();
        let model = shown_model(
            own.map(|model| (model, ModelSource::Arm)),
            connection.your_model(),
            connection.agents(),
        );
        let repo_name = folder.map_or_else(String::new, |folder| self.name_of(folder, cx));
        let under = labels::under_an_arm(&row.place, read, &repo_name);
        let tone = match (read.is_on(), &read.replaces) {
            (false, _) => Tone::Off,
            (true, Some(_)) => Tone::Blue,
            (true, None) => Tone::Quiet,
        };
        let text = hsla(if read.is_on() {
            palette.text_soft
        } else {
            palette.faint
        });
        let limit = connection
            .agents()
            .iter()
            .find(|agent| Some(&agent.name) == model.agent_id.as_ref())
            .and_then(|agent| labels::limit(&read.fields.tools, agent))
            .filter(|_| read.is_on())
            .map(|limit| match limit {
                Limit::ReadOnlyMode(text) => note(text, cx).text_color(hsla(palette.muted)),
                Limit::RunsCommands(text) => note(text, cx).text_color(hsla(palette.soon)),
            });
        let original = original(&row.name, &row.place, &row.shown_name);
        let links = self.links(DefinitionKind::Arm, original, cx);
        let cells = [
            name_cell(&row.shown_name, under, tone, Some(links), cx),
            text_cell(model.agent.clone(), cx).text_color(text),
            shown_model_cell(model, read.is_on(), cx),
            div()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(text)
                .child(labels::tools(&read.fields.tools)),
            text_cell(labels::stages(&read.stages), cx).text_color(text),
            self.on_cell(row, read, folder, cx),
        ];
        let conflict = read
            .replaces
            .as_ref()
            .and_then(labels::others_replace_it_too)
            .filter(|_| read.is_on())
            .map(|text| note(text, cx).text_color(hsla(palette.soon)));
        let failure = self
            .trouble_with(DefinitionKind::Arm, &row.name, cx)
            .map(|note| note.debug_selector(|| "cant-turn-the-arm".to_string()));
        let name = row.name.clone();
        with_notes(
            row_of(cells, &ARM_WIDTHS, ROW_HEIGHT),
            [limit, conflict, failure],
            cx,
        )
        .debug_selector(move || format!("arm-{name}"))
    }

    fn trouble_with(
        &self,
        kind: DefinitionKind,
        name: &str,
        cx: &Context<ArmsPage>,
    ) -> Option<Div> {
        let red = hsla(cx.palette().error);
        self.trouble
            .as_ref()
            .filter(|(of, broken, _)| *of == kind && broken == name)
            .map(|(_, _, reason)| note(reason.clone(), cx).text_color(red))
    }

    fn links(&self, kind: DefinitionKind, original: Original, cx: &Context<ArmsPage>) -> Div {
        let CopyOf { name, place } = original.copy.clone();
        let link = |what: &'static str| {
            let id = format!("{what}-{name}-{place:?}").to_lowercase();
            let selector = format!("{what}-{name}").to_lowercase();
            text_button(div().id(ElementId::Name(id.into())), what, cx)
                .debug_selector(move || selector)
                .child(what)
        };
        let copy = link(labels::COPY).on_click(cx.listener(move |page, _, window, cx| {
            page.copy(kind, original.clone(), window, cx);
        }));
        let edited = name.clone();
        let from = place.clone();
        let edit = link(labels::EDIT).on_click(cx.listener(move |page, _, window, cx| {
            page.edit(kind, &edited, &from, window, cx);
        }));
        div()
            .flex()
            .gap(px(4.))
            .text_role(TextRole::Small, cx)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hsla(cx.palette().tako_blue_text))
            .child(copy)
            .child("·")
            .child(edit)
    }

    fn on_cell(
        &self,
        row: &ArmRow,
        read: &ReadArm,
        folder: Option<&Path>,
        cx: &Context<ArmsPage>,
    ) -> Div {
        let name = row.name.clone();
        let folder: Option<PathBuf> = folder.map(Path::to_path_buf);
        let of = MenuOf::Arm {
            name: name.clone(),
            folder: folder.clone(),
        };
        let place = folder.as_deref().unwrap_or(Path::new("")).display();
        let id = ElementId::Name(format!("turn-{name}-{place}").into());
        let selector = format!("turn-{name}-{}", if read.is_on() { "off" } else { "on" });
        let switch = toggle(id, read.is_on(), cx);
        let switch = if self.is_open(&of) {
            let close = cx.listener(|page, _, window, cx| page.close_menu(window, cx));
            div().on_key_down(on_enter_or_space(close)).child(switch)
        } else {
            let open = cx.listener(move |page, _: &bool, window, cx| {
                page.open_off_menu(&name, folder.clone(), window, cx)
            });
            div().child(switch.on_click(open))
        };
        div().flex().child(
            div()
                .debug_selector(move || selector)
                .relative()
                .child(switch)
                .children(self.menu_under(&of, Anchor::TopRight)),
        )
    }

    fn loop_row(&self, row: &LoopRow, cx: &Context<ArmsPage>) -> Div {
        let from = labels::place(&row.place, "loops", &self.repo_of(&row.place, cx));
        match &row.read {
            Ok(read) => self.read_loop(row, read, from, cx),
            Err(error) => self.broken_row(&row.shown_name, from, error, cx),
        }
    }

    fn read_loop(
        &self,
        row: &LoopRow,
        read: &ReadLoop,
        from: String,
        cx: &Context<ArmsPage>,
    ) -> Div {
        let connection = self.connection.read(cx);
        let own = read.model.as_ref();
        let model = shown_model(
            own.map(|model| (model, ModelSource::Loop)),
            connection.your_model(),
            connection.agents(),
        );
        let original = original(&row.name, &row.place, &row.shown_name);
        let links = self.links(DefinitionKind::Loop, original, cx);
        let failure = self.trouble_with(DefinitionKind::Loop, &row.name, cx);
        let cells = [
            name_cell(&row.shown_name, from, Tone::Quiet, Some(links), cx),
            stops(&read.stops, cx),
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().text_soft))
                .child(labels::auto_picks_it_for(read.intent)),
            shown_model_cell(model, true, cx),
        ];
        let name = row.name.clone();
        with_notes(row_of(cells, &LOOP_WIDTHS, LOOP_ROW_HEIGHT), [failure], cx)
            .debug_selector(move || format!("loop-{name}"))
    }

    fn broken_row(
        &self,
        name: &str,
        from: String,
        error: &FileError,
        cx: &Context<ArmsPage>,
    ) -> Div {
        let path = error.path.clone();
        let shown_path = path.display().to_string();
        let asked = error.clone();
        let ask = button(
            ElementId::Name(format!("ask-{shown_path}").into()),
            ASK_AN_AGENT,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector({
            let name = name.to_string();
            move || format!("ask-about-{name}")
        })
        .on_click(cx.listener(move |page, _, _, cx| page.ask_about(&asked, cx)));
        let open = button(
            ElementId::Name(format!("open-{shown_path}").into()),
            labels::OPEN_FILE,
            ButtonKind::Primary,
            cx,
        )
        .on_click(move |_, _, cx| cx.open_with_system(&path));
        let red = hsla(cx.palette().error);
        let why = note(labels::why_it_fails(error), cx).text_color(red);
        let ask_error = self
            .ask_error
            .as_ref()
            .filter(|(path, _)| *path == error.path)
            .map(|(_, reason)| note(reason.clone(), cx).text_color(red));
        let row = div()
            .flex()
            .items_center()
            .gap(px(CELL_GAP))
            .min_h(px(ROW_HEIGHT))
            .px(px(SIDE))
            .child(
                name_cell(name, from, Tone::Quiet, None, cx)
                    .flex_1()
                    .min_w_0(),
            )
            .child(ask)
            .child(open);
        let selector = format!("broken-{name}");
        with_notes(row, [Some(why), ask_error], cx).debug_selector(move || selector)
    }
}

fn table<const N: usize>(
    names: &[&'static str; N],
    widths: &[f32; N],
    rows: impl Iterator<Item = Div>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let border = hsla(palette.border);
    let heads = names.map(|name| {
        div()
            .text_role(TextRole::Section, cx)
            .text_color(hsla(palette.muted))
            .child(name)
    });
    let head = row_of(heads, widths, HEAD_HEIGHT)
        .rounded_t(px(9.))
        .bg(hsla(palette.subtle));
    let rows = rows.map(move |row| row.border_t_1().border_color(border));
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(border)
        .bg(hsla(palette.background))
        .child(head)
        .children(rows)
}

fn row_of<const N: usize>(cells: [Div; N], widths: &[f32; N], height: f32) -> Div {
    let cells = cells
        .into_iter()
        .zip(widths)
        .map(|(cell, width)| cell.flex_none().w(relative(*width)).pr(px(CELL_GAP)));
    div()
        .flex()
        .items_center()
        .min_h(px(height))
        .px(px(SIDE))
        .children(cells)
}

fn with_notes<const N: usize>(row: Div, notes: [Option<Div>; N], cx: &App) -> Div {
    let hover = hsla(cx.palette().subtle);
    let notes: Vec<Div> = notes.into_iter().flatten().collect();
    div()
        .group(ROW)
        .flex()
        .flex_col()
        .hover(move |style| style.bg(hover))
        .child(row)
        .when(!notes.is_empty(), |row| {
            row.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .px(px(SIDE))
                    .pb(px(10.))
                    .children(notes),
            )
        })
}

fn note(text: String, cx: &App) -> Div {
    div().text_role(TextRole::Detail, cx).child(text)
}

fn text_cell(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .truncate()
        .text_role(TextRole::Detail, cx)
        .child(text.into())
}

fn original(name: &str, place: &DefinitionPlace, shown_name: &str) -> Original {
    Original {
        copy: CopyOf {
            name: name.to_string(),
            place: place.clone(),
        },
        shown_name: shown_name.to_string(),
    }
}

fn name_cell(name: &str, under: String, tone: Tone, links: Option<Div>, cx: &App) -> Div {
    let palette = cx.palette();
    let (name_color, under_color) = match tone {
        Tone::Quiet => (palette.text, palette.muted),
        Tone::Blue => (palette.text, palette.tako_blue_text),
        Tone::Off => (palette.muted, palette.muted),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(name_color))
                .child(visible(name)),
        )
        .child(under_the_name(under, under_color, links, cx))
}

fn under_the_name(text: String, color: Color, links: Option<Div>, cx: &App) -> Div {
    let has_links = links.is_some();
    let text = div()
        .truncate()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(color))
        .when(has_links, |text| {
            text.group_hover(ROW, |text| text.invisible())
        })
        .child(text);
    let links = links.map(|links| {
        links
            .absolute()
            .top_0()
            .left_0()
            .invisible()
            .group_hover(ROW, |links| links.visible())
    });
    div().relative().child(text).children(links)
}

fn shown_model_cell(model: ShownModel, is_on: bool, cx: &App) -> Div {
    let cell = model_cell(model.model, model.source, cx).gap(px(2.));
    if is_on { cell } else { cell.opacity(0.5) }
}

fn stops(stops: &[Stop], cx: &App) -> Div {
    let palette = cx.palette();
    let line = || div().w(px(8.)).h(px(1.)).bg(hsla(palette.border_strong));
    let chip = |stop: &Stop| {
        let (text, fill, border, color) = match stop {
            Stop::You => (
                labels::YOU.to_string(),
                palette.ice,
                palette.active,
                palette.tako_blue_text,
            ),
            Stop::Stage(name) => (
                labels::stage(name),
                palette.background,
                palette.border,
                palette.text_soft,
            ),
        };
        div()
            .px(px(10.))
            .py(px(5.))
            .rounded_full()
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(fill))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(color))
            .child(text)
    };
    let stops = stops.iter().enumerate().map(|(at, stop)| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.))
            .children((at > 0).then(line))
            .child(chip(stop))
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(3.))
        .gap_y(px(5.))
        .py(px(6.))
        .children(stops)
}
