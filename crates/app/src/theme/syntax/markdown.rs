use std::sync::Once;

use gpui_component::highlighter::LanguageRegistry;

const BLOCKS: &str = "markdown";
const WORDS: &str = "markdown_inline";

static REGISTERED: Once = Once::new();

pub fn register() {
    REGISTERED.call_once(|| {
        let languages = LanguageRegistry::singleton();
        if let Some(mut blocks) = languages.language(BLOCKS) {
            blocks.highlights = include_str!("markdown.scm").into();
            blocks.injections = include_str!("markdown-injections.scm").into();
            languages.register(BLOCKS, &blocks);
        }
        if let Some(mut words) = languages.language(WORDS) {
            words.highlights = include_str!("markdown-inline.scm").into();
            languages.register(WORDS, &words);
        }
    });
}
