use std::sync::Once;

use gpui_component::highlighter::LanguageRegistry;

const QUERIES: [(&str, &str); 3] = [
    ("rust", include_str!("rust.scm")),
    ("typescript", include_str!("typescript.scm")),
    ("tsx", include_str!("typescript.scm")),
];

static REGISTERED: Once = Once::new();

pub fn register() {
    REGISTERED.call_once(|| {
        let languages = LanguageRegistry::singleton();
        for (name, query) in QUERIES {
            if let Some(mut language) = languages.language(name) {
                language.highlights = format!("{query}\n{}", language.highlights).into();
                languages.register(name, &language);
            }
        }
    });
}
