use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke, Unbind, actions};
use gpui_component::input::{Copy, Replace, ToggleCodeActions};
use tako_protocol::agent::PermissionMode;

use crate::appearance::{self, Appearance};
use crate::palette::view::{self as palette_view, OnlyGroup};
use crate::parts::picture_cards;
use crate::pull_requests::merge_order;
use crate::{
    clear_card, compare_card, editor, explain_card, flash_round, focus, guess_card,
    learning_session, menus, new_session, notes_page, plan_card, practice_page, session_view,
    settings_page, shell, side_pane, terminal_tab,
};

const OUTSIDE_THE_EDITOR: &str = "Workspace && !FileEditor";

actions!(
    tako,
    [
        Quit,
        CloseWindow,
        SaveFile,
        GoBackAFile,
        GoToDefinition,
        GoToDeclaration,
        GoToTypeDefinition,
        GoToImplementations,
        FindUses,
        ShowCalls,
        SwitchInlayHints,
        ShowSymbols,
        ShowProblems,
        NextProblem,
        PreviousProblem,
        ShowCompletion,
        ShowSignature,
        ShowQuickFixes,
        Rename,
        UndoRename,
        Format,
        OrganizeImports,
        Fold,
        Unfold,
        NewSession,
        NewNote,
        AddFolder,
        OpenInTerminal,
        StopSessionArms,
        DeleteShownSession,
        OpenSettings,
        ToggleCommandPalette,
        SearchSymbols,
        SearchText,
        StopAllAndQuit,
        InstallCli,
        CopyFromTerminal,
        PasteIntoTerminal,
        ClearTerminal,
        UseSameAppearanceAsMacOs,
        UseLightAppearance,
        UseDarkAppearance,
    ]
);

#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = tako, no_json)]
pub struct SetMode(pub PermissionMode);

pub fn register(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-k", ToggleCommandPalette, None),
        KeyBinding::new("shift-cmd-f", SearchText, None),
        KeyBinding::new("cmd-t", SearchSymbols, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("cmd-t", SearchSymbols, Some(palette_view::KEY_CONTEXT)),
        KeyBinding::new("cmd-n", NewSession, Some("Workspace")),
        KeyBinding::new("alt-cmd-n", NewNote, Some("Workspace")),
        KeyBinding::new("cmd-t", OpenInTerminal, Some(OUTSIDE_THE_EDITOR)),
        KeyBinding::new("cmd-c", Copy, Some("Workspace")),
        KeyBinding::new("cmd-s", SaveFile, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("cmd-s", SaveFile, Some(notes_page::note::KEY_CONTEXT)),
        KeyBinding::new("ctrl--", GoBackAFile, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("f12", GoToDefinition, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("shift-f12", FindUses, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("shift-cmd-o", ShowSymbols, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("shift-cmd-m", ShowProblems, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("f8", NextProblem, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("shift-f8", PreviousProblem, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new(
            "ctrl-space",
            ShowCompletion,
            Some(editor::view::KEY_CONTEXT),
        ),
        KeyBinding::new(
            "shift-cmd-space",
            ShowSignature,
            Some(editor::view::KEY_CONTEXT),
        ),
        KeyBinding::new("cmd-.", ShowQuickFixes, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("f2", Rename, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("shift-alt-f", Format, Some(editor::view::KEY_CONTEXT)),
        KeyBinding::new("cmd-c", CopyFromTerminal, Some(terminal_tab::KEY_CONTEXT)),
        KeyBinding::new("cmd-v", PasteIntoTerminal, Some(terminal_tab::KEY_CONTEXT)),
        KeyBinding::new(
            "shift-cmd-k",
            ClearTerminal,
            Some(terminal_tab::KEY_CONTEXT),
        ),
    ]);
    bind_the_fold_keys_of_your_keyboard(cx);
    cx.on_keyboard_layout_change(bind_the_fold_keys_of_your_keyboard)
        .detach();
    free_the_keys_a_text_takes(cx);
    palette_view::bind_keys(cx);
    new_session::bind_keys(cx);
    editor::symbols::bind_keys(cx);
    editor::language_server::edits::preview::bind_keys(cx);
    focus::bind_keys(cx);
    merge_order::card::bind_keys(cx);
    plan_card::bind_keys(cx);
    compare_card::bind_keys(cx);
    side_pane::map::bind_keys(cx);
    guess_card::bind_keys(cx);
    explain_card::bind_keys(cx);
    learning_session::bind_keys(cx);
    clear_card::bind_keys(cx);
    flash_round::bind_keys(cx);
    practice_page::bind_keys(cx);
    session_view::bind_keys(cx);
    settings_page::menu::bind_keys(cx);
    picture_cards::bind_keys(cx);
    cx.on_action(|_: &OpenSettings, cx| shell::open_settings(cx));
    cx.on_action(|_: &ToggleCommandPalette, cx| shell::toggle_palette(cx));
    cx.on_action(|_: &SearchSymbols, cx| shell::show_only(OnlyGroup::Symbols, cx));
    cx.on_action(|_: &SearchText, cx| shell::show_only(OnlyGroup::Text, cx));
    cx.on_action(|_: &Quit, cx| shell::quit(cx));
    cx.on_action(|_: &StopAllAndQuit, cx| shell::stop_all_and_quit(cx));
    cx.on_action(|_: &InstallCli, cx| shell::install_cli(cx));
    cx.on_action(|_: &UseSameAppearanceAsMacOs, cx| use_appearance(Appearance::SameAsMacOs, cx));
    cx.on_action(|_: &UseLightAppearance, cx| use_appearance(Appearance::Light, cx));
    cx.on_action(|_: &UseDarkAppearance, cx| use_appearance(Appearance::Dark, cx));
}

pub fn run_with_no_window(action: &dyn Action, cx: &mut App) -> bool {
    let action = action.as_any();
    if action.is::<Quit>() {
        shell::quit(cx);
    } else if action.is::<StopAllAndQuit>() {
        shell::stop_all_and_quit(cx);
    } else if action.is::<UseSameAppearanceAsMacOs>() {
        use_appearance(Appearance::SameAsMacOs, cx);
    } else if action.is::<UseLightAppearance>() {
        use_appearance(Appearance::Light, cx);
    } else if action.is::<UseDarkAppearance>() {
        use_appearance(Appearance::Dark, cx);
    } else {
        return false;
    }
    true
}

fn bind_the_fold_keys_of_your_keyboard(cx: &mut App) {
    let keyboard = cx.keyboard_mapper().clone();
    bind_the_fold_keys(
        |keys| keyboard.map_key_equivalent(keys, true).inner().clone(),
        cx,
    );
}

pub fn bind_the_fold_keys(on_your_keyboard: impl Fn(Keystroke) -> Keystroke, cx: &mut App) {
    let in_the_editor = KeyBindingContextPredicate::parse(editor::view::KEY_CONTEXT).unwrap();
    let in_the_editor = Rc::new(in_the_editor);
    let bind = |keys, action: Box<dyn Action>| {
        let keys = on_your_keyboard(Keystroke::parse(keys).unwrap());
        let keys = keys.unparse(cx.platform_info().os);
        KeyBinding::load(&keys, action, Some(in_the_editor.clone()), false, None, cx).unwrap()
    };
    let keys = [
        bind("alt-cmd-[", Box::new(Fold)),
        bind("alt-cmd-]", Box::new(Unfold)),
    ];
    cx.bind_keys(keys);
}

fn free_the_keys_a_text_takes(cx: &mut App) {
    let unbind = |keys, action: &dyn Action| {
        KeyBinding::new(keys, Unbind(action.name().into()), Some("Input"))
    };
    cx.bind_keys([
        unbind("cmd-shift-f", &Replace),
        unbind("cmd-.", &ToggleCodeActions),
    ]);
}

fn use_appearance(appearance: Appearance, cx: &mut App) {
    appearance::choose(appearance, cx);
    menus::set(cx);
    shell::connection(cx).update(cx, |connection, cx| {
        connection.save_appearance(appearance, cx)
    });
}
