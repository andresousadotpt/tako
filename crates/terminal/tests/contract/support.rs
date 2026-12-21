use tako_terminal::{GhosttyCore, GridSize, Rgb, Screen, TerminalColors, TerminalCore};

pub const SIZE: GridSize = GridSize {
    columns: 80,
    rows: 24,
    cell_width: 8,
    cell_height: 16,
};

pub fn core_with(output: &[u8]) -> GhosttyCore {
    let mut core = GhosttyCore::new(SIZE).unwrap();
    core.feed(output);
    core
}

pub fn screen_of(core: &mut GhosttyCore) -> Screen {
    let mut screen = Screen::default();
    core.read_changed_rows(&mut screen);
    screen
}

pub fn lines(screen: &Screen) -> Vec<String> {
    let mut lines: Vec<String> = (0..screen.rows.len())
        .map(|row| screen.row_text(row))
        .collect();
    let used = lines
        .iter()
        .rposition(|line| !line.is_empty())
        .map_or(0, |last| last + 1);
    lines.truncate(used);
    lines
}

pub fn without_revisions(mut screen: Screen) -> Screen {
    screen.revision = 0;
    for row in &mut screen.rows {
        row.revision = 0;
    }
    screen
}

pub fn numbered_lines(count: usize) -> Vec<u8> {
    (1..=count)
        .flat_map(|line| format!("line {line}\r\n").into_bytes())
        .collect()
}

pub fn colors(dark: bool) -> TerminalColors {
    let gray = |value: u8| Rgb {
        red: value,
        green: value,
        blue: value,
    };
    let (text, background) = if dark { (230, 20) } else { (20, 250) };
    TerminalColors {
        text: gray(text),
        background: gray(background),
        cursor: gray(128),
        colors: std::array::from_fn(|index| gray(u8::try_from(index).unwrap() * 10)),
        dark,
    }
}
