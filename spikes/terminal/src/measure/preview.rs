use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;

use super::headless::HeadlessTerminal;
use crate::core::CoreKind;
use crate::sample_log::LogKind;
use crate::screen::GridSize;

const PROGRAMS: [(&str, &str); 3] = [
    ("vim", "/usr/bin/vim --clean -n src/screen.rs\r"),
    ("htop", "htop\r"),
    ("log", "clear; cat target/preview.log\r"),
];
const START_UP: Duration = Duration::from_millis(1500);

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let log: Vec<u8> = LogKind::ALL
        .iter()
        .flat_map(|log_kind| log_kind.lines(10))
        .collect();
    fs::write(folder.join("preview.log"), log)?;
    for (name, command) in PROGRAMS {
        let mut terminal = HeadlessTerminal::start(kind, size)?;
        terminal.send(command);
        terminal.run_for(START_UP);
        let (width, height, pixels) = terminal.picture()?;
        let path = folder.join(format!("{}-{name}.png", kind.name()));
        let mut encoder = png::Encoder::new(BufWriter::new(File::create(&path)?), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
        println!("  target/{}-{name}.png", kind.name());
    }
    Ok(())
}
