mod asked;
mod at_the_line;
pub mod calls;
pub mod card;
mod change;
pub mod choice;
pub mod choice_card;
pub mod completion;
pub mod edits;
mod failed_save;
pub mod form;
pub mod go_to;
mod hover;
mod kept_answers;
pub mod labels;
pub mod line_details;
mod link;
mod lookup;
mod place_list;
mod place_list_view;
mod place_rows;
pub(super) mod places;
pub(super) mod problems;
mod reason;
mod review_card;
pub(super) mod same_symbol;
mod scratch_card;
mod signature;
mod status;
mod sync;

use gpui::EntityId;
use std::collections::BTreeMap;
use std::path::PathBuf;

use futures::channel::oneshot;
use tako_protocol::language_server::LanguageServer;

use self::calls::Calls;
use self::card::Card;
use self::completion::Completion;
use self::edits::Edits;
use self::go_to::{Asking, FoundNone};
use self::hover::HoverCard;
use self::kept_answers::KeptAnswers;
use self::line_details::ShownDetails;
use self::link::Link;
use self::place_list::{LitName, PlaceList};
use self::problems::Problems;
use self::reason::ShownReason;
use self::signature::OpenSignature;

pub use self::labels::{looking_for, name as program_name};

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
    calls: Calls,
    lit_name: Option<LitName>,
    problems: Problems,
    details_show_in: Option<EntityId>,
    completion: Completion,
    signature: Option<OpenSignature>,
    reason: Option<ShownReason>,
    edits: Edits,
    wait_for_takod: Vec<oneshot::Sender<()>>,
}

#[derive(Default, PartialEq)]
struct Shown {
    is_connected: bool,
    server: Option<LanguageServer>,
    details: ShownDetails,
}
