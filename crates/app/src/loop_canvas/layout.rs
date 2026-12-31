use tako_protocol::loop_file::{LoopEntry, LoopFields, LoopStage, StageRuns};

pub const STAGE_WIDTH: f32 = 120.;
pub const WIDEST_STAGE: f32 = 176.;
pub const NODE_HEIGHT: f32 = 44.;
pub const NODE_GAP: f32 = 6.;
pub const NODE_SIDE: f32 = 8.;
pub const STAGE_HEAD: f32 = 28.;
pub const GATE: f32 = 48.;
pub const ARROW: f32 = 28.;
pub const FOOT_LINE: f32 = 14.;
const STAGE_END: f32 = 12.;
const BACK_DROP: f32 = 40.;
const BACK_NAME_HEIGHT: f32 = 24.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn middle_x(&self) -> f32 {
        self.x + self.width / 2.
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub at: usize,
    pub rect: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WayBack {
    pub from: f32,
    pub from_top: f32,
    pub to: f32,
    pub to_top: f32,
    pub bottom: f32,
    pub at: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub placed: Vec<Placed>,
    pub ways_back: Vec<WayBack>,
    pub last: Option<Rect>,
    pub width: f32,
    pub height: f32,
    pub middle: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

pub fn foot_lines(stage: &LoopStage) -> usize {
    usize::from(stage.runs != StageRuns::Once) + usize::from(stage.model.is_some())
}

pub fn is_on_the_canvas(entry: &LoopEntry) -> bool {
    match entry {
        LoopEntry::Stage(stage) => !stage.arms.is_empty(),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => true,
    }
}

pub fn lay_out(
    fields: &LoopFields,
    width_of: impl Fn(&LoopStage) -> f32,
    last: Option<Size>,
    goes_away: Option<usize>,
) -> Layout {
    let shown = fields.entries.iter().enumerate();
    let shown: Vec<(usize, Size)> = shown
        .filter(|(_, entry)| is_on_the_canvas(entry))
        .map(|(at, entry)| {
            let extra_feet = usize::from(goes_away == Some(at));
            (at, size(entry, extra_feet, &width_of))
        })
        .collect();
    let sizes = shown.iter().map(|(_, size)| *size).chain(last);
    let middle = sizes.map(|size| size.height).fold(GATE, f32::max) / 2.;
    let mut x = 0.;
    let mut place = |size: Size| {
        let rect = Rect {
            x,
            y: middle - size.height / 2.,
            width: size.width,
            height: size.height,
        };
        x += size.width + ARROW;
        rect
    };
    let placed: Vec<Placed> = shown
        .into_iter()
        .map(|(at, size)| Placed {
            at,
            rect: place(size),
        })
        .collect();
    let last = last.map(&mut place);
    let ways_back = ways_back(fields, &placed, middle * 2.);
    let below = ways_back.iter().map(|way| way.bottom + BACK_NAME_HEIGHT);
    Layout {
        width: (x - ARROW).max(0.),
        height: below.fold(middle * 2., f32::max),
        middle,
        placed,
        last,
        ways_back,
    }
}

fn size(entry: &LoopEntry, extra_feet: usize, width_of: impl Fn(&LoopStage) -> f32) -> Size {
    match entry {
        LoopEntry::Stage(stage) => Size {
            width: width_of(stage).clamp(STAGE_WIDTH, WIDEST_STAGE),
            height: stage_height(stage) + extra_feet as f32 * FOOT_LINE,
        },
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => Size {
            width: GATE,
            height: GATE,
        },
    }
}

fn stage_height(stage: &LoopStage) -> f32 {
    let nodes = stage.arms.len() as f32;
    let feet = foot_lines(stage) as f32 * FOOT_LINE;
    STAGE_HEAD + nodes * NODE_HEIGHT + (nodes - 1.).max(0.) * NODE_GAP + STAGE_END + feet
}

fn ways_back(fields: &LoopFields, placed: &[Placed], lowest: f32) -> Vec<WayBack> {
    let rect_of = |at: usize| Some(placed.iter().find(|own| own.at == at)?.rect);
    let stage_named = |name: &str| {
        let is_it =
            |entry: &LoopEntry| matches!(entry, LoopEntry::Stage(stage) if stage.name == name);
        fields.entries.iter().position(is_it)
    };
    let ways = fields.entries.iter().enumerate().filter_map(|(at, entry)| {
        let LoopEntry::Stage(stage) = entry else {
            return None;
        };
        let to = rect_of(stage_named(&stage.on_fail.as_ref()?.stage)?)?;
        Some((at, rect_of(at)?, to))
    });
    ways.enumerate()
        .map(|(row, (at, from, to))| WayBack {
            from: from.middle_x(),
            from_top: from.bottom(),
            to: to.middle_x(),
            to_top: to.bottom(),
            bottom: lowest + BACK_DROP + row as f32 * (BACK_DROP + BACK_NAME_HEIGHT),
            at,
        })
        .collect()
}

pub fn zoom_that_fits(layout: &Layout, width: f32, height: f32) -> f32 {
    let across = width / layout.width.max(1.);
    let down = height / layout.height.max(1.);
    let steps = (across.min(down).clamp(SMALLEST, 1.) * ZOOM_STEPS).floor();
    (steps / ZOOM_STEPS).max(SMALLEST)
}

pub const SMALLEST: f32 = 0.5;
pub const BIGGEST: f32 = 1.5;
const ZOOM_STEPS: f32 = 20.;

pub fn zoomed(zoom: f32, by: f32) -> f32 {
    ((zoom + by) * 10.)
        .round()
        .clamp(SMALLEST * 10., BIGGEST * 10.)
        / 10.
}

pub fn neighbor(fields: &LoopFields, at: usize, is_before: bool) -> Option<usize> {
    let shown = |other: &usize| is_on_the_canvas(&fields.entries[*other]);
    match is_before {
        true => (0..at.min(fields.entries.len())).rev().find(shown),
        false => (at + 1..fields.entries.len()).find(shown),
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::loop_file::{BackTo, LoopLearning};

    use super::*;

    fn stage(name: &str, arms: &[&str], back_to: Option<&str>) -> LoopEntry {
        LoopEntry::Stage(LoopStage {
            name: name.to_string(),
            arms: arms.iter().map(|arm| arm.to_string()).collect(),
            prompt: None,
            question: None,
            runs: StageRuns::Once,
            model: None,
            on_fail: back_to.map(|stage| BackTo {
                stage: stage.to_string(),
                most_times: 2,
            }),
        })
    }

    fn fields(entries: Vec<LoopEntry>) -> LoopFields {
        LoopFields {
            shown_name: None,
            intent: None,
            learning: LoopLearning::Auto,
            model: None,
            entries,
        }
    }

    fn feature() -> LoopFields {
        fields(vec![
            stage("read", &["reader", "researcher"], None),
            stage("predict", &[], None),
            LoopEntry::PlanGate,
            stage("write", &["writer"], None),
            stage("review", &["reviewer"], Some("write")),
        ])
    }

    #[test]
    fn stages_stand_next_to_each_other_around_one_line() {
        let layout = lay_out(&feature(), |_| STAGE_WIDTH, None, None);
        let places: Vec<usize> = layout.placed.iter().map(|own| own.at).collect();
        assert_eq!(places, [0, 2, 3, 4]);
        for pair in layout.placed.windows(2) {
            assert_eq!(pair[1].rect.x - pair[0].rect.right(), ARROW);
        }
        for own in &layout.placed {
            let middle = own.rect.y + own.rect.height / 2.;
            assert!((middle - layout.middle).abs() < 0.01);
        }
        assert_eq!(layout.width, layout.placed[3].rect.right());
    }

    #[test]
    fn the_way_back_goes_under_every_stage() {
        let layout = lay_out(&feature(), |_| STAGE_WIDTH, None, None);
        let [back] = layout.ways_back.as_slice() else {
            panic!("one stage sends work back");
        };
        assert_eq!(back.at, 4);
        assert_eq!(back.to, layout.placed[2].rect.middle_x());
        assert!(
            layout
                .placed
                .iter()
                .all(|own| own.rect.bottom() < back.bottom)
        );
        assert!(layout.height > back.bottom);
    }

    #[test]
    fn a_new_stage_stands_after_the_last_one() {
        let size = Size {
            width: 150.,
            height: 84.,
        };
        let layout = lay_out(&feature(), |_| 500., Some(size), None);
        let last = layout.last.expect("the new stage has a place");
        assert_eq!(last.x, layout.placed[3].rect.right() + ARROW);
        assert_eq!(layout.width, last.right());
        assert_eq!(layout.placed[0].rect.width, WIDEST_STAGE);
    }

    #[test]
    fn a_stage_that_goes_away_has_room_to_say_so() {
        let stays = lay_out(&feature(), |_| STAGE_WIDTH, None, None);
        let goes = lay_out(&feature(), |_| STAGE_WIDTH, None, Some(3));
        let height = |layout: &Layout, index: usize| layout.placed[index].rect.height;
        assert_eq!(height(&goes, 2), height(&stays, 2) + FOOT_LINE);
        assert_eq!(height(&goes, 3), height(&stays, 3));
    }

    #[test]
    fn fit_makes_the_loop_smaller_and_never_bigger() {
        let layout = lay_out(&feature(), |_| STAGE_WIDTH, None, None);
        assert_eq!(zoom_that_fits(&layout, 5000., 5000.), 1.);
        let zoom = zoom_that_fits(&layout, layout.width * 0.8, 5000.);
        assert!(zoom <= 0.8 && zoom > 0.7);
        assert_eq!(zoom_that_fits(&layout, 10., 10.), SMALLEST);
        assert_eq!(zoomed(1., 0.1), 1.1);
        assert_eq!(zoomed(BIGGEST, 0.1), BIGGEST);
    }

    #[test]
    fn a_stage_moves_past_the_ones_the_canvas_hides() {
        let feature = feature();
        assert_eq!(neighbor(&feature, 2, true), Some(0));
        assert_eq!(neighbor(&feature, 0, false), Some(2));
        assert_eq!(neighbor(&feature, 0, true), None);
        assert_eq!(neighbor(&feature, 4, false), None);
    }
}
