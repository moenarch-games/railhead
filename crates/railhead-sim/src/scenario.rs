//! What the player has to achieve, and when the company is lost.

use serde::{Deserialize, Serialize};

use crate::charter::{Charter, DIVIDEND};
use crate::survey::{Money, POUND};

/// The task of a map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct Scenario {
    pub cash: Money,
    /// What the company has to do, and the years there are for it.
    pub charter: Charter,
    pub years: u32,
}

/// A scenario as saves have it. Before there were charters every company had a profit to make, its
/// target.
#[derive(Deserialize)]
struct Written {
    cash: Money,
    #[serde(default)]
    target: Money,
    charter: Option<Charter>,
    years: u32,
}

impl From<Written> for Scenario {
    fn from(written: Written) -> Self {
        let profit = written.target;
        Self {
            cash: written.cash,
            charter: written.charter.unwrap_or(Charter::Dividend { profit }),
            years: written.years,
        }
    }
}

/// The first year on the calendar.
pub const FIRST_YEAR: u32 = 1838;
/// Months in a row the company may be in debt before it is wound up.
pub const PATIENCE: u32 = 3;

impl Scenario {
    pub const FIRST_PAYING_LINE: Self = Self {
        cash: 250_000 * POUND,
        charter: Charter::Dividend { profit: DIVIDEND },
        years: 5,
    };

    /// The same task under another charter.
    #[must_use]
    pub fn with(self, charter: Charter) -> Self {
        Self { charter, ..self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Open,
    /// The charter was met; play goes on.
    Won,
    Bankrupt,
    /// The years ran out.
    TooLate,
}

impl Outcome {
    /// Whether the company still operates.
    #[must_use]
    pub fn is_playing(self) -> bool {
        matches!(self, Self::Open | Self::Won)
    }
}
