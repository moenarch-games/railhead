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

/// What there is to know about a kind of cargo.
struct Goods {
    name: &'static str,
    /// Tonnes to a unit.
    mass: f64,
    /// Pounds for a unit carried a kilometre in fair time.
    rate: f64,
    /// The speed of a journey that is paid in full, in metres a second as the crow flies.
    fair_speed: f64,
    /// The share of the pay lost for every fair journey time it is late, and the share gained at
    /// twice the fair speed.
    impatience: f64,
    haste: f64,
    /// The share of what waits at a station that is lost every month.
    spoils: f64,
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
        let goods = |name, mass, rate, [fair_speed, impatience, haste, spoils]: [f64; 4]| Goods {
            name,
            mass,
            rate,
            fair_speed,
            impatience,
            haste,
            spoils,
        };
        match self {
            Self::Passengers => goods("Passengers", 0.1, 110.0, [13.0, 0.5, 0.8, 0.35]),
            Self::Logs => goods("Logs", 0.6, 118.0, [9.0, 0.05, 0.0, 0.04]),
            Self::Lumber => goods("Lumber", 0.6, 175.0, [9.0, 0.2, 0.0, 0.08]),
            Self::Ore => goods("Iron ore", 0.9, 112.0, [9.0, 0.05, 0.0, 0.04]),
            Self::Iron => goods("Ironware", 0.7, 230.0, [9.0, 0.2, 0.0, 0.08]),
            Self::Coal => goods("Coal", 0.8, 104.0, [9.0, 0.05, 0.0, 0.04]),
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

    /// The share of what waits at a station that is lost every month.
    #[must_use]
    pub fn spoils(self) -> f64 {
        self.goods().spoils
    }

    /// Whether it pays more the faster it comes.
    #[must_use]
    pub fn is_hasty(self) -> bool {
        self.goods().haste > 0.0
    }

    /// The share of its full pay that cargo earns over `distance` metres after `seconds`.
    #[must_use]
    pub fn promptness(self, distance: f64, seconds: f64) -> f64 {
        let Goods {
            fair_speed,
            impatience,
            haste,
            ..
        } = self.goods();
        let fair = distance / fair_speed + 10.0;
        if seconds > fair {
            (1.0 - impatience * (seconds / fair - 1.0)).max(0.2)
        } else {
            1.0 + haste * (fair / seconds.max(1.0) - 1.0).min(1.0)
        }
    }

    /// What `units` earn over `distance` metres as the crow flies after `seconds` on the way.
    /// The distance is between the stations, not along the track, so a detour is not paid.
    #[must_use]
    pub fn payment(self, units: u32, distance: f64, seconds: f64) -> Money {
        let full = self.goods().rate * f64::from(units) * distance / 1000.0;
        (full * self.promptness(distance, seconds) * POUND as f64) as Money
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
    /// Kilogrammes, empty.
    mass: f64,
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
            mass: 7_000.0,
        };
        match self {
            Self::Coach => Make {
                mass: 13_000.0,
                ..make("Coach", "coaches", "People", &[Cargo::Passengers], 1_600)
            },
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

    /// Its mass in kilogrammes while it is empty.
    #[must_use]
    pub fn mass(self) -> f64 {
        self.make().mass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_pay_for_speed_and_ore_for_tonnage() {
        let paid = |cargo: Cargo, seconds| cargo.payment(40, 1800.0, seconds);
        let (fast, fair, late) = (90.0, 148.0, 296.0);
        assert_eq!(paid(Cargo::Ore, fair), paid(Cargo::Ore, fast));
        assert!(paid(Cargo::Ore, late) > paid(Cargo::Ore, fair) * 9 / 10);
        let people = [fast, fair, late].map(|seconds| paid(Cargo::Passengers, seconds));
        assert!(people[0] > people[1] * 4 / 3 && people[1] > people[2] * 3 / 2);
        assert!(paid(Cargo::Passengers, 1e6) > 0);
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
