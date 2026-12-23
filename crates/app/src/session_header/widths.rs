use gpui::{App, Hsla, SharedString, TextRun, Window, px};

use super::fit::{FolderWidths, ModeWidths, TerminalWidths, Widths};
use super::folders::BarFolder;
use crate::labels;
use crate::open_in_terminal::labels::OPEN_IN_TERMINAL;
use crate::open_in_terminal::{BETWEEN_THE_LABEL_AND_THE_KEYS, SHORTCUT};
use crate::theme::type_scale::TextRole;

const BADGE_CHIP: f32 = 24.;
const AROUND_THE_NAME: f32 = 6. + 8. - 4.;
const BEFORE_THE_BRANCH: f32 = 6.;
const AROUND_MORE_FOLDERS: f32 = 12.;
const AROUND_ADD_FOLDER: f32 = 18.;
const AROUND_THE_MODE: f32 = 38.;
const AROUND_STOP_ALL: f32 = 24.;
const AROUND_THE_TERMINAL_LABEL: f32 = 22.;
const TERMINAL_ICON: f32 = 29.;
const AROUND_GO: f32 = 24.;

pub struct BarContent<'a> {
    pub room: f32,
    pub title: &'a str,
    pub folders: &'a [BarFolder],
    pub mode: &'a str,
    pub has_stop_all: bool,
    pub has_go: bool,
}

struct Ruler<'a> {
    window: &'a Window,
    cx: &'a App,
}

impl Ruler<'_> {
    fn width(&self, text: &str, role: TextRole) -> f32 {
        let text = SharedString::from(text.to_string());
        let run = TextRun {
            len: text.len(),
            font: role.font(self.cx),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = px(role.style().size);
        let line = self
            .window
            .text_system()
            .shape_line(text, size, &[run], None);
        f32::from(line.width).ceil()
    }

    fn folder(&self, folder: &BarFolder) -> FolderWidths {
        let name = self.width(&folder.name(), TextRole::Detail);
        let with_name = BADGE_CHIP + AROUND_THE_NAME + name;
        let branch = folder.shown_branch().map_or(0., |branch| {
            BEFORE_THE_BRANCH + self.width(&branch, TextRole::MonoSmall)
        });
        FolderWidths {
            with_branch: with_name + branch,
            with_name,
            badge: BADGE_CHIP,
        }
    }

    fn mode(&self, mode: &str) -> ModeWidths {
        let with_prefix = format!("{}{mode}", labels::MODE_PREFIX);
        ModeWidths {
            with_prefix: AROUND_THE_MODE + self.width(&with_prefix, TextRole::Detail),
            short: AROUND_THE_MODE + self.width(mode, TextRole::Detail),
        }
    }

    fn terminal(&self) -> TerminalWidths {
        let label = AROUND_THE_TERMINAL_LABEL + self.width(OPEN_IN_TERMINAL, TextRole::Detail);
        let keys = self.width(SHORTCUT, TextRole::Small);
        TerminalWidths {
            with_keys: label + BETWEEN_THE_LABEL_AND_THE_KEYS + keys,
            label,
            icon: TERMINAL_ICON,
        }
    }
}

pub fn widths(content: &BarContent, window: &Window, cx: &App) -> Widths {
    let ruler = Ruler { window, cx };
    let more_folders = labels::more_folders(content.folders.len());
    Widths {
        room: content.room,
        title: ruler.width(content.title, TextRole::Heading),
        folders: content
            .folders
            .iter()
            .map(|folder| ruler.folder(folder))
            .collect(),
        more_folders: AROUND_MORE_FOLDERS + ruler.width(&more_folders, TextRole::Detail),
        add_folder: AROUND_ADD_FOLDER + ruler.width(labels::ADD_FOLDER, TextRole::Detail),
        mode: ruler.mode(content.mode),
        terminal: ruler.terminal(),
        stop_all: content
            .has_stop_all
            .then(|| AROUND_STOP_ALL + ruler.width(labels::STOP_ALL, TextRole::Detail)),
        go: content
            .has_go
            .then(|| AROUND_GO + ruler.width(labels::task::GO, TextRole::Button)),
    }
}
