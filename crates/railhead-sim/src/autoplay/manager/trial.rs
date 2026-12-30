//! What comes of something done to a line, found out by doing it on paper: the company as it is runs
//! on for [`MONTHS`] with it and without it, and what it makes more is what the remedy is worth. The
//! reckoning by formula ([`super::reckon_running`]) only says which trains are worth a try.
//!
//! No two runs are quite alike, for a train that comes a minute later meets others elsewhere. So what
//! is told is the mean of a few that begin at different times, and how far they lie apart.

use super::Fleet;
use super::remedy::PLENTY;
use crate::command::Command;
use crate::errand::pause;
use crate::survey::{Money, POUND};
use crate::track::TrainId;
use crate::train::Stop;
use crate::world::{MONTH, World};

/// How many months the company runs on.
pub const MONTHS: usize = 30;
/// After how many ticks what is to be done is done, in one run each: at once, and up to two thirds of a
/// month later.
const LATER: [u64; 3] = [0, 370, 790];
/// How many of them pass until its trains are bought and have spread out.
const SETTLED: usize = 6;
/// How many ticks pass between two looks at the platforms, and between two pauses.
const LOOKS: u64 = 100;
/// A railway that runs on is never out of money or time.
const YEARS: u32 = 1_000;

/// How a company fared month by month.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    /// Its profit up to the end of each month.
    profit: Vec<Money>,
    /// What it did for its charter.
    done: f64,
}

/// What the company makes more with a remedy than without it.
#[derive(Clone, Debug, PartialEq)]
pub struct More {
    /// In each month, in the mean of the runs.
    pub months: Vec<Money>,
    /// The mean month of the run in which it was least and of the one in which it was most.
    pub least: Money,
    pub most: Money,
    /// What it does more for the charter, over all months.
    pub done: f64,
}

/// How far the runs agree, and so how near to the mean the game is likely to come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// They hardly differ.
    Close,
    /// The mean says how much, about.
    Rough,
    /// It hangs on which train meets which: it may well be worth half or twice as much, or nothing.
    Loose,
}

impl More {
    /// How sure the mean is.
    #[must_use]
    pub fn trust(&self) -> Trust {
        let apart = (self.most - self.least) as f64;
        let mean = self.monthly().abs() as f64;
        let within = |money: Money, share: f64| apart <= (money as f64).max(share * mean);
        if within(500 * POUND, 0.2) {
            Trust::Close
        } else if within(1_500 * POUND, 0.6) {
            Trust::Rough
        } else {
            Trust::Loose
        }
    }

    /// The mean month.
    #[must_use]
    pub fn monthly(&self) -> Money {
        self.months.iter().sum::<Money>() / self.months.len().max(1) as Money
    }

    /// What it is in a month once the trains are all there and spread out, which goes on.
    fn lasting(&self) -> Money {
        let later = &self.months[SETTLED.min(self.months.len())..];
        later.iter().sum::<Money>() / later.len().max(1) as Money
    }

    /// All of it over so many months.
    pub(crate) fn over(&self, months: f64) -> f64 {
        let whole = (months.max(0.0) as usize).min(self.months.len());
        let sum: Money = self.months[..whole].iter().sum();
        let beyond = (months - self.months.len() as f64).max(0.0);
        sum as f64 + beyond * self.lasting() as f64
    }

    /// After how many months it is `price` in all for good, if ever. A train that comes home pays for
    /// weeks at once, so the sum may have been there for a moment before.
    #[must_use]
    pub fn repays(&self, price: Money) -> Option<f64> {
        if price <= 0 {
            return Some(0.0);
        }
        let mut sum = 0;
        let mut since = None;
        for (month, more) in self.months.iter().enumerate() {
            sum += more;
            if sum < price {
                since = None;
            } else {
                since = since.or(Some(month as f64 + 1.0));
            }
        }
        let lasting = self.lasting();
        let after = (price - sum) as f64 / lasting as f64;
        since.or_else(|| (lasting > 0).then_some(self.months.len() as f64 + after))
    }
}

/// What is done to a line: the commands, its trains, and how many of which make it then is to have.
pub(super) struct Deed<'a> {
    pub commands: &'a [Command],
    pub trains: &'a [TrainId],
    pub fleet: Fleet,
    pub stops: &'a [Stop],
}

/// The company if it is left as it is.
pub(crate) async fn leave(world: &World) -> Ran {
    let ran = run_on(world, None, 0).await;
    ran.unwrap_or_default()
}

/// What comes of `deed` if it is done now. `None` if it cannot be.
pub(super) async fn once(world: &World, deed: &Deed<'_>, left: &Ran) -> Option<More> {
    let ran = run_on(world, Some(deed), LATER[0]).await?;
    Some(more(&[ran], left))
}

/// What comes of `deed` in a few runs.
pub(super) async fn often(world: &World, deed: &Deed<'_>, left: &Ran) -> Option<More> {
    let mut runs = Vec::new();
    for later in LATER {
        runs.extend(run_on(world, Some(deed), later).await);
    }
    (!runs.is_empty()).then(|| more(&runs, left))
}

fn more(runs: &[Ran], left: &Ran) -> More {
    let count = runs.len() as Money;
    let at = |ran: &Ran, month: usize| ran.profit[month] - left.profit[month];
    let sum = |month: usize| runs.iter().map(|ran| at(ran, month)).sum::<Money>() / count;
    let before = |month: usize| month.checked_sub(1).map_or(0, sum);
    let means = || runs.iter().map(|ran| at(ran, MONTHS - 1) / MONTHS as Money);
    More {
        months: (0..MONTHS)
            .map(|month| sum(month) - before(month))
            .collect(),
        least: means().min().unwrap_or(0),
        most: means().max().unwrap_or(0),
        done: runs.iter().map(|ran| ran.done - left.done).sum::<f64>() / count as f64,
    }
}

/// Runs the company on, and does `deed` after `later` ticks. `None` if it cannot be done then.
async fn run_on(world: &World, deed: Option<&Deed<'_>>, later: u64) -> Option<Ran> {
    let mut world = world.clone();
    world.scenario.years = YEARS;
    world.cash = PLENTY;
    let (begun, had) = (world.tick, world.profit());
    let done = world.standing().done;
    let mut ran = Ran::default();
    let mut missing = 0;
    while ran.profit.len() < MONTHS {
        let gone = world.tick - begun;
        if let Some(deed) = deed {
            if gone == later {
                missing = deed.begin(&mut world)?;
            }
            // A second track that is ordered comes first.
            let is_time = missing > 0 && gone.is_multiple_of(LOOKS) && world.orders.is_empty();
            if is_time && deed.add_train(&mut world, missing) {
                missing -= 1;
            }
        }
        if gone.is_multiple_of(LOOKS) {
            unlock(&mut world);
            pause().await;
        }
        world.tick();
        world.events.clear();
        if world.tick.is_multiple_of(MONTH) {
            ran.profit.push(world.profit() - had);
        }
    }
    ran.done = world.standing().done - done;
    Some(ran)
}

/// Sends a train that is locked in back, as a player would.
fn unlock(world: &mut World) {
    let mut locked = world.trains.iter().filter(|(_, train)| train.locked);
    if let Some(id) = locked.next().map(|(id, _)| *id) {
        // Where no way leads back it stays.
        let _ = world.apply(&Command::TurnBack(id));
    }
}

impl Deed<'_> {
    /// Does it, and returns how many trains are to be bought still.
    fn begin(&self, world: &mut World) -> Option<usize> {
        for command in self.commands {
            world.apply(command).ok()?;
        }
        let make = (self.fleet.engine, self.fleet.wagons.as_slice());
        for id in self.trains {
            if world.trains.get(id)?.make() != make {
                let refit = Command::Refit {
                    train: *id,
                    engine: make.0,
                    wagons: make.1.to_vec(),
                };
                world.apply(&refit).ok()?;
            }
        }
        Some(self.fleet.trains.saturating_sub(self.trains.len()))
    }

    /// Buys a train where a platform is free, first here and then at the other end.
    fn add_train(&self, world: &mut World, missing: usize) -> bool {
        let mut stops = self.stops.to_vec();
        stops.rotate_left(missing % self.stops.len());
        let buy = Command::BuyTrain {
            station: stops[0].station,
            engine: self.fleet.engine,
            wagons: self.fleet.wagons.clone(),
        };
        if world.apply(&buy).is_err() {
            return false;
        }
        let newest = world.trains.last_key_value();
        let train = *newest.expect("a train was bought").0;
        world.apply(&Command::SetRoute { train, stops }).is_ok()
    }
}
