//! What is carried, and in what.

use serde::{Deserialize, Serialize};

use crate::survey::{Money, POUND};

/// A kind of cargo. Another chain is another entry here and in [`crate::places::SiteKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cargo {
    Passengers,
    Logs,
    Lumber,
    Ore,
    Iron,
}

/// An amount for every kind of cargo.
pub type PerCargo = [f64; Cargo::ALL.len()];

/// Speed of a journey that is paid in full, in metres a second.
const FAIR_SPEED: f64 = 9.0;

impl Cargo {
    pub const ALL: [Self; 5] = [
        Self::Passengers,
        Self::Logs,
        Self::Lumber,
        Self::Ore,
        Self::Iron,
    ];

    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Passengers => "Passengers",
            Self::Logs => "Logs",
            Self::Lumber => "Lumber",
            Self::Ore => "Iron ore",
            Self::Iron => "Ironware",
        }
    }

    /// Tonnes to a unit.
    #[must_use]
    pub fn mass(self) -> f64 {
        match self {
            Self::Passengers => 0.1,
            Self::Logs | Self::Lumber => 0.6,
            Self::Ore => 0.9,
            Self::Iron => 0.7,
        }
    }

    /// Pounds for a unit carried a kilometre in fair time.
    fn rate(self) -> f64 {
        match self {
            Self::Passengers => 130.0,
            Self::Logs => 118.0,
            Self::Ore => 112.0,
            Self::Lumber => 165.0,
            Self::Iron => 190.0,
        }
    }

    /// The share of the pay lost for every fair journey time it is late.
    fn impatience(self) -> f64 {
        match self {
            Self::Passengers => 0.5,
            Self::Iron | Self::Lumber => 0.25,
            Self::Logs | Self::Ore => 0.15,
        }
    }

    /// What `units` earn over `distance` metres as the crow flies after `seconds` on the way.
    /// The distance is between the stations, not along the track, so a detour is not paid.
    #[must_use]
    pub fn payment(self, units: u32, distance: f64, seconds: f64) -> Money {
        let fair = distance / FAIR_SPEED + 10.0;
        let late = (seconds / fair - 1.0).max(0.0);
        let share = (1.0 - self.impatience() * late).max(0.2);
        (self.rate() * f64::from(units) * distance / 1000.0 * share * POUND as f64) as Money
    }
}

/// A kind of wagon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Wagon {
    Coach,
    Flat,
    Hopper,
    Van,
}

impl Wagon {
    pub const ALL: [Self; 4] = [Self::Coach, Self::Flat, Self::Hopper, Self::Van];
    /// Units a wagon holds.
    pub const CAPACITY: u32 = 20;

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Coach => "Coach",
            Self::Flat => "Timber flat",
            Self::Hopper => "Ore hopper",
            Self::Van => "Goods van",
        }
    }

    #[must_use]
    pub fn carries(self, cargo: Cargo) -> bool {
        matches!(
            (self, cargo),
            (Self::Coach, Cargo::Passengers)
                | (Self::Flat, Cargo::Logs)
                | (Self::Hopper, Cargo::Ore)
                | (Self::Van, Cargo::Lumber | Cargo::Iron)
        )
    }

    #[must_use]
    pub fn price(self) -> Money {
        match self {
            Self::Coach => 1_600 * POUND,
            Self::Flat | Self::Hopper => 1_000 * POUND,
            Self::Van => 1_300 * POUND,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_cargo_earns_less_but_never_nothing() {
        let prompt = Cargo::Passengers.payment(40, 2000.0, 150.0);
        let late = Cargo::Passengers.payment(40, 2000.0, 400.0);
        assert!(prompt > late && late > 0);
        assert_eq!(prompt, 40 * 2 * 130 * POUND);
        assert!(Cargo::Passengers.payment(40, 2000.0, 1e6) > 0);
    }

    #[test]
    fn every_cargo_has_a_wagon() {
        for cargo in Cargo::ALL {
            assert_eq!(
                Wagon::ALL
                    .iter()
                    .filter(|wagon| wagon.carries(cargo))
                    .count(),
                1
            );
        }
    }
}
