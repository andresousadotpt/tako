pub mod card;
mod choice;
mod choice_card;
mod failed_save;
pub mod go_to;
mod hover;
mod kept_answers;
mod labels;
mod link;
mod lookup;
mod place_list;
mod place_list_view;
mod place_rows;
pub(super) mod places;
pub(super) mod problems;
mod review_card;
pub(super) mod same_symbol;
mod status;
mod sync;

use std::collections::BTreeMap;
use std::path::PathBuf;

use futures::channel::oneshot;
use tako_protocol::language_server::LanguageServer;

use self::card::Card;
use self::go_to::{Asking, FoundNone};
use self::hover::HoverCard;
use self::kept_answers::KeptAnswers;
use self::link::Link;
use self::place_list::{LitName, PlaceList};
use self::problems::Problems;

pub use self::labels::name as program_name;

#[derive(Default)]
pub struct LanguageTools {
    links: BTreeMap<PathBuf, Link>,
    linked_at: Option<u64>,
    shown: Shown,
    hover: Option<HoverCard>,
    card: Option<Card>,
    kept_answers: KeptAnswers,
    found_none: Option<FoundNone>,
    asking: Option<Asking>,
    list: Option<PlaceList>,
    lit_name: Option<LitName>,
    problems: Problems,
    wait_for_takod: Vec<oneshot::Sender<()>>,
}

#[derive(Default, PartialEq)]
struct Shown {
    is_connected: bool,
    server: Option<LanguageServer>,
}
