//! What new track saves the trains that run already: a tunnel bored under a climb they make every
//! day, a bridge that cuts a corner. They take the better way by themselves once it is there, so
//! this is what bettering a line is worth.

use crate::cargo::{Cargo, Wagon};
use crate::command::Plan;
use crate::forecast::Run;
use crate::places::Site;
use crate::survey::Money;
use crate::track::{Network, StationId};
use crate::train::{Train, length_of, mass_of};
use crate::world::World;

/// How many months back a train's journeys are counted.
const LATELY: usize = 6;

/// The seconds a train stands at stations on a round.
const STANDING: f64 = 90.0;

/// What a piece of track would save.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Savings {
    /// The trains that would take it.
    pub trains: usize,
    /// How much less one of them climbs on its whole round, in metres, how much shorter that is, and
    /// how many seconds less it takes; the mean of them.
    pub climb: f64,
    pub length: f64,
    pub seconds: f64,
    /// Less steam and better pay in a month, with the journeys they made of late, and more journeys
    /// where another trainload waits.
    pub monthly: Money,
}

impl Savings {
    /// The months in which it saves `price`, if it ever does.
    #[must_use]
    pub fn months(&self, price: Money) -> Option<f64> {
        (self.monthly > 0).then_some(price as f64 / self.monthly as f64)
    }
}

/// A round of a train.
#[derive(Clone, Copy, Default)]
struct Round {
    climb: f64,
    length: f64,
    seconds: f64,
    /// What it is paid for full loads, less the steam.
    brings: f64,
}

impl World {
    /// What the track `plan` lays would save the trains there are. `None` if none would take it.
    #[must_use]
    pub fn savings(&self, plan: &Plan) -> Option<Savings> {
        let works = plan.works.as_ref()?;
        let mut sum = Savings::default();
        for train in self.trains.values().filter(|train| train.running) {
            let Some(before) = self.round(&self.network, train) else {
                continue;
            };
            let Some(after) = self.round(&works.network, train) else {
                continue;
            };
            if (before.length - after.length).abs() < 1.0 && (before.climb - after.climb) < 0.5 {
                continue;
            }
            sum.trains += 1;
            sum.climb += before.climb - after.climb;
            sum.length += before.length - after.length;
            sum.seconds += before.seconds - after.seconds;
            let faster = before.seconds - after.seconds;
            // Who is back sooner carries more, if there is more to carry.
            let more = if self.has_more_for(train) {
                after.brings * faster / (before.seconds + STANDING)
            } else {
                0.0
            };
            sum.monthly += ((after.brings - before.brings + more) * rounds(train)) as Money;
        }
        if sum.trains == 0 {
            return None;
        }
        let count = sum.trains as f64;
        sum.climb /= count;
        sum.length /= count;
        sum.seconds /= count;
        Some(sum)
    }

    /// Once round the stops of `train` on `network`, full wherever there is something for it.
    fn round(&self, network: &Network, train: &Train) -> Option<Round> {
        let (engine, wagons) = train.make();
        let stops = &train.route;
        if stops.len() < 2 {
            return None;
        }
        let mut round = Round::default();
        for (index, stop) in stops.iter().enumerate() {
            let next = stops[(index + 1) % stops.len()].station;
            if next == stop.station {
                continue;
            }
            let course = self.course_on(network, stop.station, next)?;
            let cargo = train
                .trip
                .map(|trip| trip.cargo)
                .filter(|cargo| self.serves(stop.station, |site| site.offers(*cargo)))
                .filter(|cargo| self.serves(next, |site| site.accepts(*cargo)));
            let mass = mass_of(engine, wagons, cargo);
            let Run { seconds, steam, .. } = course.run(engine, mass, length_of(wagons.len()));
            let apart = self.stations[&stop.station]
                .at
                .distance(self.stations[&next].at);
            let units = Wagon::CAPACITY * wagons.len() as u32;
            let paid = cargo.map_or(0, |cargo| cargo.payment(units, apart, seconds));
            round.climb += course.climb();
            round.length += course.length();
            round.seconds += seconds;
            round.brings += (paid - steam) as f64;
        }
        Some(round)
    }

    /// Whether another full load waits for `train`.
    fn has_more_for(&self, train: &Train) -> bool {
        let Some(trip) = train.trip else {
            return false;
        };
        let load = f64::from(train.fill().1);
        let mut stops = train.route.iter();
        stops.any(|stop| self.stations[&stop.station].waiting[trip.cargo.index()] >= load)
    }

    fn serves(&self, station: StationId, test: impl Fn(&Site) -> bool) -> bool {
        let serves = &self.stations[&station].serves;
        serves.iter().any(|(site, _)| test(&self.sites[*site]))
    }
}

/// How often a month a train went round of late, by what it carried.
fn rounds(train: &Train) -> f64 {
    let months = &train.months[..train.months.len().min(LATELY)];
    let units: f64 = months.iter().map(|month| f64::from(month.carried)).sum();
    let loads = train.route.len().max(1) as f64;
    let is_both = train
        .trip
        .is_some_and(|trip| trip.cargo == Cargo::Passengers);
    let room = f64::from(train.fill().1).max(1.0) * if is_both { loads } else { 1.0 };
    units / room / months.len().max(1) as f64
}
