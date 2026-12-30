use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, ClickEvent, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Input;
use gpui_component::{Icon, Sizable};
use gpui_kit_assets::IconName;

use super::labels;
use super::{ArmsPage, Group, MenuOf, Show, Tab};
use crate::loop_canvas::LoopCanvas;
use crate::parts::button::text_button;
use crate::parts::dropdown::CHEVRON;
use crate::parts::menu::{opens_a_menu, under_a_control_in_a_dialog, under_the_control};
use crate::pull_requests::draw::main_button;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const TAB_HEIGHT: f32 = 23.;
const FILTER_HEIGHT: f32 = 25.;

impl ArmsPage {
    fn head(&self, cx: &Context<ArmsPage>) -> Div {
        let palette = cx.palette();
        let shown = self.shown(cx);
        let repo = match &shown {
            Show::Repo(folder) => Some(self.name_of(folder, cx)),
            Show::Global | Show::AllRepos => None,
        };
        let kind = match self.tab {
            Tab::Arms => labels::ARMS,
            Tab::Loops => labels::LOOPS,
        };
        let line = labels::what_you_see(kind, repo.as_deref(), shown == Show::AllRepos);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(9.))
            .child(
                div()
                    .text_role(TextRole::Title, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::TITLE),
            )
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(line),
            )
    }

    fn tabs(&self, cx: &Context<ArmsPage>) -> Div {
        let arms = rows_in(&self.arm_groups(cx));
        let loops = rows_in(&self.loop_groups(cx));
        let new = match self.tab {
            Tab::Arms => labels::PLUS_NEW_ARM,
            Tab::Loops => labels::PLUS_NEW_LOOP,
        };
        let new = main_button("new-definition", new, cx)
            .on_click(cx.listener(|page, _, window, cx| page.open_an_empty_form(window, cx)));
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(2.))
                    .p(px(3.))
                    .rounded(px(8.))
                    .bg(hsla(cx.palette().fill))
                    .child(self.tab_button(Tab::Arms, "arms-tab", labels::ARMS, arms, cx))
                    .child(self.tab_button(Tab::Loops, "loops-tab", labels::LOOPS, loops, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .child(self.default_loop(cx))
                    .child(new),
            )
    }

    fn tab_button(
        &self,
        tab: Tab,
        id: &'static str,
        name: &'static str,
        count: SharedString,
        cx: &Context<ArmsPage>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let is_picked = self.tab == tab;
        let (role, color) = if is_picked {
            (TextRole::Button, palette.text)
        } else {
            (TextRole::Detail, palette.muted)
        };
        let lifted = hsla(palette.background);
        text_button(div().id(id), name, cx)
            .debug_selector(move || id.to_string())
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(TAB_HEIGHT))
            .px(px(12.))
            .rounded(px(6.))
            .text_role(role, cx)
            .text_color(hsla(color))
            .when(is_picked, |button| button.bg(lifted).shadow_sm())
            .on_click(cx.listener(move |page, _, _, cx| page.pick_tab(tab, cx)))
            .child(name)
            .child(count)
    }

    fn filters(&self, cx: &Context<ArmsPage>) -> Div {
        let palette = cx.palette();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::SHOW),
            )
            .child(self.scopes(cx))
            .child(self.search_field(cx))
    }

    fn scopes(&self, cx: &Context<ArmsPage>) -> Div {
        let shown = self.shown(cx);
        let repo = match &shown {
            Show::Repo(folder) => Some(folder.clone()),
            Show::Global | Show::AllRepos => self.first_repo(cx),
        };
        let repo = repo.map(|folder| {
            let is_picked = shown == Show::Repo(folder.clone());
            let name = labels::this_repo(&self.name_of(&folder, cx));
            let button = scope("show-this-repo", name, is_picked, cx).child(CHEVRON);
            let open = cx.listener(move |page, _, window, cx| {
                if is_picked {
                    page.open_repos_menu(window, cx);
                } else {
                    page.show(Show::Repo(folder.clone()), cx);
                }
            });
            div()
                .relative()
                .child(self.opens(&MenuOf::Repos, button, open, cx))
                .children(self.menu_under(&MenuOf::Repos, Anchor::TopLeft))
        });
        let other = |id, name: &str, show: Show| {
            scope(id, name.to_string(), shown == show, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.show(show.clone(), cx)))
        };
        div()
            .flex()
            .flex_none()
            .h(px(FILTER_HEIGHT))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(cx.palette().border))
            .children(repo)
            .child(other("show-global", labels::GLOBAL_ONLY, Show::Global))
            .child(other("show-all", labels::ALL_REPOS_GROUPED, Show::AllRepos))
    }

    pub(super) fn is_open(&self, of: &MenuOf) -> bool {
        self.menu.as_ref().is_some_and(|menu| menu.of == *of)
    }

    pub(super) fn opens(
        &self,
        of: &MenuOf,
        control: Stateful<Div>,
        open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        cx: &Context<ArmsPage>,
    ) -> Stateful<Div> {
        let close = cx.listener(|page, _, window, cx| page.close_menu(window, cx));
        opens_a_menu(control, self.is_open(of), open, close)
    }

    pub(super) fn menu_under(&self, of: &MenuOf, anchor: Anchor) -> Option<Div> {
        let menu = self.menu.as_ref().filter(|menu| menu.of == *of)?;
        Some(under_the_control(menu.view.clone(), anchor))
    }

    pub(super) fn menu_over_the_form(&self, of: &MenuOf, anchor: Anchor) -> Option<Div> {
        let menu = self.menu.as_ref().filter(|menu| menu.of == *of)?;
        Some(under_a_control_in_a_dialog(menu.view.clone(), anchor))
    }

    fn search_field(&self, cx: &App) -> Div {
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(cx.palette().muted));
        let input = Input::new(&self.search)
            .small()
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Detail, cx);
        div()
            .debug_selector(|| "search-arms".to_string())
            .flex_1()
            .min_w_0()
            .child(Styled::h(input, px(FILTER_HEIGHT)))
    }
}

fn rows_in<Row>(groups: &[Group<Row>]) -> SharedString {
    let rows: usize = groups.iter().map(|group| group.rows.len()).sum();
    rows.to_string().into()
}

fn scope(id: &'static str, name: String, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let fill = hsla(palette.fill);
    let blue = hsla(palette.tako_blue);
    let (role, color) = if is_picked {
        (TextRole::Button, palette.on_tako_blue)
    } else {
        (TextRole::Detail, palette.text_soft)
    };
    text_button(div().id(id), name.clone(), cx)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h_full()
        .px(px(10.))
        .rounded(px(5.))
        .text_role(role, cx)
        .text_color(hsla(color))
        .map(|button| match is_picked {
            true => button.bg(blue),
            false => button.hover(move |style| style.bg(fill)),
        })
        .child(name)
}

impl Render for ArmsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) -> impl IntoElement {
        match &self.canvas {
            Some(canvas) => {
                let canvas = canvas.view.clone();
                self.page_of(canvas, window, cx).into_any_element()
            }
            None => self.list(window, cx).into_any_element(),
        }
    }
}

impl ArmsPage {
    fn page_of(&self, canvas: Entity<LoopCanvas>, window: &Window, cx: &Context<ArmsPage>) -> Div {
        div()
            .debug_selector(|| "arms-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .pt(px(28.))
            .px(px(PADDING))
            .pb(px(PADDING))
            .child(canvas)
            .children(self.form(window, cx))
    }

    fn list(&self, window: &Window, cx: &Context<ArmsPage>) -> Stateful<Div> {
        let error = self.cant_list.clone().map(|error| {
            div()
                .debug_selector(|| "cant-list-arms".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().error))
                .child(error)
        });
        div()
            .id("arms-page")
            .debug_selector(|| "arms-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pt(px(28.))
            .px(px(PADDING))
            .pb(px(PADDING))
            .child(self.head(cx))
            .child(self.tabs(cx).flex_none().mt(px(23.)))
            .children((self.tab == Tab::Arms).then(|| self.filters(cx).mt(px(12.))))
            .children(
                self.default_loop_not_saved(cx)
                    .map(|error| error.mt(px(12.))),
            )
            .children(error.map(|error| error.mt(px(12.))))
            .child(
                match self.tab {
                    Tab::Arms => self.arms_table(cx),
                    Tab::Loops => self.loops_table(cx),
                }
                .flex_none()
                .mt(px(12.)),
            )
            .children(self.form(window, cx))
    }
}
