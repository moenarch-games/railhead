//! What comes of something done to a line, found out by doing it on paper: the company as it is runs
//! on for [`MONTHS`] with it and without it, and what it makes more is what the remedy is worth. The
//! reckoning by formula ([`super::reckon_running`]) only says which trains are worth a try.
//!
//! No two runs are quite alike, for a train that comes a minute later meets others elsewhere. So what
//! is told is the mean of a few that begin at different times, and how far they lie apart.
//!
//! And few companies stay as they are. What takes most from a line is another one to its towns, for
//! then the people there are shared out; so that is tried, too. What adds most is a line that carries
//! on what a mill makes of its loads. Between the two lies what a month brings if one builds on
//! ([`More::builds`]).

use super::Fleet;
use super::remedy::PLENTY;
use crate::cargo::Cargo;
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
/// How much more other things matter to a second track, which carries more than any other remedy.
const DOUBLED: f64 = 1.7;
/// The part of what is said that has to come even at the least to be called steady.
const MOST_OF_IT: f64 = 0.5;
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
    /// The least and the most the mean month is likely to be if the company goes on building, and what
    /// that hangs on most.
    pub builds: [Money; 2],
    pub hinge: Option<Hinge>,
}

/// What other lines can do to one that is bettered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hinge {
    /// It carries people, and another line to one of its towns would take a part of them.
    Towns,
    /// It feeds a mill, and what that makes of it can be carried on.
    Mill,
}

/// How far the mean is to be believed, whatever else the company builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// At least half of it comes in any case.
    Close,
    /// Something comes of it in any case, but it may be much less.
    Rough,
    /// It may well bring nothing.
    Loose,
}

/// How the company fares if it leaves the line as it is: as things are and, for a line that carries
/// people, if another one draws on its towns.
#[derive(Clone, Debug)]
pub struct Left {
    pub(super) alone: Ran,
    pub(super) crowded: Option<Ran>,
}

impl More {
    /// How sure the mean is.
    #[must_use]
    pub fn trust(&self) -> Trust {
        let [least, _] = self.builds;
        if least >= (self.monthly() as f64 * MOST_OF_IT) as Money {
            Trust::Close
        } else if least >= 0 {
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

/// How much less and more than in any of the trials a month brings in about one case of ten each if the
/// company builds on, by what the line carries: measured on 126 maps with `--example remedies`. A mill
/// that is brought more makes more, which another line may carry on, and most of all a works that gets
/// coal, too. That is so little and so much however many loads there are, for one line more carries only
/// so many.
fn leeway(cargo: Cargo, doubles: bool) -> [Money; 2] {
    let pounds = match cargo {
        Cargo::Passengers => [2_000, 1_500],
        Cargo::Logs => [1_000, 2_000],
        Cargo::Ore => [3_000, 4_500],
        Cargo::Lumber | Cargo::Iron | Cargo::Coal => [1_500, 1_000],
    };
    let times = if doubles { DOUBLED } else { 1.0 };
    pounds.map(|pounds| (f64::from(pounds) * times) as Money * POUND)
}

/// What is done to a line: the commands, its trains, and how many of which make it then is to have.
pub(super) struct Deed<'a> {
    pub commands: &'a [Command],
    pub trains: &'a [TrainId],
    pub fleet: Fleet,
    pub stops: &'a [Stop],
    /// What the line carries, the towns it takes people from, and whether it gets a second track.
    pub cargo: Cargo,
    pub towns: &'a [usize],
    pub doubles: bool,
}

/// The company if it is left as it is.
pub(crate) async fn leave(world: &World) -> Ran {
    let ran = run_on(world, None, 0).await;
    ran.unwrap_or_default()
}

/// The same world with one more line to each of `towns`.
fn crowd(world: &World, towns: &[usize]) -> World {
    let mut world = world.clone();
    world.crowded = towns.to_vec();
    world
}

/// The company if it leaves a line to `towns` as it is.
pub(super) async fn leave_line(world: &World, towns: &[usize]) -> Left {
    let alone = leave(world).await;
    let crowded = if towns.is_empty() {
        None
    } else {
        Some(leave(&crowd(world, towns)).await)
    };
    Left { alone, crowded }
}

/// What comes of `deed` if it is done now. `None` if it cannot be.
pub(super) async fn once(world: &World, deed: &Deed<'_>, left: &Left) -> Option<(More, Ran)> {
    let ran = run_on(world, Some(deed), LATER[0]).await?;
    Some((more(std::slice::from_ref(&ran), &left.alone), ran))
}

/// What comes of `deed` in a few runs, of which `first` is there already, and what is to be expected if
/// the company builds on.
pub(super) async fn often(world: &World, deed: &Deed<'_>, left: &Left, first: Ran) -> More {
    let mut runs = vec![first];
    for later in &LATER[1..] {
        runs.extend(run_on(world, Some(deed), *later).await);
    }
    let mut found = more(&runs, &left.alone);
    let [mut least, mut most] = [found.least, found.most];
    if let Some(left) = &left.crowded
        && let Some(ran) = run_on(&crowd(world, deed.towns), Some(deed), LATER[0]).await
    {
        let shared = more(&[ran], left).monthly();
        [least, most] = [least.min(shared), most.max(shared)];
        found.hinge = Some(Hinge::Towns);
    } else if matches!(deed.cargo, Cargo::Ore | Cargo::Logs) {
        found.hinge = Some(Hinge::Mill);
    }
    let [less, over] = leeway(deed.cargo, deed.doubles);
    found.builds = [least - less, most + over];
    found
}

fn more(runs: &[Ran], left: &Ran) -> More {
    let count = runs.len() as Money;
    let at = |ran: &Ran, month: usize| ran.profit[month] - left.profit[month];
    let sum = |month: usize| runs.iter().map(|ran| at(ran, month)).sum::<Money>() / count;
    let before = |month: usize| month.checked_sub(1).map_or(0, sum);
    let means = || runs.iter().map(|ran| at(ran, MONTHS - 1) / MONTHS as Money);
    let (least, most) = (means().min().unwrap_or(0), means().max().unwrap_or(0));
    More {
        months: (0..MONTHS)
            .map(|month| sum(month) - before(month))
            .collect(),
        least,
        most,
        builds: [least, most],
        hinge: None,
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
