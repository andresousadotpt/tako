use super::*;
use crate::previews::terminal::{Area, area, crop};

const SHORT_TITLE: &str = "Add retry to sync client";
const LONG_TITLE: &str = "Add retry with backoff to the sync client, and show it in the web app";
const EIGHT_FOLDERS: [&str; 8] = [SYNC, WEB, API, "infra", "docs", "mobile", "billing", "auth"];
const MOCKUP: &str = "ship-a-feature/187-top-bar-no-room.png";
const SIDEBAR: f32 = 260.;
const NARROW: f32 = 900.;
const SCALE: f32 = 2.;
const BAR_AND_TABS: f32 = 88.;

struct Bar {
    title: &'static str,
    folders: usize,
    is_working: bool,
    plan: Option<PlanState>,
    acts: Vec<Act>,
    height: f32,
}

impl Bar {
    fn with_a_plan(folders: usize) -> Bar {
        Bar {
            title: SHORT_TITLE,
            folders,
            is_working: false,
            plan: Some(PlanState::Waiting),
            acts: Vec::new(),
            height: BAR_AND_TABS,
        }
    }

    fn at_work(folders: usize) -> Bar {
        Bar {
            is_working: true,
            plan: None,
            ..Bar::with_a_plan(folders)
        }
    }

    fn scene(self, width: f32) -> Scene {
        let mut task = waiting(five_steps());
        match self.plan {
            Some(state) => task.plan.as_mut().expect("a plan").state = state,
            None => task.plan = None,
        }
        Scene {
            window: (width, 780.),
            arms: json!([sample_arm("writer", "claude-code", self.is_working)]),
            acts: self.acts,
            session: self.title,
            folders: Some(EIGHT_FOLDERS[..self.folders].to_vec()),
            mode: "accept_edits",
            ..Scene::of(task)
        }
    }

    fn area(&self, width: f32) -> Area {
        area(SIDEBAR, 0., width - SIDEBAR, self.height)
    }
}

fn stacked(pictures: &[Picture]) -> Picture {
    Picture {
        width: pictures[0].width,
        height: pictures.iter().map(|picture| picture.height).sum(),
        pixels: pictures
            .iter()
            .flat_map(|picture| picture.pixels.iter().copied())
            .collect(),
    }
}

fn preview_bars(name: &str, width: f32, bars: fn() -> Vec<Bar>) {
    let render = |mode| {
        let pictures: Vec<Picture> = bars()
            .into_iter()
            .map(|bar| {
                let area = bar.area(width);
                crop(&render_scene(mode, &bar.scene(width)), area, SCALE)
            })
            .collect();
        stacked(&pictures)
    };
    let light = render(ThemeMode::Light);
    let folder = output_folder();
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(
        &render(ThemeMode::Dark),
        &folder.join(format!("{name}-dark.png")),
    );
    let mockup = read_png(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(MOCKUPS)
            .join(MOCKUP),
    );
    write_png(
        &side_by_side(&mockup, &half_size(&light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

fn narrow_bars() -> Vec<Bar> {
    let tightest = Bar {
        title: LONG_TITLE,
        is_working: true,
        plan: Some(PlanState::Writing),
        ..Bar::with_a_plan(8)
    };
    let long_title = Bar {
        title: LONG_TITLE,
        ..Bar::with_a_plan(3)
    };
    let mut bars: Vec<Bar> = [2, 3, 8].map(Bar::with_a_plan).into();
    bars.extend([2, 3, 8].map(Bar::at_work));
    bars.extend([long_title, tightest]);
    bars
}

fn pointed_at(title: &'static str, folders: usize, left: f32) -> Bar {
    Bar {
        title,
        acts: vec![Act::Point(SIDEBAR + left, 24.), Act::Wait],
        ..Bar::with_a_plan(folders)
    }
}

fn bars_you_point_at() -> Vec<Bar> {
    let list = Bar {
        acts: vec![Act::Click(SIDEBAR + 268., 24.)],
        height: 258.,
        ..Bar::with_a_plan(8)
    };
    vec![
        list,
        pointed_at(SHORT_TITLE, 8, 268.),
        pointed_at(SHORT_TITLE, 8, 234.),
        pointed_at(SHORT_TITLE, 8, 531.),
        pointed_at(LONG_TITLE, 3, 60.),
    ]
}

fn wide_bars() -> Vec<Bar> {
    let long_title = Bar {
        title: LONG_TITLE,
        ..Bar::at_work(8)
    };
    vec![Bar::with_a_plan(3), Bar::with_a_plan(8), long_title]
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn top_bar_screens() {
    preview_bars("187-top-bar-narrow", NARROW, narrow_bars);
    preview_bars("187-top-bar-pointed-at", NARROW, bars_you_point_at);
    preview_bars("187-top-bar-wide", SCREEN_WIDTH, wide_bars);
}
