use std::time::Instant;

use gpui::{App, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub draw_start: Instant,
    pub shown: Instant,
}

pub type ReadFrames = Box<dyn FnMut() -> Vec<Frame>>;

#[cfg(feature = "measure")]
pub fn frames_of(window: WindowId, cx: &App) -> Option<ReadFrames> {
    use gpui::profiler::journal::{ForegroundJournalEntry, IntervalBoundary};

    let mut journal = cx.foreground_journal().collector();
    Some(Box::new(move || {
        let entries = journal.collect_unseen().entries.into_iter();
        entries
            .filter_map(|entry| match entry {
                ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(presented)) => {
                    Some(presented)
                }
                _ => None,
            })
            .filter(|presented| presented.frame.window_id == window)
            .map(|presented| Frame {
                draw_start: presented.frame.draw_start,
                shown: presented.presentation.present_end,
            })
            .collect()
    }))
}

#[cfg(not(feature = "measure"))]
pub fn frames_of(_: WindowId, _: &App) -> Option<ReadFrames> {
    None
}
