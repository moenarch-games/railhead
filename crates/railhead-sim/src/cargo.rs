//! What is carried, and in what.

use serde::{Deserialize, Serialize};

use crate::survey::{Money, POUND};

/// A kind of cargo. Another chain is another entry in each of the tables here and in
/// [`crate::places::SiteKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cargo {
    Passengers,
    Logs,
    Lumber,
    Ore,
    Iron,
    Coal,
}

/// An amount for every kind of cargo.
pub type PerCargo = [f64; Cargo::ALL.len()];

/// Speed of a journey that is paid in full, in metres a second.
const FAIR_SPEED: f64 = 9.0;

/// What there is to know about a kind of cargo.
struct Goods {
    name: &'static str,
    /// Tonnes to a unit.
    mass: f64,
    /// Pounds for a unit carried a kilometre in fair time.
    rate: f64,
    /// The share of the pay lost for every fair journey time it is late.
    impatience: f64,
}

impl Cargo {
    pub const ALL: [Self; 6] = [
        Self::Passengers,
        Self::Logs,
        Self::Lumber,
        Self::Ore,
        Self::Iron,
        Self::Coal,
    ];

    fn goods(self) -> Goods {
        let goods = |name, mass, rate, impatience| Goods {
            name,
            mass,
            rate,
            impatience,
        };
        match self {
            Self::Passengers => goods("Passengers", 0.1, 115.0, 0.5),
            Self::Logs => goods("Logs", 0.6, 118.0, 0.15),
            Self::Lumber => goods("Lumber", 0.6, 165.0, 0.25),
            Self::Ore => goods("Iron ore", 0.9, 112.0, 0.15),
            Self::Iron => goods("Ironware", 0.7, 190.0, 0.25),
            Self::Coal => goods("Coal", 0.8, 104.0, 0.1),
        }
    }

    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.goods().name
    }

    /// Tonnes to a unit.
    #[must_use]
    pub fn mass(self) -> f64 {
        self.goods().mass
    }

    /// The wagon that carries it.
    #[must_use]
    pub fn wagon(self) -> Wagon {
        Wagon::ALL
            .into_iter()
            .find(|wagon| wagon.carries(self))
            .expect("every cargo has a wagon")
    }

    /// What `units` earn over `distance` metres as the crow flies after `seconds` on the way.
    /// The distance is between the stations, not along the track, so a detour is not paid.
    #[must_use]
    pub fn payment(self, units: u32, distance: f64, seconds: f64) -> Money {
        let fair = distance / FAIR_SPEED + 10.0;
        let late = (seconds / fair - 1.0).max(0.0);
        let Goods {
            rate, impatience, ..
        } = self.goods();
        let share = (1.0 - impatience * late).max(0.2);
        (rate * f64::from(units) * distance / 1000.0 * share * POUND as f64) as Money
    }
}

/// A kind of wagon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Wagon {
    Coach,
    Flat,
    Hopper,
    Van,
    Tub,
}

/// What there is to know about a kind of wagon.
struct Make {
    name: &'static str,
    plural: &'static str,
    /// What it is for, in a word.
    holds: &'static str,
    carries: &'static [Cargo],
    pounds: Money,
}

impl Wagon {
    pub const ALL: [Self; 5] = [Self::Coach, Self::Flat, Self::Hopper, Self::Tub, Self::Van];
    /// Units a wagon holds.
    pub const CAPACITY: u32 = 20;

    fn make(self) -> Make {
        let make = |name, plural, holds, carries, pounds| Make {
            name,
            plural,
            holds,
            carries,
            pounds,
        };
        match self {
            Self::Coach => make("Coach", "coaches", "People", &[Cargo::Passengers], 1_600),
            Self::Flat => make("Timber flat", "timber flats", "Logs", &[Cargo::Logs], 1_000),
            Self::Hopper => make("Ore hopper", "ore hoppers", "Ore", &[Cargo::Ore], 1_000),
            Self::Tub => make("Coal wagon", "coal wagons", "Coal", &[Cargo::Coal], 1_000),
            Self::Van => {
                let goods = &[Cargo::Lumber, Cargo::Iron];
                make("Goods van", "goods vans", "Goods", goods, 1_300)
            }
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.make().name
    }

    #[must_use]
    pub fn plural(self) -> &'static str {
        self.make().plural
    }

    /// What it is for, in a word.
    #[must_use]
    pub fn holds(self) -> &'static str {
        self.make().holds
    }

    #[must_use]
    pub fn carries(self, cargo: Cargo) -> bool {
        self.make().carries.contains(&cargo)
    }

    #[must_use]
    pub fn price(self) -> Money {
        self.make().pounds * POUND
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
        assert_eq!(prompt, 40 * 2 * 115 * POUND);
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
