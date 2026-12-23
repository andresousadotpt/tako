use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use gpui::HighlightStyle;
use gpui_component::Rope;
use gpui_component::highlighter::{HighlightTheme, SyntaxHighlighter};

use crate::editor::languages::language_of;

pub type Styles = Vec<(Range<usize>, HighlightStyle)>;

#[derive(Default)]
pub struct LineColors {
    theme: Option<Arc<HighlightTheme>>,
    of_lines: HashMap<usize, Styles>,
    asked_for: HashSet<&'static str>,
    highlighters: Highlighters,
}

pub type Highlighters = HashMap<&'static str, SyntaxHighlighter>;

pub fn highlighters(grammars: Vec<&'static str>) -> Highlighters {
    grammars
        .into_iter()
        .map(|grammar| (grammar, SyntaxHighlighter::new(grammar)))
        .collect()
}

impl LineColors {
    pub fn new_grammars<'a>(&mut self, paths: impl Iterator<Item = &'a Path>) -> Vec<&'static str> {
        paths
            .map(|path| language_of(path).grammar)
            .filter(|grammar| self.asked_for.insert(grammar))
            .collect()
    }

    pub fn use_highlighters(&mut self, made: Highlighters) {
        self.highlighters.extend(made);
    }

    pub fn forget_the_lines(&mut self) {
        self.of_lines.clear();
    }

    pub fn if_ready(
        &mut self,
        index: usize,
        path: &Path,
        text: &str,
        theme: &Arc<HighlightTheme>,
    ) -> Styles {
        if self.highlighters.contains_key(language_of(path).grammar) {
            self.of(index, path, text, theme)
        } else {
            Styles::new()
        }
    }

    pub fn of(
        &mut self,
        index: usize,
        path: &Path,
        text: &str,
        theme: &Arc<HighlightTheme>,
    ) -> Styles {
        let is_same_theme = self
            .theme
            .as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, theme));
        if !is_same_theme {
            self.of_lines.clear();
            self.theme = Some(Arc::clone(theme));
        }
        let highlighters = &mut self.highlighters;
        self.of_lines
            .entry(index)
            .or_insert_with(|| {
                let grammar = language_of(path).grammar;
                let highlighter = highlighters
                    .entry(grammar)
                    .or_insert_with(|| SyntaxHighlighter::new(grammar));
                highlighter.update(None, &Rope::from(text), None);
                highlighter.styles(&(0..text.len()), &**theme)
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_no_colors_until_its_highlighter_is_made() {
        let theme = HighlightTheme::default_light();
        let path = Path::new("net.ts");
        let mut colors = LineColors::default();
        let color = |colors: &mut LineColors| colors.if_ready(0, path, "const a = 'b'", &theme);
        let grammars = colors.new_grammars([path, Path::new("queue.ts")].into_iter());
        assert_eq!(grammars, ["typescript"]);
        assert!(colors.new_grammars([path].into_iter()).is_empty());
        assert!(color(&mut colors).is_empty());
        colors.use_highlighters(highlighters(grammars));
        assert!(!color(&mut colors).is_empty());
    }
}
