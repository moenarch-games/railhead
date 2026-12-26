//! The scripted player's judgment: which line to build next, which trains run on it, and when it is
//! worth more. Each [`Plan`] is another way of playing.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec2;

use super::{
    Opened, SIGHT, Way, add_train, double_line, open_way, signal_both, survey_way, survey_ways,
};
use crate::cargo::{Cargo, Wagon};
use crate::command::Command;
use crate::forecast::Course;
use crate::places::{Site, SiteKind};
use crate::replay::Session;
use crate::service::{MOST, answer};
use crate::survey::{CLIMB_WORTH, MAX_GRADIENT, Money, POUND, Refusal};
use crate::track::{StationId, TrainId};
use crate::train::{Engine, MAX_WAGONS, Stop, TICKS_PER_SECOND, price_of};
use crate::world::{MONTH, World};

/// How many more trains a line can get once it is double.
const MORE: usize = 5;
/// The seconds a journey loses at stations, and what a unit takes to load.
const TURNING: f64 = 60.0;
/// How much longer a journey takes on a single line with a loop that so many trains share.
const SHARED: [f64; 3] = [1.0, 1.25, 1.6];
const LOADING: f64 = 1.0 / 6.0;
/// The slowest a train may become on its climb, in metres a second.
const SLOWEST: f64 = 2.5;
const MONTH_SECONDS: f64 = MONTH as f64 / TICKS_PER_SECOND as f64;
/// How often a train that is locked in is turned back before it is lifted off the line.
const TURNED: u32 = 3;
/// What is kept for the trains and the first months of a line, and for bad months.
const RESERVE: Money = 34_000 * POUND;
const PURSE: Money = 4_000 * POUND;
/// How many months ahead the player reckons, and how often it looks at a line's trains again.
const HORIZON: f64 = 30.0;
/// How many months a second track may take to pay back where another line could be had instead.
const SOON: f64 = 15.0;
/// How many months it saves for one.
const SAVES: f64 = 4.0;
const LOOKS_AGAIN: u64 = 4;
/// The part of the ore or the logs there are that is held to reach a mill nobody serves yet.
const REACHES: f64 = 0.5;

/// What a competent player does: surveys what could be connected, builds the line that pays back
/// soonest with a passing loop and the trains that suit it, adds one when goods pile up, and puts
/// the profits into the next line: what an industry makes of deliveries once it has them, too.
/// Where goods still pile up it takes longer or stronger trains, or doubles the line and signals it
/// for more, if that pays in time.
#[derive(Default)]
pub struct Manager {
    pub plan: Plan,
    lines: Vec<Line>,
    /// Every way there is on the untouched map, if somebody has surveyed it already.
    pub ways: Option<Arc<Vec<Way>>>,
    /// How often each train was turned back.
    turned: BTreeMap<TrainId, u32>,
}

/// A way of playing: what the scripted player builds and carries, to compare one with another.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub name: &'static str,
    /// The gradients it tries for a line, the one it would rather have first.
    pub gradients: [f64; 2],
    /// What a metre of climbing there and back is worth to it, in pounds.
    pub climb_worth: f64,
    /// What it carries.
    pub carries: &'static [Cargo],
    /// The engines it buys, and the fewest and the most wagons its trains have.
    pub engines: &'static [Engine],
    pub wagons: [usize; 2],
    /// Whether it doubles lines.
    pub doubles: bool,
}

impl Default for Plan {
    fn default() -> Self {
        Self::ALLROUND
    }
}

const FREIGHT: &[Cargo] = &[
    Cargo::Logs,
    Cargo::Lumber,
    Cargo::Ore,
    Cargo::Iron,
    Cargo::Coal,
];

impl Plan {
    /// Takes whatever pays back soonest.
    pub const ALLROUND: Self = Self {
        name: "allround",
        gradients: [0.03, MAX_GRADIENT],
        climb_worth: CLIMB_WORTH,
        carries: &Cargo::ALL,
        engines: &Engine::ALL,
        wagons: [2, MAX_WAGONS],
        doubles: true,
    };
    pub const ALL: [Self; 7] = [
        Self::ALLROUND,
        // Plays as one did before engines differed and places answered.
        Self {
            name: "plain",
            engines: &[Engine::Tank],
            wagons: [3, 6],
            ..Self::ALLROUND
        },
        // Many cheap lines, as steep as they may be.
        Self {
            name: "cheap",
            gradients: [MAX_GRADIENT, MAX_GRADIENT],
            climb_worth: 0.0,
            doubles: false,
            ..Self::ALLROUND
        },
        // Few lines, as gentle as the land allows.
        Self {
            name: "gentle",
            gradients: [0.015, 0.025],
            climb_worth: 1500.0,
            ..Self::ALLROUND
        },
        Self {
            name: "people",
            carries: &[Cargo::Passengers],
            ..Self::ALLROUND
        },
        Self {
            name: "freight",
            carries: FREIGHT,
            ..Self::ALLROUND
        },
        Self {
            name: "single",
            doubles: false,
            ..Self::ALLROUND
        },
    ];
}

/// A line that could be built between two places, and what for.
#[derive(Clone, Debug)]
pub struct Offer {
    pub way: Way,
    pub cargo: Cargo,
    pub fleet: Fleet,
}

/// The trains for a line and what they are reckoned to bring.
#[derive(Clone, Debug, PartialEq)]
pub struct Fleet {
    pub engine: Engine,
    pub wagons: Vec<Wagon>,
    pub trains: usize,
    /// What the line earns in a month, less steam and what the trains cost.
    pub monthly: Money,
}

impl Fleet {
    /// The price of a train.
    fn each(&self) -> Money {
        price_of(self.engine, &self.wagons)
    }
}

/// What there is to carry on a line, and how many trains it lets run.
#[derive(Clone, Copy, Debug)]
struct Trade {
    cargo: Cargo,
    /// Units a month, both ways together.
    supply: f64,
    distance: f64,
    most: usize,
    is_double: bool,
    /// Whether it comes from the ground or from people, and so from a place that answers.
    grows: bool,
}

struct Line {
    from: usize,
    to: usize,
    cargo: Cargo,
    stops: [Stop; 2],
    fleet: Fleet,
    trains: Vec<TrainId>,
    /// How many can run without locking the line: one where there was no room for a loop.
    most: usize,
    /// Places along it.
    places: Vec<DVec2>,
    /// Whether it has a second track, and whether it cannot get one.
    is_double: bool,
    stays_single: bool,
    /// Whether the second track has yet to be laid and signalled.
    is_ordered: bool,
}

impl Manager {
    /// A player that keeps to `plan`.
    #[must_use]
    pub fn with(plan: Plan) -> Self {
        Self {
            plan,
            ..Self::default()
        }
    }

    /// Its lines in words, for looking into a game.
    #[must_use]
    pub fn describe(&self) -> String {
        let line = |line: &Line| {
            format!(
                "{:?} {}-{}: {} of {} trains, {:?} with {}, double {}",
                line.cargo,
                line.from,
                line.to,
                line.trains.len(),
                line.most,
                line.fleet.engine,
                line.fleet.wagons.len(),
                line.is_double,
            )
        };
        let lines: Vec<String> = self.lines.iter().map(line).collect();
        lines.join("; ")
    }

    /// Looks after the railway. Called every few seconds of the session.
    pub fn manage(&mut self, session: &mut Session) {
        self.unlock(session);
        // What is ordered has to be paid for when it comes.
        if !session.world.orders.is_empty() {
            return;
        }
        for line in self.lines.iter_mut().filter(|line| line.is_ordered) {
            line.is_ordered = false;
            line.is_double = signal_both(session, &line.places);
        }
        if self.add(session) {
            return;
        }
        if session.world.tick / MONTH % LOOKS_AGAIN == LOOKS_AGAIN - 1 {
            self.refit(session);
        }
        let begun = |line: &Line| line.trains.len() < line.fleet.trains.min(line.most).min(2);
        if self.lines.iter().any(begun) {
            return;
        }
        // A second track that soon pays back goes before another line.
        let doubles = self.plan.doubles;
        if !(doubles && self.double(session, SOON)) && !self.open(session) && doubles {
            self.double(session, HORIZON);
        }
    }

    /// Sends a train that is locked in back, which lets the others by. If the same ones lock
    /// again, one is lifted off.
    fn unlock(&mut self, session: &mut Session) {
        let trains = session.world.trains.iter();
        let locked = trains.filter(|(_, train)| train.locked);
        let mut locked: Vec<TrainId> = locked.map(|(id, _)| *id).collect();
        locked.sort_by_key(|id| self.turned.get(id).copied().unwrap_or(0));
        for id in locked {
            let turned = self.turned.entry(id).or_insert(0);
            if *turned < TURNED && session.apply(Command::TurnBack(id)).is_ok() {
                *turned += 1;
                break;
            }
            if *turned >= TURNED && session.apply(Command::SellTrain(id)).is_ok() {
                for line in &mut self.lines {
                    if line.trains.contains(&id) {
                        line.trains.retain(|other| *other != id);
                        line.most = line.trains.len().max(1);
                    }
                }
                break;
            }
        }
    }

    /// Buys a train for a line that has too few.
    fn add(&mut self, session: &mut Session) -> bool {
        for line in &mut self.lines {
            let waits =
                |stop: Stop| session.world.stations[&stop.station].waiting[line.cargo.index()];
            let room = (Wagon::CAPACITY as usize * line.fleet.wagons.len()) as f64;
            let is_piling = waits(line.stops[0]).max(waits(line.stops[1])) > room;
            let count = line.trains.len();
            let is_wanted = count < line.most && (count < line.fleet.trains.min(2) || is_piling);
            if is_wanted && session.world.cash > line.fleet.each() + PURSE {
                let mut stops = line.stops;
                stops.rotate_left(count % 2);
                let (engine, wagons) = (line.fleet.engine, &line.fleet.wagons);
                if let Ok(train) = add_train(session, engine, wagons, &stops) {
                    line.trains.push(train);
                    return true;
                }
            }
        }
        false
    }

    /// Gives the trains of a line other engines and wagons where that pays.
    fn refit(&mut self, session: &mut Session) {
        for line in &mut self.lines {
            let world = &session.world;
            let Some(course) = world.course(line.stops[0].station, line.stops[1].station) else {
                continue;
            };
            let trade = line.trade(world, line.most, line.is_double);
            let Some(better) = fit(&course, trade, &self.plan, line.trains.len()) else {
                continue;
            };
            let now = reckon(
                &course,
                trade,
                line.fleet.engine,
                &line.fleet.wagons,
                trade.most,
            );
            let gain = better.monthly - now.map_or(0, |fleet| fleet.monthly);
            let price = better.each() * line.trains.len() as Money;
            if gain as f64 * months_left(world).min(HORIZON) > price as f64 {
                line.fleet = better;
            }
            for id in &line.trains {
                let (engine, wagons) = (line.fleet.engine, line.fleet.wagons.clone());
                let is_other = session.world.trains[id].make() != (engine, wagons.as_slice());
                if is_other && session.world.cash > line.fleet.each() + PURSE {
                    // It only fails for want of money, and is tried again.
                    let train = *id;
                    let _ = session.apply(Command::Refit {
                        train,
                        engine,
                        wagons,
                    });
                }
            }
        }
    }

    /// Builds the next line, if there is one the money is there for.
    fn open(&mut self, session: &mut Session) -> bool {
        if session.world.cash < RESERVE {
            return false;
        }
        let ways = self
            .ways
            .get_or_insert_with(|| Arc::new(survey_ways(session, &self.plan)));
        let ways = Arc::clone(ways);
        let offers = self.weigh(&session.world, &ways);
        // A line that earns now is worth more than a better one to save up for.
        let next = offers.into_iter().find(|offer| {
            session.world.cash >= offer.way.price + RESERVE && self.is_open(&session.world, offer)
        });
        let Some(offer) = next else {
            return false;
        };
        // Track laid since may be in the way: then another line is looked for.
        let mut trial = session.clone();
        let mut opened = open_way(&mut trial, &offer.way);
        let mut way = offer.way.clone();
        if opened.is_none() {
            trial = session.clone();
            if let Some(other) = survey_way(session, way.from, way.to, &self.plan) {
                opened = open_way(&mut trial, &other);
                way = other;
            }
        }
        if let Some(opened) = opened
            && trial.world.cash >= RESERVE - PURSE
        {
            *session = trial;
            self.lines.push(line(&way, offer, opened));
            return true;
        }
        // Nothing comes of it: it is not asked for again.
        let is_other = |other: &&Way| (other.from, other.to) != (way.from, way.to);
        self.ways = Some(Arc::new(ways.iter().filter(is_other).cloned().collect()));
        false
    }

    /// What each of `ways` could be built for, the soonest paid back first.
    #[must_use]
    pub fn weigh(&self, world: &World, ways: &[Way]) -> Vec<Offer> {
        let mut offers = Vec::new();
        for way in ways {
            let [site, other] = [way.from, way.to].map(|index| &world.sites[index]);
            for cargo in Cargo::ALL {
                let trades = site.offers(cargo) && other.accepts(cargo);
                if !trades || !self.plan.carries.contains(&cargo) {
                    continue;
                }
                let trade = Trade {
                    cargo,
                    supply: monthly(world, &way.serves, cargo, site),
                    distance: site.at.distance(other.at),
                    most: way.most(),
                    is_double: false,
                    grows: site.makes().is_some(),
                };
                let Some(fleet) = fit(&way.course, trade, &self.plan, 0) else {
                    continue;
                };
                let price = (way.price + fleet.each() * fleet.trains as Money) as f64;
                let worth = fleet.monthly.max(1) as f64;
                offers.push((
                    [price, worth],
                    Offer {
                        way: way.clone(),
                        cargo,
                        fleet,
                    },
                ));
            }
        }
        // What an industry is brought is worth more if what it makes of that can be carried on.
        let payback = |[price, worth]: [f64; 2], offer: &Offer| {
            let recipe = world.sites[offer.way.to].kind.recipe();
            let made = recipe.filter(|recipe| recipe.from == offer.cargo);
            let next = made.into_iter().flat_map(|recipe| {
                offers.iter().filter(move |(_, next)| {
                    next.way.from == offer.way.to && next.cargo == recipe.makes
                })
            });
            next.map(|([more, brings], _)| (price + more) / (worth + brings))
                .fold(price / worth, f64::min)
        };
        let mut ranked: Vec<(f64, Offer)> = offers
            .iter()
            .map(|(terms, offer)| (payback(*terms, offer), offer.clone()))
            .collect();
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        ranked.into_iter().map(|(_, offer)| offer).collect()
    }

    /// Doubles a line that has more to carry than its trains can, if that pays back in so many
    /// months and in the time left.
    fn double(&mut self, session: &mut Session, within: f64) -> bool {
        let world = &session.world;
        for line in &mut self.lines {
            if line.is_double || line.stays_single || line.trains.len() < line.most {
                continue;
            }
            let Some(course) = world.course(line.stops[0].station, line.stops[1].station) else {
                continue;
            };
            let with = |trains, is_double| {
                let trade = line.trade(world, trains, is_double);
                reckon(
                    &course,
                    trade,
                    line.fleet.engine,
                    &line.fleet.wagons,
                    trains,
                )
            };
            let worth = |fleet: &Fleet| {
                fleet.monthly as f64 * HORIZON - (fleet.each() * fleet.trains as Money) as f64
            };
            // Where a station keeps one platform, more trains than there are blocks would jam.
            let blocks = (2.0 * line.trade(world, 1, true).distance / SIGHT) as usize;
            let most = (line.most + MORE).min(blocks).max(line.most);
            let more = (line.most..=most).filter_map(|trains| with(trains, true));
            let then = more.max_by(|a, b| worth(a).total_cmp(&worth(b)));
            let (Some(now), Some(then)) = (with(line.most, false), then) else {
                continue;
            };
            let gain = (then.monthly - now.monthly) as f64 * months_left(world).min(within);
            let trains = then.trains.saturating_sub(line.trains.len()) as Money * line.fleet.each();
            if gain < trains as f64 {
                continue;
            }
            let mut trial = session.clone();
            // The price of the track and of the trains, and whether it is laid at once.
            let (track, is_laid) = match double_line(&mut trial, &line.places) {
                Ok(true) => (world.cash - trial.world.cash, true),
                Ok(false) => {
                    let order = trial.world.orders.last().expect("just ordered");
                    (order.price, false)
                }
                Err(Refusal::TooExpensive { price, .. }) => {
                    // It is worth to save for it.
                    let is_near = price as f64 <= world.cash as f64 + SAVES * brings(world);
                    if gain > (price + trains) as f64 && is_near {
                        return true;
                    }
                    continue;
                }
                Err(_) => {
                    line.stays_single = true;
                    continue;
                }
            };
            if gain > (track + trains) as f64 && world.cash > track + line.fleet.each() + PURSE {
                line.is_double = true;
                line.is_ordered = !is_laid;
                line.most = then.trains;
                *session = trial;
                return true;
            }
        }
        false
    }

    /// Whether there is something to carry on an offered line: an industry has one line for each
    /// cargo, and what it makes of deliveries waits for the line that brings them.
    fn is_open(&self, world: &World, offer: &Offer) -> bool {
        let (from, to) = (offer.way.from, offer.way.to);
        if self
            .lines
            .iter()
            .any(|line| (line.from, line.to) == (from, to))
        {
            return false;
        }
        let site = &world.sites[from];
        if site.kind == SiteKind::Town {
            return true;
        }
        let is_taken = |line: &Line| line.from == from && line.cargo == offer.cargo;
        let feeds = |line: &Line| {
            let recipe = site.kind.recipe();
            line.to == from && recipe.is_some_and(|recipe| recipe.from == line.cargo)
        };
        !self.lines.iter().any(is_taken) && (site.makes().is_some() || self.lines.iter().any(feeds))
    }
}

impl Line {
    fn trade(&self, world: &World, most: usize, is_double: bool) -> Trade {
        let [from, to] = self.stops.map(|stop| &world.stations[&stop.station]);
        let serves = [from.serves.clone(), to.serves.clone()];
        Trade {
            cargo: self.cargo,
            supply: monthly(world, &serves, self.cargo, &world.sites[self.from]),
            distance: from.at.distance(to.at),
            most,
            is_double,
            grows: world.sites[self.from].makes().is_some(),
        }
    }
}

/// What the railway earned in a month of late.
fn brings(world: &World) -> f64 {
    let months = &world.months[..world.months.len().min(6)];
    let earned: Money = months.iter().map(|month| month.earned - month.spent).sum();
    earned as f64 / months.len().max(1) as f64
}

/// The months a map has left.
fn months_left(world: &World) -> f64 {
    let months = u64::from(world.scenario.years) * 12;
    months.saturating_sub(world.tick / MONTH) as f64
}

/// The trains that bring most on a line for their price, at least `least` of them.
fn fit(course: &Course, trade: Trade, plan: &Plan, least: usize) -> Option<Fleet> {
    let mut best: Option<(f64, Fleet)> = None;
    for engine in plan.engines {
        for count in plan.wagons[0]..=plan.wagons[1] {
            let wagons = vec![trade.cargo.wagon(); count];
            for trains in least.max(1)..=trade.most.max(least) {
                let Some(fleet) = reckon(course, trade, *engine, &wagons, trains) else {
                    continue;
                };
                let worth =
                    fleet.monthly as f64 * HORIZON - (fleet.each() * trains as Money) as f64;
                if best.as_ref().is_none_or(|(most, _)| worth > *most) {
                    best = Some((worth, fleet));
                }
            }
        }
    }
    best.map(|(_, fleet)| fleet)
}

/// What so many trains bring in a month; `None` if they hardly get up the line.
fn reckon(
    course: &Course,
    trade: Trade,
    engine: Engine,
    wagons: &[Wagon],
    trains: usize,
) -> Option<Fleet> {
    let journey = course.journey(engine, wagons, trade.cargo, trade.distance);
    if journey.there.slowest.min(journey.back.slowest) < SLOWEST {
        return None;
    }
    let ways = if trade.cargo == Cargo::Passengers {
        2.0
    } else {
        1.0
    };
    let units = f64::from(Wagon::CAPACITY) * wagons.len() as f64;
    let run = journey.there.seconds + journey.back.seconds;
    let shared = if trade.is_double {
        1.0
    } else {
        SHARED[trains.clamp(1, SHARED.len()) - 1]
    };
    let round = run * shared + TURNING + ways * units * LOADING;
    let rounds = MONTH_SECONDS * trains as f64 / round;
    // Some of what waits is lost before the next train comes.
    let lost = trade.cargo.spoils() / rounds;
    let kept = (1.0 - libm::exp(-lost)) / lost;
    // The place answers to how much of it is fetched, month by month.
    let (mut supply, mut carried) = (trade.supply, 0.0);
    for _ in 0..HORIZON as usize {
        let fetched = (supply * kept).min(rounds * ways * units);
        carried += fetched / HORIZON;
        if trade.grows {
            supply *= 1.0 + answer(fetched / supply);
            supply = supply.min(trade.supply * MOST);
        }
    }
    let earned = journey.paid as f64 * carried / (ways * units);
    let steam = (journey.there.steam + journey.back.steam) as f64 * rounds;
    let upkeep = engine.upkeep() as f64 * trains as f64;
    Some(Fleet {
        engine,
        wagons: wagons.to_vec(),
        trains,
        monthly: (earned - steam - upkeep) as Money,
    })
}

fn line(way: &Way, offer: Offer, opened: Opened) -> Line {
    let stations: [StationId; 2] = opened.stations.into();
    Line {
        from: way.from,
        to: way.to,
        cargo: offer.cargo,
        stops: [
            Stop {
                station: stations[0],
                full_load: offer.cargo != Cargo::Passengers,
            },
            Stop {
                station: stations[1],
                full_load: false,
            },
        ],
        fleet: offer.fleet,
        trains: Vec::new(),
        most: if opened.passing { way.most() } else { 1 },
        places: opened.places,
        is_double: false,
        stays_single: false,
        is_ordered: false,
    }
}

/// What there is to carry in a month from `site` on a line whose stations serve what `serves`
/// says.
fn monthly(world: &World, serves: &[Vec<(usize, f64)>; 2], cargo: Cargo, site: &Site) -> f64 {
    if let Some(recipe) = site.kind.recipe() {
        let source = world.sites.iter().filter_map(Site::makes);
        let source = source.filter(|(made, _)| *made == recipe.from);
        let hoped: f64 = source.map(|(_, amount)| amount * REACHES).sum();
        let brought = site.service.brought(recipe.from);
        let comes = if brought > 0.0 { brought } else { hoped };
        let made = recipe.share * comes;
        let helped = recipe.with.map_or(0.0, |helper| {
            let helped = comes.min(site.service.brought(helper.cargo) / helper.each);
            helped * (helper.share - recipe.share)
        });
        return made + helped;
    }
    let of = |(index, share): &(usize, f64)| match world.sites[*index].makes() {
        Some((made, amount)) if made == cargo => amount * share,
        _ => 0.0,
    };
    serves.iter().flatten().map(of).sum()
}
