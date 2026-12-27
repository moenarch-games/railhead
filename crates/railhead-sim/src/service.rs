//! How a place answers to its railway. What it sends grows while trains fetch most of it and
//! shrinks while they leave it waiting; a town also grows with the goods it gets. A place no
//! train has called at stays as it is.

use crate::cargo::{Cargo, PerCargo};
use crate::hash::Hasher;

/// The share of what a place sends that has to be fetched for it to send more.
pub const ENOUGH: f64 = 0.4;
/// How much more a place sends each month if all is fetched, and how much less if nothing is.
const GROWS: f64 = 0.06;
const SHRINKS: f64 = 0.025;
/// How much a town grows each month with each kind of goods it gets enough of, and how many of its
/// people one unit a month is enough for.
const THRIVES: f64 = 0.015;
const PEOPLE_PER_UNIT: f64 = 60.0;
/// The least and the most a place sends, against what it does untouched.
pub const LEAST: f64 = 0.5;
pub const MOST: f64 = 3.0;
/// How many months count: a train that calls every few months does not make a place waver.
const COUNTED: usize = 6;

/// What trains took from a place and brought there in a month.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Flow {
    fetched: f64,
    brought: PerCargo,
}

/// How well a place is served, and what it made of that.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    /// What it sends against what it did before the railway came.
    pub custom: f64,
    month: Flow,
    /// The months since trains began to call, the last one first.
    months: Vec<Flow>,
}

impl Default for Service {
    fn default() -> Self {
        Self {
            custom: 1.0,
            month: Flow::default(),
            months: Vec::new(),
        }
    }
}

/// Why a place grows or shrinks: by what share a month, for each reason.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Growth {
    /// For what it sends being fetched, or left.
    pub fetched: f64,
    /// For the goods that come.
    pub goods: PerCargo,
}

impl Growth {
    #[must_use]
    pub fn sum(&self) -> f64 {
        self.fetched + self.goods.iter().sum::<f64>()
    }
}

impl Service {
    pub(crate) fn fetch(&mut self, units: f64) {
        self.month.fetched += units;
    }

    pub(crate) fn bring(&mut self, cargo: Cargo, units: f64) {
        self.month.brought[cargo.index()] += units;
    }

    /// Whether trains call here.
    #[must_use]
    pub fn is_served(&self) -> bool {
        !self.months.is_empty()
    }

    fn mean(&self, of: impl Fn(&Flow) -> f64) -> f64 {
        self.months.iter().map(of).sum::<f64>() / self.months.len().max(1) as f64
    }

    /// The units fetched in a month of late.
    #[must_use]
    pub fn fetched(&self) -> f64 {
        self.mean(|month| month.fetched)
    }

    /// The units of `cargo` brought in a month of late.
    #[must_use]
    pub fn brought(&self, cargo: Cargo) -> f64 {
        self.mean(|month| month.brought[cargo.index()])
    }

    /// How a place that sends `makes` units a month and has `people` who want `goods` changes.
    #[must_use]
    pub fn growth(&self, makes: f64, people: f64, goods: &[Cargo]) -> Growth {
        let mut growth = Growth::default();
        let fetched = self.fetched();
        if fetched > 0.0 {
            growth.fetched = answer(fetched / makes.max(1.0));
        }
        for cargo in goods {
            let enough = need(people);
            let share = (self.brought(*cargo) / enough).min(1.0);
            growth.goods[cargo.index()] = share * THRIVES;
        }
        growth
    }

    /// Ends the month; the next one begins with nothing fetched and nothing brought.
    pub(crate) fn close_month(&mut self) {
        let month = std::mem::take(&mut self.month);
        if month != Flow::default() || self.is_served() {
            self.months.insert(0, month);
            self.months.truncate(COUNTED);
        }
    }

    pub(crate) fn change(&mut self, by: f64) {
        self.custom = (self.custom * (1.0 + by)).clamp(LEAST, MOST);
    }

    pub(crate) fn digest(&self, hasher: &mut Hasher) {
        hasher.real(self.custom);
        for flow in self.months.iter().chain([&self.month]) {
            hasher.real(flow.fetched);
            flow.brought.iter().for_each(|units| hasher.real(*units));
        }
    }
}

/// How a place changes in a month if this share of what it sends is fetched.
#[must_use]
pub fn answer(share: f64) -> f64 {
    let over = share.min(1.0) - ENOUGH;
    if over > 0.0 {
        over / (1.0 - ENOUGH) * GROWS
    } else {
        over / ENOUGH * SHRINKS
    }
}

/// The units a month of one kind of goods that let a town of `people` grow as fast as it can.
#[must_use]
pub fn need(people: f64) -> f64 {
    (people / PEOPLE_PER_UNIT).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(months: usize, fetched: f64, iron: f64) -> Service {
        let mut service = Service::default();
        for _ in 0..months {
            service.fetch(fetched);
            service.bring(Cargo::Iron, iron);
            service.close_month();
            let growth = service.growth(100.0 * service.custom, 1200.0, &[Cargo::Iron]);
            service.change(growth.sum());
        }
        service
    }

    #[test]
    fn a_place_grows_until_just_enough_of_it_is_fetched_and_shrinks_below() {
        let well = after(120, 80.0, 0.0).custom;
        let level = 0.8 / ENOUGH;
        assert!((0.85 * level..1.02 * level).contains(&well), "{well}");
        let badly = after(120, 60.0 * ENOUGH, 0.0).custom;
        assert!((0.58..0.8).contains(&badly), "{badly}");
        assert!((after(120, 0.0, 0.0).custom - 1.0).abs() < 1e-9);
        assert!((after(400, 1000.0, 0.0).custom - MOST).abs() < 1e-9);
    }

    #[test]
    fn a_town_grows_with_its_goods_up_to_what_it_wants() {
        let growth = |iron| {
            let service = after(1, 0.0, iron);
            service.growth(100.0, 1200.0, &[Cargo::Iron]).sum()
        };
        assert!((growth(10.0) - THRIVES / 2.0).abs() < 1e-9);
        assert!((growth(20.0) - THRIVES).abs() < 1e-9);
        assert!((growth(200.0) - THRIVES).abs() < 1e-9);
    }

    #[test]
    fn a_train_every_third_month_serves_a_place_steadily() {
        let mut service = Service::default();
        let mut least = f64::MAX;
        for month in 0..30 {
            service.fetch(if month % 3 == 0 { 240.0 } else { 0.0 });
            service.close_month();
            let growth = service.growth(100.0, 0.0, &[]).sum();
            least = least.min(growth);
        }
        assert!(least > 0.0, "{least}");
    }
}
