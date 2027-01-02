use std::env;
use std::path::{Path, PathBuf};

use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, PathPromptOptions, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::bot::setup::{BotChange, BotKnowledge};
use tako_protocol::bot::{Bot, BotFields};
use tako_terminal::visible;

use super::draw::{SIDE, name, rows};
use super::mode::acts_without_you;
use super::servers::{ServerChoice, ServerState, choices};
use super::{Setting, fields_of, its_repo, labels};
use crate::bots_page::{BotsPage, OpenSettingsAt};
use crate::labels::home_path;
use crate::parts::button::{NamedButton, is_a_stop_for_tab, text_button};
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::pull_requests::draw::{blue_text, note};
use crate::settings_page::sections::Section;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SERVER_WIDTH: f32 = 180.;
const LOOKS_LATER: &str = "checked when it starts";
const READY: &str = "ready";

impl BotsPage {
    pub(super) fn what_it_reaches(
        &self,
        bot: &Bot,
        fields: &BotFields,
        cx: &Context<BotsPage>,
    ) -> Div {
        let reads = self.what_it_reads(bot, fields, cx);
        let servers = self.its_servers(bot, fields, cx);
        let warning = (!fields.mcp.is_empty()).then(|| strangers(cx));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(rows([reads, servers], cx))
            .children(warning)
    }

    fn what_it_reads(&self, bot: &Bot, fields: &BotFields, cx: &Context<BotsPage>) -> Div {
        let knows = &fields.knowledge;
        let library = BotKnowledge {
            library: !knows.library,
            ..knows.clone()
        };
        let notes = BotKnowledge {
            notes: !knows.notes,
            ..knows.clone()
        };
        let chips = knows.paths.iter().enumerate().map(|(place, path)| {
            let mut left = knows.clone();
            left.paths.remove(place);
            self.path_chip(place, path, left, cx)
        });
        let add = blue_text("add-files", labels::PLUS_FILES, cx)
            .on_click(cx.listener(|page, _, _, cx| page.pick_files(cx)));
        let line = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(24.))
            .gap_y(px(8.))
            .child(self.knows_box("knows-library", labels::LIBRARY, knows.library, library, cx))
            .child(self.knows_box("knows-notes", labels::NOTES, knows.notes, notes, cx))
            .children(chips)
            .child(add);
        let works_in_a_repo = bot.id.repo.is_some() || !fields.repos.is_empty();
        let besides = if works_in_a_repo {
            labels::BESIDES_THE_REPO
        } else {
            labels::BESIDES_ITS_FOLDER
        };
        block(labels::WHAT_IT_CAN_READ, besides, cx)
            .child(line)
            .children(self.why_it_isnt_saved(&bot.id, Setting::Knowledge, cx))
    }

    fn knows_box(
        &self,
        id: &'static str,
        label: &'static str,
        is_on: bool,
        after: BotKnowledge,
        cx: &Context<BotsPage>,
    ) -> Stateful<Div> {
        box_and_label(id.to_string(), label.to_string(), is_on, cx).on_click(cx.listener(
            move |page, _, _, cx| {
                page.change(Setting::Knowledge, BotChange::Knowledge(after.clone()), cx)
            },
        ))
    }

    fn path_chip(
        &self,
        place: usize,
        path: &str,
        left: BotKnowledge,
        cx: &Context<BotsPage>,
    ) -> Div {
        let palette = cx.palette();
        let remove = text_button(
            div().id(("stop-reading", place)),
            labels::STOP_READING_IT,
            cx,
        )
        .debug_selector(move || format!("stop-reading-{place}"))
        .text_color(hsla(palette.muted))
        .child("×")
        .on_click(cx.listener(move |page, _, _, cx| {
            page.change(Setting::Knowledge, BotChange::Knowledge(left.clone()), cx)
        }));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .max_w_full()
            .h(px(28.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border_strong))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::MonoSmall, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(path)),
            )
            .child(remove)
    }

    fn pick_files(&mut self, cx: &mut Context<BotsPage>) {
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some(labels::PICK_THE_FILES.into()),
        });
        let picked_for = self.selected.clone();
        cx.spawn(async move |page, cx| {
            let Ok(Ok(Some(paths))) = picking.await else {
                return;
            };
            page.update(cx, |page, cx| {
                if page.selected == picked_for {
                    page.let_it_read(&paths, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn let_it_read(&mut self, paths: &[PathBuf], cx: &mut Context<BotsPage>) {
        let Some((bot, fields)) = self
            .selected_bot()
            .and_then(|bot| Some((bot, fields_of(bot)?)))
        else {
            return;
        };
        let (id, repo) = (bot.id.clone(), its_repo(bot));
        let written = paths
            .iter()
            .map(|path| written_as(path, repo.as_deref()).ok_or(path));
        let written: Result<Vec<String>, &PathBuf> = written.collect();
        let mut knows = fields.knowledge.clone();
        match written {
            Ok(written) => {
                let known = knows.paths.clone();
                let more = written.into_iter().filter(|path| !known.contains(path));
                knows.paths.extend(more);
                if knows != fields.knowledge {
                    self.change(Setting::Knowledge, BotChange::Knowledge(knows), cx);
                }
            }
            Err(path) => {
                let why = labels::not_in_the_repo(path);
                self.say_why_not(id, Setting::Knowledge, why, cx);
            }
        }
    }

    fn its_servers(&self, bot: &Bot, fields: &BotFields, cx: &Context<BotsPage>) -> Div {
        let listed = self.settings.servers.as_ref();
        let listed = listed.filter(|(of, _)| *of == bot.id).map(|(_, list)| list);
        let shown = block(labels::MCP_SERVERS, labels::ONLY_THE_ONES_YOU_PICK, cx);
        let Some(list) = listed else {
            return shown;
        };
        let agent = self.connection.read(cx).your_model();
        let agent = agent.and_then(|model| model.agent.as_deref());
        let choices = choices(list, &fields.mcp, agent);
        let has_none = choices.is_empty();
        let each = choices
            .into_iter()
            .map(|server| self.server_row(server, fields, cx));
        let none = has_none.then(|| {
            let add = blue_text("add-a-server", labels::MCP_SERVERS, cx)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(OpenSettingsAt(Section::McpServers))));
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(note(labels::YOU_HAVE_NO_SERVERS, cx.palette().muted, cx))
                .child(add)
        });
        shown
            .child(div().flex().flex_col().gap(px(8.)).children(each))
            .children(none)
            .children(self.why_it_isnt_saved(&bot.id, Setting::Servers, cx))
    }

    fn server_row(&self, server: ServerChoice, fields: &BotFields, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let (says, color) = match &server.state {
            ServerState::Ready => (READY.to_string(), palette.success),
            ServerState::LooksWhenItStarts => (LOOKS_LATER.to_string(), palette.muted),
            ServerState::Needs(why) => (why.clone(), palette.soon),
        };
        let mut after = fields.mcp.clone();
        if server.is_on {
            after.retain(|one| *one != server.name);
        } else {
            after.push(server.name.clone());
        }
        let id = format!("server-{}", server.name);
        let turn = box_and_label(id, visible(&server.name), server.is_on, cx)
            .on_click(cx.listener(move |page, _, _, cx| page.pick_servers(after.clone(), cx)));
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex().flex_none().w(px(SERVER_WIDTH)).child(turn))
            .child(note(says, color, cx).min_w_0())
    }

    fn pick_servers(&mut self, servers: Vec<String>, cx: &mut Context<BotsPage>) {
        let Some((bot, fields)) = self
            .selected_bot()
            .and_then(|bot| Some((bot, fields_of(bot)?)))
        else {
            return;
        };
        if acts_without_you(fields.mode) && servers.len() > fields.mcp.len() {
            let why = labels::change_the_mode_first(fields.mode);
            self.say_why_not(bot.id.clone(), Setting::Servers, why, cx);
        } else {
            self.change(Setting::Servers, BotChange::Mcp(servers), cx);
        }
    }
}

fn written_as(path: &Path, repo: Option<&Path>) -> Option<String> {
    match repo {
        None => Some(home_path(path, env::home_dir().as_deref())),
        Some(repo) => {
            let inside = path.strip_prefix(repo).ok()?;
            (!inside.as_os_str().is_empty()).then(|| inside.display().to_string())
        }
    }
}

fn block(title: &'static str, says: &'static str, cx: &App) -> Div {
    let texts = div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(name(title, cx))
        .child(note(says, cx.palette().muted, cx));
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .px(px(SIDE))
        .py(px(10.))
        .child(texts)
}

fn box_and_label(id: String, label: String, is_on: bool, cx: &App) -> Stateful<Div> {
    let state = if is_on {
        CheckBoxState::On
    } else {
        CheckBoxState::Off
    };
    let selector = id.clone();
    let mark = check_box(format!("box-of-{id}"), state, cx).tab_stop(false);
    is_a_stop_for_tab(div().id(id).button_named(label.clone()))
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap(px(8.))
        .min_w_0()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .cursor_pointer()
        .child(mark)
        .child(div().min_w_0().truncate().child(label))
}

fn strangers(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "reads-strangers".to_string())
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(13.))
        .py(px(9.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.soon_border.mix(palette.soon_box, 0.5)))
        .bg(hsla(palette.soon_box))
        .child(note(labels::STRANGERS_TITLE, palette.soon, cx).text_role(TextRole::Button, cx))
        .child(note(labels::ADD_RULES_INSTEAD, palette.muted, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repo_bot_reads_paths_from_its_root() {
        let repo = Path::new("/Users/example/repos/api");
        let docs = Path::new("/Users/example/repos/api/docs/runbooks");
        assert_eq!(
            written_as(docs, Some(repo)).as_deref(),
            Some("docs/runbooks")
        );
        assert_eq!(written_as(Path::new("/tmp/other"), Some(repo)), None);
        assert_eq!(written_as(repo, Some(repo)), None);
        assert_eq!(
            written_as(Path::new("/opt/docs"), None).as_deref(),
            Some("/opt/docs")
        );
    }
}
