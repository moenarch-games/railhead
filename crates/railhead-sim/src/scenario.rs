//! What the player has to achieve, and when the company is lost.

use serde::{Deserialize, Serialize};

use crate::survey::{Money, POUND};

/// The task of a map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub cash: Money,
    /// The operating profit to reach in all: what trains earn, less what running them and
    /// keeping the line costs. Building does not count against it.
    pub target: Money,
    /// The years there are for it.
    pub years: u32,
}

/// The first year on the calendar.
pub const FIRST_YEAR: u32 = 1838;
/// Months in a row the company may be in debt before it is wound up.
pub const PATIENCE: u32 = 3;

impl Scenario {
    pub const FIRST_PAYING_LINE: Self = Self {
        cash: 250_000 * POUND,
        target: 150_000 * POUND,
        years: 5,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Open,
    /// The target was reached; play goes on.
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
