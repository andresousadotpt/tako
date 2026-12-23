mod card;
mod known;
mod labels;
mod list;
mod list_view;
mod rows;
mod step;

use self::known::{Known, RowsFor};
use self::list::ProblemList;
use self::rows::ProblemRows;
use self::step::AtProblem;

pub use self::rows::ProblemCount;
pub use self::step::{Neighbor, ProblemTarget};

#[derive(Default)]
pub struct Problems {
    known: Known,
    rows: ProblemRows,
    rows_for: RowsFor,
    list: Option<ProblemList>,
    at: Option<AtProblem>,
}
