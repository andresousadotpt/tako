use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use gpui::{AppContext, HeadlessAppContext, Render, px, size};
use gpui_component::ThemeMode;

use crate::parts::sheet::{self, PartsSheet};
use crate::theme;

const MOCKUPS: &str = "../../design/previews";

struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn output_folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/previews");
    fs::create_dir_all(&folder).expect("can't make target/previews");
    folder
}

fn headless_app() -> HeadlessAppContext {
    let text_system = std::sync::Arc::new(gpui_platform_apple::AppleTextSystem::new());
    HeadlessAppContext::with_platform(
        text_system,
        std::sync::Arc::new(crate::assets::source()),
        gpui_platform::current_headless_renderer,
    )
}

fn render<V: Render + 'static>(
    mode: ThemeMode,
    width: f32,
    height: f32,
    build: impl FnOnce() -> V + 'static,
) -> Picture {
    let mut cx = headless_app();
    cx.update(|cx| {
        gpui_component::init(cx);
        theme::init(cx);
        theme::apply(mode, cx);
    });
    let window = cx
        .open_window(size(px(width), px(height)), |_, cx| cx.new(|_| build()))
        .expect("can't open the headless window");
    cx.run_until_parked();
    let image = cx
        .capture_screenshot(window.into())
        .expect("can't render the window");
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn read_png(path: &Path) -> Picture {
    let decoder = png::Decoder::new(std::io::BufReader::new(
        File::open(path).unwrap_or_else(|error| panic!("can't open {}: {error}", path.display())),
    ));
    let mut reader = decoder.read_info().expect("can't read the PNG header");
    let mut pixels = vec![0; reader.output_buffer_size().expect("PNG too large")];
    let frame = reader.next_frame(&mut pixels).expect("can't read the PNG");
    pixels.truncate(frame.buffer_size());
    let pixels = match frame.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::Rgb => pixels
            .chunks(3)
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect(),
        other => panic!("{} is {other:?}, not RGB or RGBA", path.display()),
    };
    Picture {
        width: frame.width,
        height: frame.height,
        pixels,
    }
}

fn write_png(picture: &Picture, path: &Path) {
    let file = File::create(path)
        .unwrap_or_else(|error| panic!("can't write {}: {error}", path.display()));
    let mut encoder = png::Encoder::new(BufWriter::new(file), picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&picture.pixels))
        .unwrap_or_else(|error| panic!("can't write {}: {error}", path.display()));
    println!("wrote {}", path.display());
}

fn side_by_side(left: &Picture, right: &Picture) -> Picture {
    const GAP: u32 = 24;
    let width = left.width + GAP + right.width;
    let height = left.height.max(right.height);
    let mut pixels = vec![255; (width * height * 4) as usize];
    for (picture, offset) in [(left, 0), (right, left.width + GAP)] {
        let row_bytes = (picture.width * 4) as usize;
        for row in 0..picture.height as usize {
            let from = row * row_bytes;
            let to = (row * width as usize + offset as usize) * 4;
            pixels[to..to + row_bytes].copy_from_slice(&picture.pixels[from..from + row_bytes]);
        }
    }
    Picture {
        width,
        height,
        pixels,
    }
}

fn preview<V: Render + 'static>(
    name: &str,
    mockup: &str,
    width: f32,
    height: f32,
    build: impl Fn() -> V + Clone + 'static,
) {
    let folder = output_folder();
    let light = render(ThemeMode::Light, width, height, build.clone());
    let dark = render(ThemeMode::Dark, width, height, build);
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    let mockup = read_png(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(MOCKUPS)
            .join(mockup),
    );
    write_png(
        &side_by_side(&mockup, &light),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn parts_sheet() {
    preview(
        "parts",
        "shared/parts.png",
        sheet::WIDTH,
        sheet::HEIGHT,
        || PartsSheet,
    );
}

#[test]
#[ignore = "needs macOS's text system: run with make previews"]
fn the_bundled_fonts_load() {
    let mut cx = headless_app();
    let names = cx.update(|cx| {
        theme::init(cx);
        cx.text_system().all_font_names()
    });
    for font in [
        theme::fonts::DEFAULT_UI_FONT,
        theme::fonts::DEFAULT_MONO_FONT,
    ] {
        assert!(names.iter().any(|name| name == font), "{font} isn't loaded");
    }
}
