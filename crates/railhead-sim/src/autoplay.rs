//! A scripted player. It only gives [`Command`]s, so what it reaches a person can reach: the
//! tests play whole scenarios with it, and the client stages its pictures with it.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use glam::DVec2;

use crate::cargo::{Cargo, Wagon};
use crate::command::{Anchor, Command, StationSite};
use crate::crossing::Crossing;
use crate::double::SPACING;
use crate::geometry::{Path, perp, turned};
use crate::places::SiteKind;
use crate::replay::Session;
use crate::signal::SignalKind;
use crate::survey::{Ends, MAX_GRADIENT, MIN_RADIUS, Money, POUND, Refusal, survey};
use crate::track::{NodeId, SegmentId, Spot, StationId, TrainId};
use crate::train::{Stop, Train, price_of};
use crate::world::{MONTH, ROOM, World};

/// How far one leg of a line goes, in metres, and how far it may turn, in radians.
const STRIDE: f64 = 200.0;
const TURNS: [f64; 7] = [0.0, 0.2, -0.2, 0.55, -0.55, 1.0, -1.0];
/// How far it goes at once where a bridge may be needed, and how far it then may turn.
const LEAPS: [f64; 3] = [320.0, 450.0, 620.0];
const LEAP_TURN: f64 = 0.2;
/// How far apart the scripted player puts signals.
const SIGHT: f64 = 300.0;
/// How full the station must be before a line is doubled, and how many more trains it then gets.
const PILED: f64 = 0.9;
const MORE: usize = 3;
/// How many places the search for a line looks at before it gives up.
const PATIENCE: usize = 2_500;

struct Reached {
    at: DVec2,
    direction: DVec2,
    height: f64,
    before: usize,
}

/// The points of an affordable line from the free side of `from` to the free side of `to`.
#[must_use]
pub fn find_line(world: &World, from: NodeId, to: NodeId, gradient: f64) -> Option<Vec<DVec2>> {
    let out = |id: NodeId| {
        let node = &world.network.nodes[&id];
        let ahead = node.branches.iter().all(|branch| !branch.ahead);
        (
            node.at,
            if ahead {
                node.direction
            } else {
                -node.direction
            },
            node.height,
        )
    };
    let (start, direction, height) = out(from);
    let (goal, goal_out, goal_height) = out(to);
    let clear = |path: &Path| {
        let steps = (path.length() / 20.0) as usize;
        (1..steps).all(|i| {
            let at = path.at(i as f64 * 20.0).0;
            world.sites.iter().all(|site| !site.blocks(at))
                && (at.distance(start) < 140.0
                    || at.distance(goal) < 140.0
                    || world.network.nearest(at, 15.0).is_none())
        })
    };
    let mut reached = vec![Reached {
        at: start,
        direction,
        height,
        before: 0,
    }];
    let mut seen = BTreeSet::new();
    let mut open = BinaryHeap::from([(Reverse(0u64), Reverse(0u64), 0usize)]);
    while let Some((_, Reverse(paid), index)) = open.pop() {
        let Reached {
            at,
            direction,
            height,
            ..
        } = reached[index];
        let key = |v: f64, size: f64| (v / size).floor() as i64;
        let turn = key(libm::atan2(direction.y, direction.x) + 4.0, 0.4);
        if !seen.insert((key(at.x, 60.0), key(at.y, 60.0), turn)) {
            continue;
        }
        if seen.len() > PATIENCE {
            return None;
        }
        if at.distance(goal) < 700.0
            && let Some(path) = Path::between(at, Some(direction), goal, Some(-goal_out))
        {
            let ends = Ends {
                start: Some(height),
                end: Some(goal_height),
            };
            if clear(&path) && survey(&world.land, path, gradient, ends).is_ok() {
                let mut points = Vec::new();
                let mut index = index;
                while index != 0 {
                    points.push(reached[index].at);
                    index = reached[index].before;
                }
                points.reverse();
                return Some(points);
            }
        }
        for angle in TURNS {
            let leaps: &[f64] = if angle.abs() <= LEAP_TURN {
                &LEAPS
            } else {
                &[]
            };
            // The usual stride, or the first longer one that gets across.
            let way = [&STRIDE].into_iter().chain(leaps).find_map(|stride| {
                let next = at + turned(direction, angle / 2.0) * *stride;
                let path = Path::between(at, Some(direction), next, None)?;
                if path.tightest_radius() < MIN_RADIUS * 1.2 || !clear(&path) {
                    return None;
                }
                let ends = Ends {
                    start: Some(height),
                    end: None,
                };
                let survey = survey(&world.land, path, gradient, ends).ok()?;
                Some((next, survey))
            });
            let Some((next, survey)) = way else { continue };
            let length = survey.path.length();
            let paid = paid + survey.price as u64;
            let left = (next.distance(goal) * 60.0 * POUND as f64) as u64;
            reached.push(Reached {
                at: next,
                direction: survey.path.at(length).1,
                height: survey.profile.height(length),
                before: index,
            });
            open.push((Reverse(paid + left), Reverse(paid), reached.len() - 1));
        }
    }
    None
}

/// Builds a station beside the site at `index`, its track pointing towards `towards`.
///
/// # Errors
///
/// The last refusal if no place around the site takes one.
pub fn build_station(
    session: &mut Session,
    index: usize,
    towards: DVec2,
) -> Result<StationId, Refusal> {
    let site = session.world.sites[index].at;
    let to = (towards - site).normalize_or(DVec2::X);
    let mut refusal = Refusal::NoTrackHere;
    for away in [130.0, 90.0, 180.0, 230.0, 270.0] {
        for around in [0.0, 0.7, -0.7, 1.4, -1.4, 2.2, -2.2, 3.1] {
            for turn in [0.0, 0.5, -0.5, 1.1, -1.1, 1.6] {
                let at = site + turned(to, around) * away;
                let direction = turned(to, turn);
                let heading = libm::atan2(direction.y, direction.x);
                let site = StationSite::Ground { at, heading };
                match session.apply(Command::BuildStation(site)) {
                    Ok(()) => {
                        let newest = session.world.stations.last_key_value();
                        return Ok(*newest.expect("a station was built").0);
                    }
                    Err(reason) => refusal = reason,
                }
            }
        }
    }
    Err(refusal)
}

/// The free ends of a station's track, the one nearest to `towards` first.
fn ways_out(world: &World, station: StationId, towards: DVec2) -> Vec<NodeId> {
    let segment = &world.network.segments[&world.stations[&station].platforms[0].segment];
    let mut ends = segment.nodes.to_vec();
    ends.retain(|id| world.network.nodes[id].branches.len() == 1);
    let off = |id: &NodeId| world.network.nodes[id].at.distance(towards);
    ends.sort_by(|a, b| off(a).total_cmp(&off(b)));
    ends
}

/// Lays a line between two stations and returns its segments, or `None` if there is no way.
pub fn connect(
    session: &mut Session,
    from: StationId,
    to: StationId,
    gradient: f64,
) -> Option<Vec<SegmentId>> {
    let world = &session.world;
    let places = [to, from].map(|id| world.stations[&id].at);
    let (starts, ends) = (
        ways_out(world, from, places[0]),
        ways_out(world, to, places[1]),
    );
    let (start, end, points) = starts
        .iter()
        .flat_map(|start| ends.iter().map(move |end| (*start, *end)))
        .find_map(|(start, end)| Some((start, end, find_line(world, start, end, gradient)?)))?;
    let mut at = Anchor::Node(start);
    let mut laid = Vec::new();
    for next in points
        .into_iter()
        .map(Anchor::Ground)
        .chain([Anchor::Node(end)])
    {
        session
            .apply(Command::LayTrack {
                from: at,
                to: next,
                gradient,
                crossing: Crossing::Level,
                double: false,
            })
            .ok()?;
        let (id, segment) = session.world.network.segments.last_key_value()?;
        laid.push(*id);
        at = Anchor::Node(segment.nodes[1]);
    }
    Some(laid)
}

/// Builds a passing loop as near to the middle of the line as the land lets it.
pub fn build_loop(session: &mut Session, line: &[SegmentId]) -> bool {
    let mut order: Vec<SegmentId> = line.to_vec();
    let middle = line.len() / 2;
    order.sort_by_key(|id| {
        line.iter()
            .position(|other| other == id)
            .map(|i| i.abs_diff(middle))
    });
    for segment in order {
        let Some(track) = session.world.network.segments.get(&segment) else {
            continue;
        };
        let at = Spot {
            segment,
            along: track.length() / 2.0,
        };
        for left in [true, false] {
            if session.apply(Command::BuildLoop { at, left }).is_ok() {
                return true;
            }
        }
    }
    false
}

/// Lays a second track beside the whole line, on the side where there is room, and signals for the
/// way trains run on each. `line` are places on the line.
///
/// # Errors
///
/// The last refusal, where nothing works.
pub fn double_line(session: &mut Session, line: &[DVec2]) -> Result<(), Refusal> {
    let mut refusal = Refusal::NoTrackHere;
    for place in line {
        let Some(at) = session.world.network.nearest(*place, 1.0) else {
            continue;
        };
        for left in [true, false] {
            let second = Command::LaySecond {
                at,
                left,
                reach: None,
            };
            match session.world.plan(&second) {
                Ok(_) => {
                    let mut trial = session.clone();
                    if trial.apply(second).is_ok() && signal_both(&mut trial, line) {
                        *session = trial;
                        return Ok(());
                    }
                }
                // A train will leave, and money will come.
                Err(reason @ (Refusal::TrainInTheWay | Refusal::TooExpensive { .. })) => {
                    return Err(reason);
                }
                Err(reason) => refusal = reason,
            }
        }
    }
    Err(refusal)
}

/// Places signals along both of two tracks, each for the way trains run there, where the most of
/// them lies between two crossovers. Beside a platform trains run both ways up to the crossover.
fn signal_both(session: &mut Session, line: &[DVec2]) -> bool {
    let network = &session.world.network;
    let run = |place: &DVec2| -> Option<f64> {
        let at = network.nearest(*place, 1.0)?;
        network.segments[&at.segment].running?;
        let legs = network.plain_track(at.segment, f64::INFINITY, true);
        Some(
            legs.iter()
                .map(|leg| network.segments[&leg.segment].length())
                .sum(),
        )
    };
    let lengths = line.iter().filter_map(|place| Some((*place, run(place)?)));
    let Some((place, _)) = lengths.max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return false;
    };
    let first = network.nearest(place, 1.0).expect("just found");
    let aside = perp(network.segments[&first.segment].path.at(first.along).1) * SPACING;
    let mut places = vec![place];
    places.extend([place + aside, place - aside]);
    let mut signalled = 0;
    for place in places {
        let network = &session.world.network;
        let Some(at) = network.nearest(place, 1.5) else {
            continue;
        };
        let Some(forward) = network.segments[&at.segment].running else {
            continue;
        };
        let signals = Command::PlaceSignal {
            at,
            forward,
            kind: SignalKind::Block,
            every: Some(SIGHT),
        };
        signalled += u32::from(session.apply(signals).is_ok());
    }
    signalled == 2
}

/// Buys a train at the first stop and sends it round the route.
///
/// # Errors
///
/// Why it cannot be bought or run.
pub fn add_train(
    session: &mut Session,
    wagons: &[Wagon],
    stops: &[Stop],
) -> Result<TrainId, Refusal> {
    let station = stops.first().ok_or(Refusal::ShortRoute)?.station;
    session.apply(Command::BuyTrain {
        station,
        wagons: wagons.to_vec(),
    })?;
    let train = *session
        .world
        .trains
        .last_key_value()
        .expect("a train was bought")
        .0;
    session.apply(Command::SetRoute {
        train,
        stops: stops.to_vec(),
    })?;
    Ok(train)
}

/// What a competent player does: surveys what could be connected, builds the line that pays back
/// soonest with a passing loop and two trains, adds a third when goods pile up, and puts the
/// profits into the next line: what an industry makes of deliveries once it has them, too. Where
/// goods still pile up it doubles the line and signals it for more trains, if that pays in time.
#[derive(Default)]
pub struct Manager {
    lines: Vec<Line>,
    /// The lines that could be built, the soonest paid back first, once surveyed.
    offers: Option<Vec<Offer>>,
    /// Leaves every line single, to compare.
    pub single: bool,
}

struct Offer {
    from: usize,
    to: usize,
    cargo: Cargo,
    price: Money,
}

struct Line {
    from: usize,
    to: usize,
    cargo: Cargo,
    stops: [Stop; 2],
    wagons: Vec<Wagon>,
    trains: Vec<TrainId>,
    /// How many can run without locking the line: one where there was no room for a loop.
    most: usize,
    /// Places along it.
    places: Vec<DVec2>,
    /// Whether it is double, or cannot be.
    doubled: bool,
}

impl Manager {
    /// Looks after the railway. Called every few seconds of the session.
    pub fn manage(&mut self, session: &mut Session) {
        let locked = |(id, train): (&TrainId, &Train)| train.locked.then_some(*id);
        for id in session
            .world
            .trains
            .iter()
            .filter_map(locked)
            .collect::<Vec<_>>()
        {
            // One that goes back lets the others by.
            if session.apply(Command::TurnBack(id)).is_ok() {
                break;
            }
        }
        let cash = session.world.cash;
        for line in &mut self.lines {
            let price = price_of(&line.wagons);
            let from = &session.world.stations[&line.stops[0].station];
            let piling = from.waiting.iter().any(|amount| *amount > 0.6 * ROOM);
            let wanted =
                line.trains.len() < 2.min(line.most) || (line.trains.len() < line.most && piling);
            if wanted && cash > price + 4_000 * POUND {
                let mut stops = line.stops;
                stops.rotate_left(line.trains.len() % 2);
                if let Ok(train) = add_train(session, &line.wagons, &stops) {
                    line.trains.push(train);
                    return;
                }
            }
        }
        if self
            .lines
            .iter()
            .any(|line| line.trains.len() < 2.min(line.most))
        {
            return;
        }
        let mut offers = self.offers.take().unwrap_or_else(|| survey_lines(session));
        let next = offers.iter().position(|offer| {
            // A line that earns now is worth more than a better one to save up for.
            cash >= offer.price + RESERVE && self.is_open(&session.world, offer)
        });
        if next.is_none() && !self.single {
            self.double(session);
        }
        if let Some(index) = next {
            let offer = offers.remove(index);
            // Track laid since may be in the way: a trial shows whether the line still fits.
            let mut trial = session.clone();
            if let Some(opened) = open_line(&mut trial, offer.from, offer.to)
                && trial.world.cash >= RESERVE - 4_000 * POUND
            {
                *session = trial;
                self.lines.push(line(&offer, opened));
            }
        }
        self.offers = Some(offers);
    }

    /// Doubles a line that has more to carry than its trains can, if that pays in the time left.
    fn double(&mut self, session: &mut Session) -> bool {
        let world = &session.world;
        let months = u64::from(world.scenario.years) * 12;
        let left = months.saturating_sub(world.tick / MONTH) as f64;
        for line in &mut self.lines {
            let from = &world.stations[&line.stops[0].station];
            let piling = from.waiting.iter().any(|amount| *amount > PILED * ROOM);
            // It takes a year to see what a line is good for.
            let known = |id: &TrainId| world.trains.get(id).filter(|t| t.months.len() >= 12);
            let trains: Vec<_> = line.trains.iter().filter_map(known).collect();
            if line.doubled || line.most < 3 || trains.len() < 3 || !piling {
                continue;
            }
            let monthly: f64 = trains
                .iter()
                .map(|train| train.total.profit() as f64 / train.months.len() as f64)
                .sum::<f64>()
                / trains.len() as f64;
            let mut trial = session.clone();
            match double_line(&mut trial, &line.places) {
                Ok(()) => {}
                Err(Refusal::TrainInTheWay | Refusal::TooExpensive { .. }) => continue,
                Err(_) => {
                    line.doubled = true;
                    continue;
                }
            }
            let price = world.cash - trial.world.cash + MORE as Money * price_of(&line.wagons);
            let gain = monthly * MORE as f64 * left;
            if gain > price as f64 && world.cash > price + 4_000 * POUND {
                line.doubled = true;
                line.most += MORE;
                *session = trial;
                return true;
            }
        }
        false
    }

    /// Whether there is something to carry on an offered line: an industry has one line for each
    /// cargo, and what it makes of deliveries waits for the line that brings them.
    fn is_open(&self, world: &World, offer: &Offer) -> bool {
        let site = &world.sites[offer.from];
        if site.kind == SiteKind::Town {
            return true;
        }
        let taken = |line: &Line| line.from == offer.from && line.cargo == offer.cargo;
        let feeds = |line: &Line| {
            let recipe = site.kind.recipe();
            line.to == offer.from && recipe.is_some_and(|recipe| recipe.from == line.cargo)
        };
        !self.lines.iter().any(taken) && (site.makes().is_some() || self.lines.iter().any(feeds))
    }
}

/// What is kept for the trains and the first months of a line.
const RESERVE: Money = 34_000 * POUND;

fn line(offer: &Offer, opened: Opened) -> Line {
    let stations = opened.stations;
    Line {
        from: offer.from,
        to: offer.to,
        cargo: offer.cargo,
        stops: [
            Stop {
                station: stations.0,
                full_load: offer.cargo != Cargo::Passengers,
            },
            Stop {
                station: stations.1,
                full_load: false,
            },
        ],
        wagons: vec![offer.cargo.wagon(); 6],
        trains: Vec::new(),
        most: if opened.passing { 3 } else { 1 },
        places: opened.places,
        doubled: false,
    }
}

/// Every line worth building between two sites, the soonest paid back first.
fn survey_lines(session: &Session) -> Vec<Offer> {
    let sites = &session.world.sites;
    let mut offers = Vec::new();
    for (from, site) in sites.iter().enumerate() {
        for (to, other) in sites.iter().enumerate() {
            let apart = site.at.distance(other.at);
            let twice = site.kind == SiteKind::Town && to < from;
            if to == from || twice || !(700.0..2600.0).contains(&apart) {
                continue;
            }
            for cargo in Cargo::ALL {
                if !site.offers(cargo) || !other.accepts(cargo) {
                    continue;
                }
                let mut trial = session.clone();
                trial.world.cash = 1_000_000 * POUND;
                let before = trial.world.cash;
                let Some(Opened { stations, .. }) = open_line(&mut trial, from, to) else {
                    continue;
                };
                let price = before - trial.world.cash;
                let units = monthly(&trial.world, stations, cargo, site.kind);
                let income = cargo.payment(1000, apart, 0.0) as f64 * units / 1000.0;
                let offer = Offer {
                    from,
                    to,
                    cargo,
                    price,
                };
                offers.push((price as f64 / income, offer));
            }
        }
    }
    offers.sort_by(|a, b| a.0.total_cmp(&b.0));
    offers.into_iter().map(|(_, offer)| offer).collect()
}

/// What there would be to carry in a month on a line between two new stations.
fn monthly(world: &World, stations: (StationId, StationId), cargo: Cargo, kind: SiteKind) -> f64 {
    if let Some(recipe) = kind.recipe() {
        let source = world.sites.iter().filter_map(crate::places::Site::makes);
        let source = source.filter(|(made, _)| *made == recipe.from);
        return source.map(|(_, amount)| amount * recipe.share).sum();
    }
    [stations.0, stations.1]
        .map(|id| world.trade(&world.stations[&id]).0[cargo.index()])
        .iter()
        .sum()
}

/// A line that was built.
pub struct Opened {
    pub stations: (StationId, StationId),
    /// Whether there was room for a passing loop.
    pub passing: bool,
    /// Places along it.
    pub places: Vec<DVec2>,
}

/// Builds two stations and a line between two sites, with a passing loop where there is room.
pub fn open_line(session: &mut Session, from: usize, to: usize) -> Option<Opened> {
    let [a, b] = [from, to].map(|index| session.world.sites[index].at);
    // A little aside, so that the line need not start by going round the site.
    let aside = perp((b - a).normalize_or(DVec2::X)) * 0.1 * a.distance(b);
    let first = build_station(session, from, b + aside).ok()?;
    let second = build_station(session, to, a + aside).ok()?;
    let line = [0.03, MAX_GRADIENT]
        .into_iter()
        .find_map(|gradient| connect(session, first, second, gradient))?;
    let middle = |id| {
        let track = &session.world.network.segments[id];
        track.path.at(track.length() / 2.0).0
    };
    let places = line.iter().map(middle).collect();
    let passing = build_loop(session, &line);
    Some(Opened {
        stations: (first, second),
        passing,
        places,
    })
}
