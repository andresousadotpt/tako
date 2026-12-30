use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
use gpui_kit_assets::{Assets as ComponentIcons, icon_assets};

icon_assets!(
    TakoIcons,
    [
        Braces,
        Circle,
        Contrast,
        FoldVertical,
        GitBranch,
        ListTree,
        LogOut,
        Maximize2,
        Minimize2,
        Parentheses,
        Pin,
        TextCursorInput,
        Trash,
        TriangleAlert,
        UnfoldVertical,
        X,
        Zap
    ]
);

struct AppIcons;

impl AssetSource for AppIcons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match TakoIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => ComponentIcons.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut icons = ComponentIcons.list(path)?;
        icons.extend(TakoIcons.list(path)?);
        Ok(icons)
    }
}

pub fn source() -> impl AssetSource {
    AppIcons
}

#[cfg(test)]
mod tests {
    use gpui_component::{IconName, IconNamed};

    use super::*;
    use crate::palette::registry;

    fn icons_drawn_by_components() -> Vec<IconName> {
        vec![
            IconName::ArrowDown,
            IconName::CaseSensitive,
            IconName::Check,
            IconName::ChevronDown,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::Close,
            IconName::Eye,
            IconName::EyeOff,
            IconName::Inbox,
            IconName::Loader,
            IconName::Plus,
            IconName::Replace,
            IconName::Search,
            IconName::WholeWord,
        ]
    }

    #[test]
    fn loads_the_select_chevron() {
        let svg = source().load("icons/chevron-down.svg").unwrap();
        assert!(svg.is_some_and(|bytes| bytes.starts_with(b"<svg")));
    }

    #[test]
    fn loads_every_icon_a_palette_action_draws() {
        let missing: Vec<_> = registry::actions()
            .filter(|action| {
                let path = gpui_kit_assets::IconNamed::path(action.icon);
                !matches!(source().load(&path), Ok(Some(_)))
            })
            .map(|action| action.name)
            .collect();
        assert!(missing.is_empty(), "icons not loaded for: {missing:?}");
    }

    #[test]
    fn loads_every_icon_the_components_draw() {
        let missing: Vec<_> = icons_drawn_by_components()
            .into_iter()
            .map(IconNamed::path)
            .filter(|path| !matches!(source().load(path), Ok(Some(_))))
            .collect();
        assert!(missing.is_empty(), "icons not loaded: {missing:?}");
    }
}
