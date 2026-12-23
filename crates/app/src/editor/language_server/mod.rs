pub mod card;
mod choice;
mod choice_card;
mod definition;
mod hover;
mod labels;
mod link;
pub(super) mod places;
mod review_card;
mod status;
mod sync;

use std::collections::BTreeMap;
use std::path::PathBuf;

use tako_protocol::language_server::LanguageServer;

use self::card::Card;
use self::definition::NoDefinition;
use self::hover::HoverCard;
use self::link::Link;

#[derive(Default)]
pub struct LanguageTools {
    links: BTreeMap<PathBuf, Link>,
    linked_at: Option<u64>,
    shown: Shown,
    hover: Option<HoverCard>,
    card: Option<Card>,
    no_definition: Option<NoDefinition>,
}

#[derive(Default, PartialEq)]
struct Shown {
    is_connected: bool,
    server: Option<LanguageServer>,
}
