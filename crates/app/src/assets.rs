use gpui::AssetSource;
use gpui_kit_assets::Assets as ComponentIcons;

pub fn source() -> impl AssetSource {
    ComponentIcons
}

#[cfg(test)]
mod tests {
    use gpui_component::{IconName, IconNamed};

    use super::*;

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
    fn loads_every_icon_the_components_draw() {
        let missing: Vec<_> = icons_drawn_by_components()
            .into_iter()
            .map(IconNamed::path)
            .filter(|path| !matches!(source().load(path), Ok(Some(_))))
            .collect();
        assert!(missing.is_empty(), "icons not loaded: {missing:?}");
    }
}
