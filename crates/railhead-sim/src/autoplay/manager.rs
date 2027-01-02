//! The scripted player's judgment: which line to build next, which trains run on it, and when it is
//! worth more. Each [`Plan`] is another way of playing.

use std::collections::BTreeMap;
use std::sync::Arc;

use glam::DVec2;

mod remedy;
mod trial;

pub(crate) use remedy::Running;
pub use remedy::{Gain, Remedy};
pub use trial::{Hinge, Left, MONTHS, More, Trust};

use super::{Opened, Style, Way, add_train, open_way, survey_way, survey_ways};
use crate::cargo::{Cargo, Wagon};
use crate::charter::{Charter, speed};
use crate::command::Command;
use crate::errand::at_once;
use crate::forecast::{Course, Journey, Run};
use crate::places::{Site, SiteKind};
use crate::replay::Session;
use crate::service::{MOST, answer};
use crate::signal::SIGHT;
use crate::survey::{Money, POUND};
use crate::surveyor::Proposal;
use crate::track::{StationId, TrainId};
use crate::train::{Engine, MAX_WAGONS, Stop, TICKS_PER_SECOND, length_of, mass_of, price_of};
use crate::world::{MONTH, World};

/// What a second track costs for each pound of the first line.
const SECOND: f64 = 0.7;
/// How many more trains a line can get once it is double.
const MORE: usize = 5;
/// The seconds a journey loses at stations, and what a unit takes to load.
const TURNING: f64 = 60.0;
/// How much longer a journey takes on a single line for every other train that shares a passing place
/// or the way to one.
const SHARED: f64 = 0.55;
/// How many trains a single line with so many passing loops has room for: one on each piece between
/// them. One more carries hardly more, and with two more the line carries less than before.
pub(crate) const fn room_for(loops: usize) -> usize {
    loops + 1
}

/// The seconds between two trains that a station lets come one after the other.
const HEADWAY: f64 = 100.0;
/// The share of their journeys that three passenger trains make for people, and not for each other.
const BUNCHED: f64 = 0.6;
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
/// The months a new line's profit is behind what it is reckoned to bring.
const STARTING: f64 = 2.0;
/// How many months it saves for one.
const SAVES: f64 = 4.0;
const LOOKS_AGAIN: u64 = 3;
/// How many months pass before it looks for a cut-off again.
const BETTERS: u64 = 8;
/// What a whole charter is worth to the player besides the money its trains earn, shared out over the
/// units it asks for.
const PRIZE: f64 = 2_000_000.0;
/// The profit it plays for as long as it sees no way to its charter, in pounds.
const LIVELIHOOD: f64 = 400_000.0;
/// How much more than what is asked it plays for where profit is: its reckoning is the best that can
/// happen, and who stops building when that would do comes late.
const AMBITION: f64 = 1.5;
/// The part of the ore or the logs there are that is held to reach a mill nobody serves yet.
const REACHES: f64 = 0.5;

/// What a competent player does: surveys what could be connected, builds the line that pays back
/// soonest with a passing loop and the trains that suit it, adds one when goods pile up, and puts
/// the profits into the next line: what an industry makes of deliveries once it has them, too.
/// Where goods still pile up it takes longer or stronger trains, or doubles the line and signals it
/// for more, if that pays in time.
#[derive(Clone, Default)]
pub struct Manager {
    pub plan: Plan,
    lines: Vec<Line>,
    /// Every way there is on the untouched map, if somebody has surveyed it already.
    pub ways: Option<Arc<Vec<Way>>>,
    /// Whether those the charter asks for are among them.
    knows_charter: bool,
    /// How often each train was turned back.
    turned: BTreeMap<TrainId, u32>,
    /// The month, and the lines and the ways there were, when it found nothing to build.
    looked: Option<(u64, usize, usize)>,
    /// What it has done to its lines, the first thing first.
    pub works: Vec<Work>,
    /// What could be done about them.
    found: Vec<Mending>,
}

/// Something done to a line: when, to which of the player's lines, what, and what it cost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Work {
    pub month: u64,
    pub line: usize,
    /// Nothing but laying it in the first place, if there is none.
    pub what: Option<Remedy>,
    pub price: Money,
}

/// Something it could do about one of its lines.
#[derive(Clone)]
struct Mending {
    line: usize,
    remedy: Remedy,
    way: Proposal,
    /// Whether it was tried on paper, or only reckoned.
    is_tried: bool,
}

impl Mending {
    fn worth(&self, months: f64) -> Option<f64> {
        let gain = self.way.gain.as_ref()?;
        Some(gain.worth(self.way.price, months))
    }
}

/// A way of playing: what the scripted player builds and carries, to compare one with another.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub name: &'static str,
    /// The lines it lays: of several styles it weighs one against the others.
    pub styles: &'static [Style],
    /// What it carries.
    pub carries: &'static [Cargo],
    /// The engines it buys, and the fewest and the most wagons its trains have.
    pub engines: &'static [Engine],
    pub wagons: [usize; 2],
    /// What it does about its lines once trains run on them.
    pub mends: &'static [Remedy],
    /// Whether it asks what comes of a remedy as the surveyor does, by trying it on paper, or trusts
    /// its reckoning, which takes a hundredth of the time.
    pub tries: bool,
    /// Whether it does more than run the trains its lines may have.
    pub builds: bool,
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
    /// Takes whatever pays back soonest, and weighs the ways past the hills for each line.
    pub const ALLROUND: Self = Self {
        name: "allround",
        styles: &[Style::ROUND, Style::OVER, Style::THROUGH],
        carries: &Cargo::ALL,
        engines: &Engine::ALL,
        wagons: [2, MAX_WAGONS],
        mends: &Remedy::ALL,
        tries: false,
        builds: true,
    };
    pub const ALL: [Self; 14] = [
        Self::ALLROUND,
        // Asks the surveyor before it does something about a line, and believes it.
        Self {
            name: "asks",
            tries: true,
            ..Self::ALLROUND
        },
        // One way past the hills on every line.
        Self {
            name: "round",
            styles: &[Style::ROUND],
            ..Self::ALLROUND
        },
        Self {
            name: "over",
            styles: &[Style::OVER],
            ..Self::ALLROUND
        },
        Self {
            name: "through",
            styles: &[Style::THROUGH],
            ..Self::ALLROUND
        },
        // Plays as one did before engines differed and places answered.
        Self {
            name: "plain",
            engines: &[Engine::Tank],
            wagons: [3, 6],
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
            mends: &[Remedy::Trains, Remedy::Loops, Remedy::CutOff],
            ..Self::ALLROUND
        },
        // The lines it ends with are those it began with, or it knows one answer to all.
        Self {
            name: "leaves",
            mends: &[],
            ..Self::ALLROUND
        },
        Self {
            name: "refits",
            mends: &[Remedy::Trains],
            ..Self::ALLROUND
        },
        Self {
            name: "loops",
            mends: &[Remedy::Loops],
            ..Self::ALLROUND
        },
        Self {
            name: "doubles",
            mends: &[Remedy::Second],
            ..Self::ALLROUND
        },
        Self {
            name: "cuts",
            mends: &[Remedy::CutOff],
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
    /// What it costs to double it once it is busy, trains and all, and what that brings a month.
    pub doubled: Option<Doubled>,
}

/// What a second track costs, trains and all, and what it brings a month: money, and what counts
/// for the charter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doubled {
    pub price: Money,
    pub gain: Money,
    pub counted: f64,
}

impl Offer {
    /// What the line and its trains cost.
    #[must_use]
    pub fn price(&self) -> Money {
        self.way.price + self.fleet.each() * self.fleet.trains as Money
    }
}

/// The trains for a line and what they are reckoned to bring.
#[derive(Clone, Debug, PartialEq)]
pub struct Fleet {
    pub engine: Engine,
    pub wagons: Vec<Wagon>,
    pub trains: usize,
    /// What the line earns in a month, less steam and what the trains cost.
    pub monthly: Money,
    /// The units a month they carry, the part of them that counts for the company's charter, and what
    /// they could carry if there were more.
    pub carried: f64,
    pub counted: f64,
    pub room: f64,
    /// What it is worth to the company besides the money, a month, in pounds.
    prize: f64,
    /// One of them going there full and back again.
    pub journey: Journey,
    /// The kilometres an hour they make as the crow flies, with the waits for each other.
    pub speed: f64,
}

impl Fleet {
    /// The price of a train.
    fn each(&self) -> Money {
        price_of(self.engine, &self.wagons)
    }

    /// What they bring a month, and what that is worth for the charter.
    fn worth(&self) -> Money {
        self.monthly + (self.prize * POUND as f64) as Money
    }
}

/// What a unit is worth for a charter, in pounds, if it travels fast enough.
#[derive(Clone, Copy, Debug, Default)]
struct Prize {
    counts: bool,
    each: f64,
    speed: f64,
}

/// What a unit of `cargo` between the places the stations serve is worth to the company.
fn prize(world: &World, serves: &[Vec<(usize, f64)>; 2], cargo: Cargo) -> Prize {
    let charter = &world.scenario.charter;
    if world.standing().is_met() {
        return Prize::default();
    }
    if charter.wants(cargo, &serves[0], &serves[1]) {
        let asked = world.standing().asked;
        return Prize {
            counts: true,
            each: PRIZE / asked,
            speed: charter.least_speed(),
        };
    }
    Prize::default()
}

/// What there is to carry on a line, and how many trains it lets run.
#[derive(Clone, Copy, Debug)]
struct Trade {
    cargo: Cargo,
    /// Units a month, both ways together.
    supply: f64,
    distance: f64,
    most: usize,
    /// How many passing places it has while it is a single line, and whether it is double.
    loops: usize,
    is_double: bool,
    /// Whether more trains than there is room for get into each other's way.
    crowds: bool,
    /// How many times as much the place may come to send, if it is one that answers.
    grows: Option<f64>,
    prize: Prize,
}

#[derive(Clone)]
struct Line {
    /// What it cost to lay.
    price: Money,
    /// The name of the style it was laid in.
    style: &'static str,
    from: usize,
    to: usize,
    cargo: Cargo,
    stops: [Stop; 2],
    fleet: Fleet,
    trains: Vec<TrainId>,
    /// How many can run without locking the line: one where there was no room for a loop.
    most: usize,
    loops: usize,
    /// Places along it.
    places: Vec<DVec2>,
    /// Whether it has a second track.
    is_double: bool,
    /// Whether the second track has yet to be laid.
    is_ordered: bool,
    /// The month it was last asked what can be done about it, the one a cut-off was looked for, and
    /// how much was done.
    looked: u64,
    searched: u64,
    mended: usize,
    /// How many trains its track has room for, as trains that locked have shown.
    bears: usize,
    /// Whether its trains are bought at once: that is how the remedy was tried.
    hurries: bool,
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
                "{:?} {}-{} {}: {} of {} trains, {:?} with {}, double {}, bettered {}, reckoned {}",
                line.cargo,
                line.from,
                line.to,
                line.style,
                line.trains.len(),
                line.most,
                line.fleet.engine,
                line.fleet.wagons.len(),
                line.is_double,
                line.mended,
                line.fleet.monthly / POUND,
            )
        };
        let lines: Vec<String> = self.lines.iter().map(line).collect();
        lines.join("; ")
    }

    /// How many better ways it has laid where trains ran already.
    #[must_use]
    pub fn bettered(&self) -> usize {
        self.lines.iter().map(|line| line.mended).sum()
    }

    /// The stations of each line, its cargo, and how many trains it may have.
    pub fn served(&self) -> impl Iterator<Item = ([Stop; 2], Cargo, usize)> {
        self.lines.iter().map(|l| (l.stops, l.cargo, l.most))
    }

    /// Lets one of its lines have so many trains, whatever it reckons.
    pub fn grant(&mut self, line: usize, trains: usize) {
        let line = &mut self.lines[line];
        line.hurries = false;
        line.most = trains.max(1);
        line.fleet.trains = line.most;
    }

    /// The trains of each line.
    pub fn trains(&self) -> impl Iterator<Item = &[TrainId]> {
        self.lines.iter().map(|line| line.trains.as_slice())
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
            let network = &session.world.network;
            let mut places = line.places.iter();
            line.is_double = places.any(|place| {
                let near = network.nearest(*place, 1.0);
                near.is_some_and(|at| network.segments[&at.segment].running.is_some())
            });
        }
        if self.add(session) {
            return;
        }
        if !self.plan.builds {
            return;
        }
        let begun = |line: &Line| line.trains.len() < line.fleet.trains.min(line.most).min(2);
        if self.lines.iter().any(begun) {
            return;
        }
        self.look_over(&session.world);
        // What soon pays back goes before another line.
        if self.mend(session, SOON) || self.open(session) {
            return;
        }
        self.mend(session, HORIZON);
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
            if *turned < TURNED {
                *turned += 1;
                if session.apply(Command::TurnBack(id)).is_ok() {
                    break;
                }
                continue;
            }
            if *turned >= TURNED && session.apply(Command::SellTrain(id)).is_ok() {
                self.part_with(id);
                break;
            }
        }
    }

    /// A train is sold because its line has no room for it: no other is bought in its place.
    pub fn part_with(&mut self, id: TrainId) {
        for line in &mut self.lines {
            if line.trains.contains(&id) {
                line.trains.retain(|other| *other != id);
                line.most = line.trains.len().max(1);
                line.bears = line.most;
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
            // People who find a train in their train's way pay less than it costs.
            let most = if line.cargo == Cargo::Passengers && !line.is_double {
                line.fleet.trains
            } else {
                line.most
            };
            let is_due = count < line.fleet.trains.min(2) || is_piling || line.hurries;
            let is_wanted = count < most && is_due;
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

    /// Builds the next line, if there is one the money is there for.
    fn open(&mut self, session: &mut Session) -> bool {
        if session.world.cash < RESERVE {
            return false;
        }
        let ways = self
            .ways
            .get_or_insert_with(|| Arc::new(survey_ways(session, self.plan.styles)));
        if !self.knows_charter {
            self.knows_charter = true;
            let missing = asked_ways(session, self.plan.styles, ways);
            Arc::make_mut(ways).extend(missing);
        }
        let ways = Arc::clone(ways);
        // What there is to build changes with the month, and with every line.
        let now = (session.world.tick / MONTH, self.lines.len(), ways.len());
        if self.looked == Some(now) {
            return false;
        }
        let offers = self.weigh(&session.world, &ways);
        let Some(offer) = self.next(&session.world, &offers) else {
            self.looked = Some(now);
            return false;
        };
        let offer = offer.clone();
        // Track laid since may be in the way: then another line is looked for.
        let mut trial = session.clone();
        let mut opened = open_way(&mut trial, &offer.way);
        let mut way = offer.way.clone();
        if opened.is_none() {
            trial = session.clone();
            if let Some(other) = survey_way(session, way.from, way.to, &self.plan.styles[way.style])
            {
                opened = open_way(&mut trial, &other);
                way = other;
            }
        }
        if let Some(opened) = opened
            && trial.world.cash >= RESERVE - PURSE
        {
            *session = trial;
            let mut line = line(&way, offer, opened);
            line.style = self.plan.styles[way.style].name;
            self.works.push(Work {
                month: session.world.tick / MONTH,
                line: self.lines.len(),
                what: None,
                price: way.price,
            });
            self.lines.push(line);
            return true;
        }
        // Nothing comes of it: it is not asked for again.
        let is_other = |other: &&Way| (other.from, other.to) != (way.from, way.to);
        self.ways = Some(Arc::new(ways.iter().filter(is_other).cloned().collect()));
        false
    }

    /// The part of the people of two towns that is left for a line between them where others call.
    fn part(&self, way: &Way, cargo: Cargo) -> f64 {
        if cargo != Cargo::Passengers {
            return 1.0;
        }
        let calls = |end: usize| {
            let lines = self.lines.iter().filter(|line| line.cargo == cargo);
            lines
                .filter(|line| [line.from, line.to].contains(&end))
                .count()
        };
        let part = |end| 1.0 / (1 + calls(end)) as f64;
        (part(way.from) + part(way.to)) / 2.0
    }

    /// The line to build now: the first of those, up to three one after the other, with which the
    /// target is met soonest. `None` if there is money to be saved for it first, or if nothing is
    /// worth building.
    fn next<'a>(&self, world: &World, offers: &'a [Offer]) -> Option<&'a Offer> {
        let aim = Aim::of(world);
        // As long as no line leads to the charter, those that bring money do.
        let livelihood = Aim::Profit(LIVELIHOOD);
        self.soonest(world, offers, aim)
            .unwrap_or_else(|| self.soonest(world, offers, livelihood).flatten())
    }

    /// The first of the lines with which `aim` is met soonest, if one is to be built now. `None` if
    /// none of them ever leads there.
    fn soonest<'a>(
        &self,
        world: &World,
        offers: &'a [Offer],
        aim: Aim,
    ) -> Option<Option<&'a Offer>> {
        let now = Outlook {
            month: 0.0,
            cash: world.cash as f64,
            profit: world.profit() as f64,
            income: brings(world).max(0.0),
            done: world.standing().done,
            counted: world.standing().pace.max(0.0),
        };
        let looked_at = self.look_at(world, offers);
        // What the lines there are could still become.
        let later: Vec<Doubled> = match aim {
            Aim::Profit(_) => Vec::new(),
            _ if !self.plan.mends.contains(&Remedy::Second) => Vec::new(),
            _ => self.lines.iter().filter_map(|l| l.doubled(world)).collect(),
        };
        // Also where the target seems out of reach: the reckoning is no better than a guess.
        let idle = now.met_doubling(later.iter().copied(), aim);
        let mut best = (idle, None);
        let mut open = vec![(now, Vec::<&'a Offer>::new())];
        while let Some((outlook, chosen)) = open.pop() {
            for offer in &looked_at {
                let Some(mut after) = outlook.until(offer.way.price as f64 + RESERVE as f64) else {
                    continue;
                };
                if !self.is_open(world, offer, &chosen) {
                    continue;
                }
                let is_shared = chosen.iter().any(|other| shares(other, offer));
                after.build(offer, if is_shared { 0.55 } else { 1.0 });
                let doubles = chosen
                    .iter()
                    .chain([offer])
                    .filter_map(|offer| offer.doubled);
                let met = after.met_doubling(doubles.chain(later.iter().copied()), aim);
                let mut chosen = chosen.clone();
                chosen.push(offer);
                if met < best.0 - 0.01 {
                    let is_paid = chosen[0].way.price + RESERVE <= world.cash;
                    best = (met, is_paid.then_some(chosen[0]));
                }
                if chosen.len() < 3 && after.month < best.0 {
                    open.push((after, chosen));
                }
            }
        }
        best.0.is_finite().then_some(best.1)
    }

    /// The offers worth a closer look: every way of the lines that are the best for their price, or
    /// the best of all, of those that can begin now and of those that wait for another.
    fn look_at<'a>(&self, world: &World, offers: &'a [Offer]) -> Vec<&'a Offer> {
        let line = |offer: &Offer| (offer.way.from, offer.way.to, offer.cargo);
        let brings = |offer: &Offer| offer.fleet.worth() as f64;
        let ratio = |offer: &Offer| brings(offer) / offer.price() as f64;
        let mut lines = Vec::new();
        for (is_open, count, rank) in [
            (true, 7, &ratio as &dyn Fn(&Offer) -> f64),
            (true, 4, &brings),
            (false, 4, &ratio),
        ] {
            let mut ranked: Vec<&Offer> = offers
                .iter()
                .filter(|o| brings(o) > 0.0 && self.is_open(world, o, &[]) == is_open)
                .collect();
            ranked.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
            let mut found = Vec::new();
            for offer in ranked {
                if !found.contains(&line(offer)) {
                    found.push(line(offer));
                }
            }
            lines.extend(found.into_iter().take(count));
        }
        // A way that costs more and brings less than another of the same line is no choice.
        let gain = |offer: &Offer| offer.doubled.map_or(0, |doubled| doubled.gain);
        let counted = |offer: &Offer| {
            let later = offer.doubled.map_or(0.0, |doubled| doubled.counted);
            [offer.fleet.counted, later]
        };
        let is_worse = |one: &Offer, other: &Offer| {
            line(one) == line(other)
                && other.price() <= one.price()
                && other.fleet.monthly >= one.fleet.monthly
                && gain(other) >= gain(one)
                && counted(other) >= counted(one)
        };
        let mut looked_at: Vec<&Offer> = Vec::new();
        for offer in offers.iter().filter(|o| lines.contains(&line(o))) {
            if !looked_at.iter().any(|other| is_worse(offer, other)) {
                looked_at.retain(|other| !is_worse(other, offer));
                looked_at.push(offer);
            }
        }
        looked_at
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
                    supply: monthly(world, &way.serves, cargo, site) * self.part(way, cargo),
                    distance: way.distance,
                    most: way.most(),
                    loops: way.most() - 1,
                    crowds: true,
                    is_double: false,
                    grows: may_grow(site),
                    prize: prize(world, &way.serves, cargo),
                };
                let Some(fleet) = fit(&way.course, trade, &self.plan, 0) else {
                    continue;
                };
                let price = (way.price + fleet.each() * fleet.trains as Money) as f64;
                let worth = fleet.monthly.max(1) as f64;
                let doubled = self
                    .plan
                    .mends
                    .contains(&Remedy::Second)
                    .then(|| doubled(way, trade, &fleet));
                offers.push((
                    [price, worth],
                    Offer {
                        way: way.clone(),
                        cargo,
                        doubled: doubled.flatten(),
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

    /// Asks from time to time what can be done about each of its lines that has its trains.
    fn look_over(&mut self, world: &World) {
        let month = world.tick / MONTH;
        for (index, line) in self.lines.iter_mut().enumerate() {
            let is_full = line.trains.len() >= line.fleet.trains.min(line.most).max(1);
            if !is_full || line.is_ordered || month < line.looked + LOOKS_AGAIN {
                continue;
            }
            line.looked = month;
            let asks_all = month >= line.searched + BETTERS;
            if asks_all {
                line.searched = month;
            }
            let [from, to] = line.stops.map(|stop| stop.station);
            // A cut-off takes long to find, and one that was no good is none soon after.
            let is_asked = |remedy: Remedy| remedy != Remedy::CutOff || asks_all;
            self.found
                .retain(|found| found.line != index || !is_asked(found.remedy));
            for remedy in self.plan.mends.iter().copied().filter(|r| is_asked(*r)) {
                let way = at_once(world.look_for_remedy(from, to, remedy, &self.plan));
                // What locked on this track before would lock again.
                let bears = |way: &Proposal| {
                    let trains = way.gain.as_ref().map_or(0, |gain| gain.then.trains);
                    remedy != Remedy::Trains || trains <= line.bears
                };
                self.found.extend(way.ok().filter(bears).map(|way| Mending {
                    line: index,
                    remedy,
                    way,
                    is_tried: false,
                }));
            }
        }
    }

    /// Does the best there is to do about one of its lines, if that pays back in so many months and
    /// in the time left. True also while it saves for it.
    fn mend(&mut self, session: &mut Session, within: f64) -> bool {
        let world = &session.world;
        let months = months_left(world).min(within);
        let price = |found: &Mending| {
            let train = found.way.gain.as_ref().map_or(0, |gain| gain.then.each());
            found.way.price + train + PURSE
        };
        let near = world.cash as f64 + SAVES * brings(world);
        if self.plan.tries {
            self.try_out(world, |found| price(found) as f64 <= near);
        }
        let best = self
            .found
            .iter()
            .enumerate()
            .filter(|(_, found)| price(found) as f64 <= near)
            .filter_map(|(index, found)| Some((found.worth(months)?, index)))
            .filter(|(worth, _)| *worth > 0.0)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, index)) = best else {
            return false;
        };
        if price(&self.found[index]) > world.cash {
            return true;
        }
        let found = self.found.remove(index);
        self.take(session, &found)
    }

    /// Tries on paper what it has only reckoned until now, as far as `is_near`.
    fn try_out(&mut self, world: &World, is_near: impl Fn(&Mending) -> bool) {
        let is_new = |found: &Mending| !found.is_tried && is_near(found);
        if !self.found.iter().any(is_new) {
            return;
        }
        // It is only asked for the mean, not for what other lines would change.
        let left = at_once(trial::leave_line(world, &[]));
        for found in std::mem::take(&mut self.found) {
            if !is_new(&found) {
                self.found.push(found);
                continue;
            }
            let [from, to] = self.lines[found.line].stops.map(|stop| stop.station);
            let Some(line) = Running::between(world, from, to, &self.plan) else {
                continue;
            };
            // What cannot be done any more is forgotten.
            let tried = at_once(line.try_out(found.way, &left));
            self.found.extend(tried.ok().map(|way| Mending {
                way,
                is_tried: true,
                ..found
            }));
        }
    }

    /// Has it done.
    fn take(&mut self, session: &mut Session, found: &Mending) -> bool {
        let Some(gain) = &found.way.gain else {
            return false;
        };
        let before = session.world.cash;
        if found.way.lay(session).is_err() {
            return false;
        }
        // What else was thought of for this line was for the line as it was.
        self.found.retain(|other| other.line != found.line);
        let line = &mut self.lines[found.line];
        line.is_ordered = !session.world.orders.is_empty();
        line.is_double = gain.is_double;
        line.loops = gain.loops;
        if found.remedy != Remedy::Trains {
            line.bears = usize::MAX;
        }
        line.most = gain.then.trains.max(line.trains.len());
        line.fleet = gain.then.clone();
        line.hurries = found.is_tried;
        line.mended += 1;
        self.works.push(Work {
            month: session.world.tick / MONTH,
            line: found.line,
            what: Some(found.remedy),
            price: before - session.world.cash,
        });
        for train in &line.trains {
            let (engine, wagons) = (line.fleet.engine, line.fleet.wagons.clone());
            let is_other = session.world.trains[train].make() != (engine, wagons.as_slice());
            if is_other && session.world.cash > line.fleet.each() + PURSE {
                // It only fails for want of money.
                let _ = session.apply(Command::Refit {
                    train: *train,
                    engine,
                    wagons,
                });
            }
        }
        true
    }

    /// Does one thing about one of its lines whether or not that pays, if it can be done. Returns
    /// what it reckons to have of it after so many months, in pounds.
    pub fn better_by(
        &mut self,
        session: &mut Session,
        line: usize,
        remedy: Remedy,
        months: f64,
    ) -> Option<f64> {
        let [from, to] = self.lines[line].stops.map(|stop| stop.station);
        let plan = self.plan;
        let way = at_once(session.world.look_for_remedy(from, to, remedy, &plan));
        let found = Mending {
            line,
            remedy,
            way: way.ok()?,
            is_tried: false,
        };
        let worth = found.worth(months)?;
        self.take(session, &found).then_some(worth / POUND as f64)
    }

    /// Whether there is something to carry on an offered line: an industry has one line for each
    /// cargo, and what it makes of deliveries waits for the line that brings them.
    /// `first` are lines that are to be built before it.
    fn is_open(&self, world: &World, offer: &Offer, first: &[&Offer]) -> bool {
        let (from, to) = (offer.way.from, offer.way.to);
        let built = self
            .lines
            .iter()
            .map(|line| (line.from, line.to, line.cargo));
        let first = first.iter().map(|o| (o.way.from, o.way.to, o.cargo));
        let lines: Vec<(usize, usize, Cargo)> = built.chain(first).collect();
        if lines.iter().any(|line| (line.0, line.1) == (from, to)) {
            return false;
        }
        let site = &world.sites[from];
        if site.kind == SiteKind::Town {
            return true;
        }
        let is_taken = |line: &(usize, usize, Cargo)| line.0 == from && line.2 == offer.cargo;
        let feeds = |line: &(usize, usize, Cargo)| {
            let recipe = site.kind.recipe();
            line.1 == from && recipe.is_some_and(|recipe| recipe.from == line.2)
        };
        !lines.iter().any(is_taken) && (site.makes().is_some() || lines.iter().any(feeds))
    }
}

/// What the scripted player plays for.
#[derive(Clone, Copy, Debug)]
enum Aim {
    /// Pounds of profit in all.
    Profit(f64),
    /// Units that count for the charter.
    Units(f64),
}

impl Aim {
    fn of(world: &World) -> Self {
        let asked = world.standing().asked;
        match world.scenario.charter {
            Charter::Dividend { .. } => Self::Profit(asked * AMBITION),
            Charter::Feed { .. } | Charter::Join { .. } => Self::Units(asked),
        }
    }
}

/// What the company can look forward to.
#[derive(Clone, Copy)]
struct Outlook {
    /// Months from now.
    month: f64,
    cash: f64,
    profit: f64,
    income: f64,
    /// What is done of the charter, and what a month adds.
    done: f64,
    counted: f64,
}

impl Outlook {
    fn pass(&mut self, months: f64) {
        self.month += months;
        self.cash += self.income * months;
        self.profit += self.income * months;
        self.done += self.counted * months;
    }

    /// When there is so much money, if that comes.
    fn until(mut self, money: f64) -> Option<Self> {
        if self.cash < money {
            if self.income <= 0.0 {
                return None;
            }
            self.pass((money - self.cash) / self.income);
        }
        Some(self)
    }

    /// Builds a line that brings `share` of what is reckoned.
    fn build(&mut self, offer: &Offer, share: f64) {
        self.cash -= offer.price() as f64;
        let brings = offer.fleet.monthly as f64 * share;
        // Its trains come one by one.
        self.profit -= brings * STARTING;
        self.income += brings;
        self.done -= offer.fleet.counted * share * STARTING;
        self.counted += offer.fleet.counted * share;
    }

    /// The month `aim` is met if lines are doubled on the way, as far as that helps.
    fn met_doubling(self, doubles: impl Iterator<Item = Doubled>, aim: Aim) -> f64 {
        let mut doubles: Vec<Doubled> = doubles.collect();
        doubles.sort_by_key(|doubled| doubled.price / doubled.gain.max(1));
        let mut at = self;
        let mut best = self.met(aim);
        for Doubled {
            price,
            gain,
            counted,
        } in doubles
        {
            let Some(mut after) = at.until((price + PURSE) as f64) else {
                continue;
            };
            after.cash -= price as f64;
            after.profit -= gain as f64 * STARTING;
            after.income += gain as f64;
            after.done -= counted * STARTING;
            after.counted += counted;
            let met = after.met(aim);
            if met < best {
                (at, best) = (after, met);
            }
        }
        best
    }

    /// The month `aim` is met.
    fn met(&self, aim: Aim) -> f64 {
        let (left, a_month) = match aim {
            Aim::Profit(pounds) => (pounds * POUND as f64 - self.profit, self.income),
            Aim::Units(units) => (units - self.done, self.counted),
        };
        if left <= 0.0 {
            return self.month;
        }
        if a_month <= 0.0 {
            return f64::INFINITY;
        }
        self.month + left / a_month
    }
}

/// The ways for the company's charter that are not among `known`, which leaves out most pairs of
/// places.
fn asked_ways(session: &Session, styles: &[Style], known: &[Way]) -> Vec<Way> {
    let world = &session.world;
    let mut found = Vec::new();
    for [from, to] in world.scenario.charter.lines(&world.sites) {
        let is_same = |way: &Way| [[from, to], [to, from]].contains(&[way.from, way.to]);
        if known.iter().any(is_same) {
            continue;
        }
        for (index, style) in styles.iter().enumerate() {
            found.extend(survey_way(session, from, to, style).map(|way| Way {
                style: index,
                ..way
            }));
        }
    }
    found
}

/// What doubling a way brings that is served by `fleet` until then.
fn doubled(way: &Way, trade: Trade, fleet: &Fleet) -> Option<Doubled> {
    doubling(&way.course, way.price, way.most(), trade, fleet)
}

/// The same for a line of a price that takes `most` trains while it is single.
fn doubling(
    course: &Course,
    price: Money,
    most: usize,
    trade: Trade,
    fleet: &Fleet,
) -> Option<Doubled> {
    if most < 2 {
        return None;
    }
    let trade = Trade {
        is_double: true,
        ..trade
    };
    let blocks = (2.0 * trade.distance / SIGHT) as usize;
    let track = (price as f64 * SECOND) as Money;
    let more = (most..=(most + MORE).min(blocks)).filter_map(|trains| {
        let then = reckon(course, trade, fleet.engine, &fleet.wagons, trains)?;
        let trains = trains.saturating_sub(fleet.trains) as Money;
        let gain = then.worth() - fleet.worth();
        let doubled = Doubled {
            price: track + trains * fleet.each(),
            gain: then.monthly - fleet.monthly,
            counted: then.counted - fleet.counted,
        };
        (gain > 0).then_some((gain, doubled))
    });
    let best = more.max_by_key(|(gain, doubled)| gain * HORIZON as Money - doubled.price);
    best.map(|(_, doubled)| doubled)
}

/// Whether two lines have a town in common, which shares its people out between them.
fn shares(one: &Offer, other: &Offer) -> bool {
    let is_people = |offer: &Offer| offer.cargo == Cargo::Passengers;
    let ends = [other.way.from, other.way.to];
    is_people(one)
        && is_people(other)
        && [one.way.from, one.way.to]
            .iter()
            .any(|end| ends.contains(end))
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
            loops: self.loops,
            crowds: true,
            is_double,
            grows: may_grow(&world.sites[self.from]),
            prize: prize(world, &serves, self.cargo),
        }
    }

    /// What a second track would still bring.
    fn doubled(&self, world: &World) -> Option<Doubled> {
        if self.is_double || self.is_ordered {
            return None;
        }
        let course = world.course(self.stops[0].station, self.stops[1].station)?;
        let trade = self.trade(world, self.most, false);
        doubling(&course, self.price, self.most, trade, &self.fleet)
    }
}

/// The trains that suit a line best along `course` between two stations that serve what `serves`
/// says, what they carry, and whether they carry it from the second to the first. `None` if there is
/// nothing to carry.
pub(crate) fn suited(
    world: &World,
    course: &Course,
    serves: &[Vec<(usize, f64)>; 2],
    distance: f64,
    most: usize,
) -> Option<(Cargo, bool, Fleet)> {
    let mut best: Option<(Cargo, bool, Fleet)> = None;
    for is_back in [false, true] {
        let [from, to] = if is_back { [1, 0] } else { [0, 1] };
        let course = if is_back {
            course.reversed()
        } else {
            course.clone()
        };
        for (site, _) in &serves[from] {
            let site = &world.sites[*site];
            for cargo in Cargo::ALL {
                let mut takers = serves[to].iter();
                let is_taken = takers.any(|(other, _)| world.sites[*other].accepts(cargo));
                if !site.offers(cargo) || !is_taken || (is_back && cargo == Cargo::Passengers) {
                    continue;
                }
                let trade = Trade {
                    cargo,
                    supply: monthly(world, serves, cargo, site),
                    distance,
                    most,
                    loops: most - 1,
                    crowds: true,
                    is_double: false,
                    grows: may_grow(site),
                    prize: Prize::default(),
                };
                let fleet = fit(&course, trade, &Plan::ALLROUND, 0);
                if let Some(fleet) = fleet
                    && best
                        .as_ref()
                        .is_none_or(|(.., least)| fleet.monthly > least.monthly)
                {
                    best = Some((cargo, is_back, fleet));
                }
            }
        }
    }
    best
}

/// What a line does for the company's charter.
#[derive(Clone, Debug)]
pub enum Aid {
    /// These trains would carry what counts for it.
    Carries(Fleet),
    /// It joins the right towns, but no train makes more than so many kilometres an hour on it.
    TooSlow(f64),
}

/// What a line along `course` between two stations that serve what `serves` says does for the
/// company's charter. `None` if nothing.
pub(crate) fn aid(
    world: &World,
    course: &Course,
    serves: &[Vec<(usize, f64)>; 2],
    distance: f64,
    most: usize,
) -> Option<Aid> {
    for is_back in [false, true] {
        let [from, to] = if is_back { [1, 0] } else { [0, 1] };
        let serves = [serves[from].clone(), serves[to].clone()];
        let course = if is_back {
            course.reversed()
        } else {
            course.clone()
        };
        for cargo in Cargo::ALL {
            let offers = |(site, _): &(usize, f64)| world.sites[*site].offers(cargo);
            let takes = |(site, _): &(usize, f64)| world.sites[*site].accepts(cargo);
            let Some((source, _)) = serves[0].iter().find(|place| offers(place)) else {
                continue;
            };
            if !serves[1].iter().any(takes) || (is_back && cargo == Cargo::Passengers) {
                continue;
            }
            let site = &world.sites[*source];
            let trade = Trade {
                cargo,
                supply: monthly(world, &serves, cargo, site),
                distance,
                most,
                loops: most - 1,
                crowds: true,
                is_double: false,
                grows: may_grow(site),
                prize: prize(world, &serves, cargo),
            };
            let fleet = fit(&course, trade, &Plan::ALLROUND, 0);
            if trade.prize.counts {
                if let Some(fleet) = fleet.filter(|fleet| fleet.counted > 0.0) {
                    return Some(Aid::Carries(fleet));
                }
                return Some(Aid::TooSlow(fastest(&course, distance)));
            }
        }
    }
    None
}

/// The kilometres an hour as the crow flies that a short train of people makes on a line at best.
pub(crate) fn fastest(course: &Course, distance: f64) -> f64 {
    let runs = Engine::ALL.into_iter().map(|engine| {
        let people = Cargo::Passengers;
        let journey = course.journey(engine, &[people.wagon(); 3], people, distance);
        speed(distance, journey.there.seconds.max(journey.back.seconds))
    });
    runs.fold(0.0, f64::max)
}

/// The units of `cargo` a month that the best trains carry on a way at `speed` kilometres an hour or
/// more: while it is a single line, and once it is double.
pub(crate) fn carriers(world: &World, way: &Way, cargo: Cargo, speed: f64) -> Option<[f64; 2]> {
    let site = &world.sites[way.from];
    let carried = |is_double: bool| {
        let trade = Trade {
            cargo,
            supply: monthly(world, &way.serves, cargo, site),
            distance: way.distance,
            // As the terms of charters always were drawn, so that they ask for no less than before.
            most: if is_double { MORE } else { 0 } + if way.most() > 1 { 3 } else { 1 },
            loops: way.most() - 1,
            crowds: false,
            is_double,
            grows: may_grow(site),
            prize: Prize {
                counts: true,
                each: 1_000.0,
                speed,
            },
        };
        fit(&way.course, trade, &Plan::ALLROUND, 0).map(|fleet| fleet.counted)
    };
    Some([carried(false)?, carried(true)?])
}

/// What the railway earned in a month of late.
fn brings(world: &World) -> f64 {
    let months = &world.months[..world.months.len().min(6)];
    let earned: Money = months.iter().map(|month| month.earned - month.spent).sum();
    earned as f64 / months.len().max(1) as f64
}

/// The months a map has left.
fn months_left(world: &World) -> f64 {
    world.months_left() as f64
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
                    fleet.worth() as f64 * HORIZON - (fleet.each() * trains as Money) as f64;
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
    let is_both = trade.cargo == Cargo::Passengers;
    let length = length_of(wagons.len());
    let full = mass_of(engine, wagons, Some(trade.cargo));
    let back = mass_of(engine, wagons, is_both.then_some(trade.cargo));
    let gets_up = course.is_climbed(engine, full, length)
        && course.reversed().is_climbed(engine, back, length);
    if !gets_up {
        return None;
    }
    let fleet = reckon_running(course, trade, engine, wagons, trains);
    let Journey { there, back, .. } = &fleet.journey;
    (there.slowest.min(back.slowest) >= SLOWEST).then_some(fleet)
}

/// The same for trains that do run there, however slowly.
fn reckon_running(
    course: &Course,
    trade: Trade,
    engine: Engine,
    wagons: &[Wagon],
    trains: usize,
) -> Fleet {
    let journey = course.journey(engine, wagons, trade.cargo, trade.distance);
    let is_both = trade.cargo == Cargo::Passengers;
    let ways = if is_both { 2.0 } else { 1.0 };
    let units = f64::from(Wagon::CAPACITY) * wagons.len() as f64;
    let run = journey.there.seconds + journey.back.seconds;
    // On two tracks they queue at the stations instead.
    let shared = if trade.is_double {
        let alone = run + TURNING + ways * units * LOADING;
        1.0 + (trains as f64 * HEADWAY - alone).max(0.0) / run
    } else {
        let with = |trains: usize| 1.0 + SHARED * (trains as f64 - 1.0) / (trade.loops + 1) as f64;
        let room = room_for(trade.loops);
        if trade.crowds && trains > room {
            // More trains carry no more: they only wait longer.
            let standing = TURNING + ways * units * LOADING;
            let least = run * with(room) + standing;
            (least * trains as f64 / room as f64 - standing) / run
        } else {
            with(trains)
        }
    };
    let standing = TURNING + ways * units * LOADING;
    let round = run * shared + standing;
    // Three on a single line run in a bunch: the second one finds few people left.
    let is_bunched = trade.cargo == Cargo::Passengers && !trade.is_double && trains > 2;
    let seen = if is_bunched { BUNCHED } else { 1.0 };
    let rounds = MONTH_SECONDS * trains as f64 * seen / round;
    // Some of what waits is lost before the next train comes, though not while one stands there.
    let lost = 0.4 * trade.cargo.spoils() / rounds;
    let kept = (1.0 - libm::exp(-lost)) / lost;
    // The place answers to how much of it is fetched, month by month.
    let (mut supply, mut carried) = (trade.supply, 0.0);
    for _ in 0..HORIZON as usize {
        let fetched = (supply * kept).min(rounds * ways * units);
        carried += fetched / HORIZON;
        if let Some(most) = trade.grows {
            supply *= 1.0 + answer(fetched / supply);
            supply = supply.min(trade.supply * most);
        }
    }
    // Who waits at a loop comes late, and people pay for that.
    let load = Wagon::CAPACITY * wagons.len() as u32;
    let paid = |run: Run| {
        trade
            .cargo
            .payment(load, trade.distance, run.seconds * shared) as f64
    };
    let mut each = paid(journey.there);
    if ways > 1.0 {
        each = (each + paid(journey.back)) / 2.0;
    }
    let earned = each * carried / units;
    let steam = (journey.there.steam + journey.back.steam) as f64 * rounds;
    let upkeep = engine.upkeep() as f64 * trains as f64;
    let slowest = if is_both {
        journey.there.seconds.max(journey.back.seconds)
    } else {
        journey.there.seconds
    };
    let made = speed(trade.distance, slowest * shared);
    // Of two that meet on a single line one runs through while the other waits.
    let is_shared = trains > 1 && !trade.is_double;
    let quick = if trade.prize.speed <= made && !is_shared || trade.prize.speed == 0.0 {
        1.0
    } else if trade.prize.speed <= made * shared && is_shared {
        0.5
    } else {
        0.0
    };
    Fleet {
        engine,
        wagons: wagons.to_vec(),
        trains,
        monthly: (earned - steam - upkeep) as Money,
        carried,
        counted: if trade.prize.counts {
            carried * quick
        } else {
            0.0
        },
        room: rounds * ways * units,
        prize: trade.prize.each * carried * quick,
        journey,
        speed: made,
    }
}

fn line(way: &Way, offer: Offer, opened: Opened) -> Line {
    let stations: [StationId; 2] = opened.stations.into();
    Line {
        price: way.price,
        style: "",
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
        loops: usize::from(opened.passing),
        places: opened.places,
        is_double: false,
        is_ordered: false,
        looked: 0,
        searched: 0,
        mended: 0,
        bears: usize::MAX,
        hurries: false,
    }
}

/// How many times as much a place can still come to send: what comes from the ground or from people
/// answers to how it is served.
fn may_grow(site: &Site) -> Option<f64> {
    site.makes().map(|_| MOST / site.service.custom)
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
