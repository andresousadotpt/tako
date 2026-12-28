pub const GAP: f32 = 8.;
pub const LEFT_SIDE: f32 = 20.;
pub const RIGHT_SIDE: f32 = 16.;
pub const AFTER_THE_TITLE: f32 = 4.;
const TITLE_KEEPS: f32 = 160.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderForm {
    WithBranch,
    WithName,
    Badge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalForm {
    WithKeys,
    Label,
    Icon,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FolderWidths {
    pub with_branch: f32,
    pub with_name: f32,
    pub badge: f32,
}

impl FolderWidths {
    fn of(self, form: FolderForm) -> f32 {
        match form {
            FolderForm::WithBranch => self.with_branch,
            FolderForm::WithName => self.with_name,
            FolderForm::Badge => self.badge,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModeWidths {
    pub with_prefix: f32,
    pub short: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerminalWidths {
    pub with_keys: f32,
    pub label: f32,
    pub icon: f32,
}

impl TerminalWidths {
    fn of(self, form: TerminalForm) -> f32 {
        match form {
            TerminalForm::WithKeys => self.with_keys,
            TerminalForm::Label => self.label,
            TerminalForm::Icon => self.icon,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Widths {
    pub room: f32,
    pub title: f32,
    pub folders: Vec<FolderWidths>,
    pub more_folders: f32,
    pub add_folder: f32,
    pub mode: ModeWidths,
    pub tokens: Option<f32>,
    pub terminal: TerminalWidths,
    pub stop_all: Option<f32>,
    pub go: Option<f32>,
    pub push: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub folders: FolderForm,
    pub shown_folders: usize,
    pub mode_has_prefix: bool,
    pub shows_tokens: bool,
    pub terminal: TerminalForm,
}

impl Widths {
    pub fn shape(&self, is_narrow: bool) -> Shape {
        let shortest_title = self.title.min(TITLE_KEEPS);
        let mut shapes = Vec::new();
        if !is_narrow {
            let with_names = self.roomy(FolderForm::WithName);
            shapes.push((with_tokens(self.roomy(FolderForm::WithBranch)), self.title));
            shapes.push((with_tokens(with_names), self.title));
            shapes.push((with_names, self.title));
            shapes.push((with_names, shortest_title));
        }
        shapes.push((self.roomy(FolderForm::Badge), shortest_title));
        shapes.push((self.short(TerminalForm::Label), shortest_title));
        let tightest = self.short(TerminalForm::Icon);
        let fits = |(shape, title): &(Shape, f32)| self.room_for_the_title(shape) >= *title;
        shapes
            .into_iter()
            .chain(folded(tightest).map(|shape| (shape, shortest_title)))
            .find(fits)
            .map_or_else(|| folded(tightest).last().unwrap_or(tightest), |fit| fit.0)
    }

    fn roomy(&self, folders: FolderForm) -> Shape {
        Shape {
            folders,
            shown_folders: self.folders.len(),
            mode_has_prefix: true,
            shows_tokens: false,
            terminal: TerminalForm::WithKeys,
        }
    }

    fn short(&self, terminal: TerminalForm) -> Shape {
        Shape {
            mode_has_prefix: false,
            terminal,
            ..self.roomy(FolderForm::Badge)
        }
    }

    pub fn room_for_the_title(&self, shape: &Shape) -> f32 {
        let folders = self.folders.iter().take(shape.shown_folders);
        let is_folded = shape.shown_folders < self.folders.len();
        let mode = if shape.mode_has_prefix {
            self.mode.with_prefix
        } else {
            self.mode.short
        };
        let left = folders
            .map(|folder| folder.of(shape.folders))
            .chain(is_folded.then_some(self.more_folders))
            .chain([self.add_folder]);
        let right = [mode, self.terminal.of(shape.terminal)]
            .into_iter()
            .chain(self.tokens.filter(|_| shape.shows_tokens))
            .chain(self.stop_all)
            .chain(self.go)
            .chain(self.push);
        let taken: f32 = left.chain(right).map(|width| GAP + width).sum();
        self.room - LEFT_SIDE - AFTER_THE_TITLE - taken - GAP - RIGHT_SIDE
    }
}

fn with_tokens(shape: Shape) -> Shape {
    Shape {
        shows_tokens: true,
        ..shape
    }
}

fn folded(tightest: Shape) -> impl Iterator<Item = Shape> {
    let fewest = tightest.shown_folders.min(1);
    (fewest..=tightest.shown_folders)
        .rev()
        .map(move |shown_folders| Shape {
            shown_folders,
            ..tightest
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NARROW_ROOM: f32 = 640.;
    const WIDE_ROOM: f32 = 1_180.;
    const SHORT_TITLE: f32 = 158.;
    const LONG_TITLE: f32 = 430.;
    const STOP_ALL: Option<f32> = Some(66.);
    const GO: Option<f32> = Some(70.);

    fn bar(
        room: f32,
        title: f32,
        folders: usize,
        stop_all: Option<f32>,
        go: Option<f32>,
    ) -> Widths {
        Widths {
            room,
            title,
            folders: vec![
                FolderWidths {
                    with_branch: 180.,
                    with_name: 95.,
                    badge: 24.,
                };
                folders
            ],
            more_folders: 28.,
            add_folder: 65.,
            mode: ModeWidths {
                with_prefix: 148.,
                short: 109.,
            },
            tokens: Some(100.),
            terminal: TerminalWidths {
                with_keys: 140.,
                label: 115.,
                icon: 29.,
            },
            stop_all,
            go,
            push: None,
        }
    }

    fn wide(title: f32, folders: usize, stop_all: Option<f32>, go: Option<f32>) -> Shape {
        bar(WIDE_ROOM, title, folders, stop_all, go).shape(false)
    }

    fn narrow(title: f32, folders: usize, stop_all: Option<f32>, go: Option<f32>) -> Shape {
        bar(NARROW_ROOM, title, folders, stop_all, go).shape(true)
    }

    #[test]
    fn everything_shows_when_it_fits() {
        let shape = wide(SHORT_TITLE, 2, None, GO);
        assert_eq!(shape.folders, FolderForm::WithBranch);
        assert!(shape.mode_has_prefix);
        assert_eq!(shape.terminal, TerminalForm::WithKeys);
    }

    #[test]
    fn the_branches_leave_before_a_long_title_gets_cut() {
        let widths = bar(WIDE_ROOM, 380., 2, None, GO);
        let shape = widths.shape(false);
        assert_eq!(shape.folders, FolderForm::WithName);
        assert!(widths.room_for_the_title(&shape) >= widths.title);
    }

    #[test]
    fn the_tokens_go_before_a_title_is_cut_and_never_show_in_a_narrow_window() {
        assert!(wide(SHORT_TITLE, 2, None, GO).shows_tokens);
        let widths = bar(WIDE_ROOM, 380., 2, None, GO);
        let shape = widths.shape(false);
        assert!(!shape.shows_tokens);
        assert!(widths.room_for_the_title(&shape) >= widths.title);
        let narrow = bar(WIDE_ROOM, SHORT_TITLE, 1, None, None).shape(true);
        assert!(!narrow.shows_tokens);
    }

    #[test]
    fn a_long_title_gets_cut_before_the_folder_names_go() {
        let widths = bar(WIDE_ROOM, LONG_TITLE, 4, None, GO);
        let shape = widths.shape(false);
        assert_eq!(shape.folders, FolderForm::WithName);
        let room = widths.room_for_the_title(&shape);
        assert!((TITLE_KEEPS..LONG_TITLE).contains(&room), "{room}");
    }

    #[test]
    fn the_folder_names_go_before_the_buttons_get_shorter() {
        let shape = wide(LONG_TITLE, 8, STOP_ALL, None);
        assert_eq!(shape.folders, FolderForm::Badge);
        assert_eq!(shape.shown_folders, 8);
        assert!(shape.mode_has_prefix);
        assert_eq!(shape.terminal, TerminalForm::WithKeys);
    }

    #[test]
    fn a_narrow_window_never_shows_a_folder_name() {
        let shape = bar(WIDE_ROOM, SHORT_TITLE, 1, None, None).shape(true);
        assert_eq!(shape.folders, FolderForm::Badge);
        assert!(shape.mode_has_prefix);
    }

    #[test]
    fn the_mode_and_the_terminal_button_get_shorter_together() {
        let shape = narrow(SHORT_TITLE, 2, None, None);
        assert!(!shape.mode_has_prefix);
        assert_eq!(shape.terminal, TerminalForm::Label);
    }

    #[test]
    fn then_the_terminal_button_is_an_icon() {
        for (stop_all, go) in [(None, GO), (STOP_ALL, None)] {
            let shape = narrow(SHORT_TITLE, 3, stop_all, go);
            assert_eq!(shape.terminal, TerminalForm::Icon);
            assert_eq!(shape.shown_folders, 3);
        }
    }

    #[test]
    fn then_the_last_folders_fold() {
        assert_eq!(narrow(SHORT_TITLE, 8, None, GO).shown_folders, 2);
        assert_eq!(narrow(SHORT_TITLE, 8, STOP_ALL, None).shown_folders, 3);
    }

    #[test]
    fn the_first_folder_stays_and_the_title_gets_what_is_left() {
        let widths = bar(NARROW_ROOM, LONG_TITLE, 8, STOP_ALL, GO);
        let shape = widths.shape(true);
        assert_eq!(shape.shown_folders, 1);
        let room = widths.room_for_the_title(&shape);
        assert!((100. ..TITLE_KEEPS).contains(&room), "{room}");
    }

    #[test]
    fn a_session_with_no_folder_has_nothing_to_fold() {
        let shape = bar(100., LONG_TITLE, 0, STOP_ALL, GO).shape(true);
        assert_eq!(shape.shown_folders, 0);
    }
}
