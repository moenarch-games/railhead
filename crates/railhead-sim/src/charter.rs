//! What a company was founded to do. A charter is one way to win a game, and says what the right
//! railway is: one asks for profit, one for tonnage on one line and one for speed across the
//! hills. Which ones a company is offered depends on its map.

use serde::{Deserialize, Serialize};

use crate::autoplay::{Style, carriers, fastest, find_way};
use crate::cargo::Cargo;
use crate::errand::{Errand, at_once};
use crate::hash::Hasher;
use crate::places::{Site, SiteKind};
use crate::replay::Session;
use crate::survey::{Money, POUND};
use crate::track::StationId;
use crate::world::World;

/// How many charters a company chooses from.
pub const OFFERED: usize = 3;
/// How many months back the pace counts.
const LATELY: usize = 6;

/// What has to be done before the years are over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Charter {
    /// So much operating profit in all: what trains earn, less what running them and keeping the
    /// line costs. Building does not count against it.
    Dividend { profit: Money },
    /// So many units of one cargo brought to one place, from wherever.
    Feed {
        cargo: Cargo,
        place: usize,
        units: u32,
    },
    /// So many people carried between two towns, either way, by trains that make at least `speed`
    /// kilometres an hour as the crow flies.
    Join {
        towns: [usize; 2],
        people: u32,
        speed: u32,
    },
}

/// A load that a train brought and was paid for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delivery {
    pub cargo: Cargo,
    pub units: u32,
    pub from: StationId,
    pub to: StationId,
    /// How far apart the two are, in metres, and how long it was on the way.
    pub distance: f64,
    pub seconds: f64,
}

impl Delivery {
    /// Kilometres an hour as the crow flies.
    #[must_use]
    pub fn speed(&self) -> f64 {
        speed(self.distance, self.seconds)
    }
}

/// The kilometres an hour of who goes `distance` metres in `seconds`.
#[must_use]
pub fn speed(distance: f64, seconds: f64) -> f64 {
    distance / seconds.max(1.0) * 3.6
}

/// What a company has done of its charter.
#[derive(Clone, Debug, PartialEq)]
pub struct Tally {
    pub charter: Charter,
    /// The units that counted, where the charter counts units.
    counted: u32,
    /// What was done at the end of each month of late, the last one first.
    ends: Vec<f64>,
}

/// How far along a company is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// What is done and what is asked: pounds, units, people or places.
    pub done: f64,
    pub asked: f64,
    /// What a month of late added.
    pub pace: f64,
    /// The months until it is met if things go on as they do; `None` if they never get there.
    pub ahead: Option<f64>,
}

impl Standing {
    #[must_use]
    pub fn is_met(&self) -> bool {
        self.done >= self.asked
    }
}

impl Charter {
    /// Its name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Dividend { .. } => "A dividend",
            Self::Feed { .. } => "A pit to work",
            Self::Join { .. } => "Two towns to join",
        }
    }

    /// The places it names.
    #[must_use]
    pub fn places(&self) -> Vec<usize> {
        match *self {
            Self::Feed { place, .. } => vec![place],
            Self::Join { towns, .. } => towns.to_vec(),
            Self::Dividend { .. } => Vec::new(),
        }
    }

    /// The pairs of places between which what it wants can be carried.
    #[must_use]
    pub fn lines(&self, sites: &[Site]) -> Vec<[usize; 2]> {
        match *self {
            Self::Dividend { .. } => Vec::new(),
            Self::Join { towns, .. } => vec![towns],
            Self::Feed { cargo, place, .. } => {
                let senders = sites.iter().enumerate().filter(|(_, s)| s.offers(cargo));
                senders.map(|(index, _)| [index, place]).collect()
            }
        }
    }

    /// Whether a load of `cargo` from a station that serves `from` to one that serves `to` counts,
    /// if it is not too slow.
    #[must_use]
    pub fn wants(&self, cargo: Cargo, from: &[(usize, f64)], to: &[(usize, f64)]) -> bool {
        let serves =
            |places: &[(usize, f64)], index| places.iter().any(|(place, _)| *place == index);
        match *self {
            Self::Dividend { .. } => false,
            Self::Feed {
                cargo: asked,
                place,
                ..
            } => cargo == asked && serves(to, place),
            Self::Join { towns: [a, b], .. } => {
                let joins = |a, b| serves(from, a) && serves(to, b);
                cargo == Cargo::Passengers && (joins(a, b) || joins(b, a))
            }
        }
    }

    /// The speed below which nothing counts, in kilometres an hour as the crow flies.
    #[must_use]
    pub fn least_speed(&self) -> f64 {
        match self {
            Self::Join { speed, .. } => f64::from(*speed),
            _ => 0.0,
        }
    }

    fn asked(&self) -> f64 {
        match *self {
            Self::Dividend { profit } => profit as f64 / POUND as f64,
            Self::Feed { units, .. } => f64::from(units),
            Self::Join { people, .. } => f64::from(people),
        }
    }
}

impl Tally {
    #[must_use]
    pub fn of(charter: Charter) -> Self {
        Self {
            charter,
            counted: 0,
            ends: Vec::new(),
        }
    }

    /// Takes note of a delivery. Returns whether it counted.
    pub fn note(&mut self, world: &World, load: &Delivery) -> bool {
        // A station that has been taken up since serves nobody.
        let serves = |id| world.stations.get(&id).map(|station| &station.serves);
        let (Some(from), Some(to)) = (serves(load.from), serves(load.to)) else {
            return false;
        };
        let counts =
            self.charter.wants(load.cargo, from, to) && load.speed() >= self.charter.least_speed();
        if counts {
            self.counted += load.units;
        }
        counts
    }

    fn done(&self, world: &World) -> f64 {
        match self.charter {
            Charter::Dividend { .. } => world.profit() as f64 / POUND as f64,
            Charter::Feed { .. } | Charter::Join { .. } => f64::from(self.counted),
        }
    }

    /// Ends the month.
    pub fn close_month(&mut self, world: &World) {
        self.ends.insert(0, self.done(world));
        self.ends.truncate(LATELY + 1);
    }

    /// How far along `world`'s company is.
    #[must_use]
    pub fn standing(&self, world: &World) -> Standing {
        let (done, asked) = (self.done(world), self.charter.asked());
        let last = self.ends.first().copied().unwrap_or(0.0);
        // The first months of a company count from nothing.
        let (months, first) = if self.ends.len() > LATELY {
            (LATELY, self.ends[LATELY])
        } else {
            (self.ends.len().max(1), 0.0)
        };
        let pace = (last - first) / months as f64;
        let ahead = if done >= asked {
            Some(0.0)
        } else {
            (pace > 0.0).then_some((asked - done) / pace)
        };
        Standing {
            done,
            asked,
            pace,
            ahead,
        }
    }

    pub(crate) fn digest(&self, hasher: &mut Hasher) {
        hasher.word(u64::from(self.counted));
        self.ends.iter().for_each(|end| hasher.real(*end));
    }
}

/// The profit a dividend asks for.
pub const DIVIDEND: Money = 700_000 * POUND;

/// The kinds of charter besides the dividend. Each is drawn for a map from what its land allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Coal from the rich pit beyond the range.
    Pit,
    /// Fast trains between a town on this side of it and the crowded one beyond.
    Join,
}

impl Kind {
    pub const ALL: [Self; 2] = [Self::Pit, Self::Join];
}

/// The most the line for a charter may cost: what a company has at the start, less its first trains.
const DEAREST: Money = 216_000 * POUND;
/// How far apart places are that a charter asks for a line between, in metres.
const APART: std::ops::Range<f64> = 900.0..3_000.0;
/// How many pairs of places are surveyed before a kind of charter is given up for a map.
const TRIED: usize = 3;
/// The months in which a line carries what is asked: the years less the time to build it, to buy its
/// trains and to find it too small.
const CARRYING: f64 = 40.0;
/// How far between what trains carry on a single line and on a double one lies what is asked.
const BETWEEN: f64 = 0.35;
/// The same for people, who fill a second track later.
const HURRIED: f64 = 0.2;
/// The share asked of the best speed there is: a train that waits in a loop for another misses it, and
/// so does one on a way that winds or climbs much more.
const FAST: f64 = 0.85;
/// The best speed below which nobody would speak of a fast service.
const SLOW: f64 = 30.0;
/// The most a second way may fall behind the best for the choice between them to count, in
/// kilometres an hour.
const BEHIND: f64 = 12.0;
impl World {
    /// Draws up a charter of `kind` for this map, a bit at a time: it takes a survey. `None` if one
    /// could not be met here. The map has to be untouched.
    #[must_use]
    pub fn drawing(&self, kind: Kind) -> Errand<Option<Charter>> {
        let world = self.clone();
        Errand::new(async move { draw(&world, kind).await })
    }

    /// The charters the company is offered here, the dividend first.
    #[must_use]
    pub fn charters(&self) -> Vec<Charter> {
        let mut charters = vec![Charter::Dividend { profit: DIVIDEND }];
        charters.extend(Kind::ALL.iter().filter_map(|kind| self.charter_of(*kind)));
        charters
    }

    /// A charter of `kind` for this map, if there is one.
    #[must_use]
    pub fn charter_of(&self, kind: Kind) -> Option<Charter> {
        at_once(draw(self, kind))
    }
}

async fn draw(world: &World, kind: Kind) -> Option<Charter> {
    match kind {
        Kind::Pit => pit(world).await,
        Kind::Join => join(world).await,
    }
}

/// `value` in whole steps.
fn whole(value: f64, step: f64) -> u32 {
    ((value / step).round() * step) as u32
}

/// The pairs of a site of `from` and one of `to` that a charter may be about, the ones about a mile
/// apart first.
fn pairs(
    world: &World,
    from: impl Fn(&Site) -> bool,
    to: impl Fn(&Site) -> bool,
) -> Vec<[usize; 2]> {
    let sites = &world.sites;
    let mut pairs = Vec::new();
    for (a, one) in sites.iter().enumerate().filter(|(_, site)| from(site)) {
        for (b, other) in sites.iter().enumerate().filter(|(_, site)| to(site)) {
            let apart = one.at.distance(other.at);
            let is_known = pairs.iter().any(|(_, pair)| *pair == [b, a]);
            if a != b && !is_known && APART.contains(&apart) {
                pairs.push(((apart - 1_700.0).abs(), [a, b]));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    pairs
        .into_iter()
        .take(TRIED)
        .map(|(_, pair)| pair)
        .collect()
}

/// Coal from the rich pit beyond the range for who burns it. More than a single line carries.
async fn pit(world: &World) -> Option<Charter> {
    let cargo = Cargo::Coal;
    let session = Session::of(world.clone());
    let works = |site: &Site| site.kind == SiteKind::Works;
    let sends = |site: &Site| site.offers(cargo);
    let mut tried = pairs(world, sends, works);
    tried.extend(pairs(world, sends, |site| {
        site.accepts(cargo) && !works(site)
    }));
    for [from, to] in tried.into_iter().take(TRIED) {
        let way = find_way(&session, from, to, &Style::THROUGH).await;
        let Some(way) = way.filter(|way| way.price <= DEAREST) else {
            continue;
        };
        let Some([single, double]) = carriers(world, &way, cargo, 0.0) else {
            continue;
        };
        let monthly = single + (double - single).max(0.0) * BETWEEN;
        return Some(Charter::Feed {
            cargo,
            place: to,
            units: whole(monthly * CARRYING, 100.0),
        });
    }
    None
}

/// The crowded town beyond the range and one on this side, or two on this side where no line across is
/// both fast and within reach: faster than a train goes that takes the wrong way or waits.
async fn join(world: &World) -> Option<Charter> {
    let session = Session::of(world.clone());
    let range = world.land.range()?;
    let town = |site: &Site| site.kind == SiteKind::Town;
    let is_beyond = |site: &Site| range.place(site.at).1 > 0.0;
    let near = |site: &Site| town(site) && !is_beyond(site);
    let across = pairs(world, near, |site| town(site) && is_beyond(site));
    let beside = pairs(world, near, near);
    let crosses = across.len();
    let mut best: Option<(f64, Charter)> = None;
    for (index, [near, far]) in across.into_iter().chain(beside).enumerate() {
        if index >= crosses && best.is_some() {
            break;
        }
        let mut ways = Vec::new();
        for style in [Style::ROUND, Style::OVER, Style::THROUGH] {
            let way = find_way(&session, near, far, &style).await;
            if let Some(way) = way.filter(|way| way.price <= DEAREST) {
                ways.push((fastest(&way.course, way.distance), way));
            }
        }
        ways.sort_by(|a, b| b.0.total_cmp(&a.0));
        let Some((fast, way)) = ways.first().filter(|(speed, _)| *speed > SLOW) else {
            continue;
        };
        let next = ways.get(1).map_or(0.0, |(speed, _)| *speed);
        let speed = (FAST * fast).floor();
        let Some([single, double]) = carriers(world, way, Cargo::Passengers, speed) else {
            continue;
        };
        // Of several pairs the one where it matters most which way the line goes.
        let gap = (fast - next).min(BEHIND);
        if best.as_ref().is_none_or(|(most, _)| gap > *most) {
            let monthly = single + (double - single).max(0.0) * HURRIED;
            let charter = Charter::Join {
                towns: [near, far],
                people: whole(monthly * CARRYING, 100.0),
                speed: speed as u32,
            };
            best = Some((gap, charter));
        }
    }
    best.map(|(_, charter)| charter)
}
