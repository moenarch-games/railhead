//! A scripted player. It only gives [`Command`]s, so what it reaches a person can reach: the
//! tests play whole scenarios with it, and the client stages its pictures with it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use glam::DVec2;

use crate::bridge::Bridge;
use crate::cargo::{Cargo, Wagon};
use crate::command::{Anchor, Command, Course, StationSite};
use crate::crossing::Crossing;
use crate::double::SPACING;
use crate::geometry::{Path, perp, turned};
use crate::places::SiteKind;
use crate::replay::Session;
use crate::signal::SignalKind;
use crate::survey::{CLIMB_WORTH, Ends, MAX_GRADIENT, MIN_RADIUS, Money, POUND, Refusal, survey};
use crate::track::{NodeId, Segment, SegmentId, Spot, StationId, TrainId};
use crate::train::{
    Stop, TICKS_PER_SECOND, Train, length_of, loaded, mass_of, pace, price_of, strain,
};
use crate::tunnel::Tunnel;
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
/// How much of its grip an engine may need on the steepest climb.
const STRAIN: f64 = 0.88;
/// How far apart a line's heights are looked at, the speed trains hardly exceed between two
/// curves, and the seconds a trip loses at stations and waiting for others.
const PACED: f64 = 10.0;
const USUAL: f64 = 13.0;
const TURNING: f64 = 140.0;
const MONTH_SECONDS: f64 = MONTH as f64 / TICKS_PER_SECOND as f64;
/// How often a train that is locked in is turned back before it is lifted off the line.
const TURNED: u32 = 3;
/// How many months it takes to see what a line is good for.
const KNOWN: usize = 6;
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
            // The usual stride, or the first longer one that gets across; and besides it one that
            // goes through a hill, if there is one.
            let leg = |stride: &f64| {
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
            };
            let way = [&STRIDE].into_iter().chain(leaps).find_map(leg);
            let is_hilly = way.as_ref().is_none_or(|(_, survey)| {
                survey.tunnels.is_empty() && survey.profile.steepest() > 0.6 * gradient
            });
            let through = leaps.iter().filter(|_| is_hilly).filter_map(leg);
            let through = through
                .into_iter()
                .find(|(_, survey)| !survey.tunnels.is_empty());
            for (next, survey) in way.into_iter().chain(through) {
                let length = survey.path.length();
                let paid = paid + survey.burden() as u64 * POUND as u64;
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
    lay(session, start, points, end, gradient)
}

/// Lays track from the end of one track to the end of another by way of `points`.
fn lay(
    session: &mut Session,
    start: NodeId,
    points: Vec<DVec2>,
    end: NodeId,
    gradient: f64,
) -> Option<Vec<SegmentId>> {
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
                course: Course::default(),
            })
            .ok()?;
        let (id, segment) = session.world.network.segments.last_key_value()?;
        laid.push(*id);
        at = Anchor::Node(segment.nodes[1]);
    }
    Some(laid)
}

/// How far to a side the lines bow that go straight for their end, and how long their pieces are.
const BOWS: [f64; 7] = [0.0, 0.08, -0.08, 0.17, -0.17, 0.3, -0.3];
const PIECES: [f64; 3] = [420.0, 550.0, 700.0];

/// Lays the best line between two stations: of the one that feels its way over the land, and of a
/// few that go straight for the other end, through the hills if need be, the one that is worth its
/// price and its climbs.
fn best_line(session: &mut Session, from: StationId, to: StationId) -> Option<Vec<SegmentId>> {
    let burden = |after: &Session, line: &[SegmentId]| {
        let network = &after.world.network;
        let climb: f64 = line
            .iter()
            .map(|id| network.segments[id].profile.climb())
            .sum();
        let price = (session.world.cash - after.world.cash) / POUND;
        price as f64 + CLIMB_WORTH * climb
    };
    let mut best: Option<(f64, Session, Vec<SegmentId>)> = None;
    let mut offer = |after: Session, line: Vec<SegmentId>| {
        let burden = burden(&after, &line);
        if best.as_ref().is_none_or(|(least, ..)| burden < *least) {
            best = Some((burden, after, line));
        }
    };
    for gradient in [0.03, MAX_GRADIENT] {
        let mut trial = session.clone();
        if let Some(line) = connect(&mut trial, from, to, gradient) {
            offer(trial, line);
            break;
        }
    }
    let world = &session.world;
    let places = [to, from].map(|id| world.stations[&id].at);
    let start = *ways_out(world, from, places[0]).first()?;
    let end = *ways_out(world, to, places[1]).first()?;
    let (a, b) = (world.network.nodes[&start].at, world.network.nodes[&end].at);
    for piece in PIECES {
        let count = (a.distance(b) / piece).ceil().max(2.0) as usize;
        for bow in BOWS {
            let points = (1..count).map(|index| {
                let share = index as f64 / count as f64;
                a.lerp(b, share) + perp(b - a) * bow * 4.0 * share * (1.0 - share)
            });
            let points: Vec<DVec2> = points.collect();
            for gradient in [0.03, MAX_GRADIENT] {
                let mut trial = session.clone();
                if let Some(line) = lay(&mut trial, start, points.clone(), end, gradient) {
                    offer(trial, line);
                }
            }
        }
    }
    let (_, after, line) = best?;
    *session = after;
    Some(line)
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
    loop_in(session, order)
}

/// Whether two tracks lead from the same place to the same place.
fn is_beside(one: &Segment, other: &Segment) -> bool {
    let [a, b] = other.nodes;
    one.nodes == [a, b] || one.nodes == [b, a]
}

/// Builds a passing loop on the first of `order` that takes one.
fn loop_in(session: &mut Session, order: Vec<SegmentId>) -> bool {
    for segment in order {
        let Some(track) = session.world.network.segments.get(&segment) else {
            continue;
        };
        // Beside a loop that is there another would help nobody.
        let mut others = session.world.network.segments.iter();
        if others.any(|(id, other)| *id != segment && is_beside(track, other)) {
            continue;
        }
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
    /// How often each train was turned back.
    turned: BTreeMap<TrainId, u32>,
    /// Leaves every line single, to compare.
    pub single: bool,
}

/// A line that could be built between two places.
#[derive(Clone, Debug)]
pub struct Offer {
    pub from: usize,
    pub to: usize,
    pub cargo: Cargo,
    pub price: Money,
    /// What a single line can earn there in a month.
    pub income: Money,
    /// Metres of track, how many of them in tunnels and on bridges, and what a train climbs there
    /// and back.
    pub length: f64,
    pub bored: f64,
    pub bridged: f64,
    pub climb: f64,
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
        let trains = session.world.trains.iter();
        let mut locked: Vec<TrainId> = trains
            .filter(|(_, train)| train.locked)
            .map(|(id, _)| *id)
            .collect();
        // One that goes back lets the others by. If the same ones lock again, one is lifted off.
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
                let wagons = fitting(&heights(&session.world, &opened), offer.cargo);
                self.lines.push(line(&offer, opened, wagons));
            }
        }
        self.offers = Some(offers);
    }

    /// Doubles a line that has more to carry than its trains can, if that pays in the time left.
    fn double(&mut self, session: &mut Session) -> bool {
        let world = &session.world;
        for line in &mut self.lines {
            if line.doubled || line.most < 3 || line.trains.len() < line.most {
                continue;
            }
            let Some((monthly, spare)) = worth_of_a_train(world, line) else {
                continue;
            };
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
            let gain = monthly * spare.min(MORE as f64) * months_left(world);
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

/// The months a map has left.
fn months_left(world: &World) -> f64 {
    let months = u64::from(world.scenario.years) * 12;
    months.saturating_sub(world.tick / MONTH) as f64
}

/// What a train of the line brings in a month, and how many more there is enough to carry for.
/// `None` until the line shows what it is good for, and where nothing piles up.
fn worth_of_a_train(world: &World, line: &Line) -> Option<(f64, f64)> {
    let from = &world.stations[&line.stops[0].station];
    if from.waiting.iter().all(|amount| *amount <= PILED * ROOM) {
        return None;
    }
    let known = |id: &TrainId| world.trains.get(id).filter(|t| t.months.len() >= KNOWN);
    let trains: Vec<_> = line.trains.iter().filter_map(known).collect();
    let count = trains.len() as f64;
    if trains.len() < 2 {
        return None;
    }
    let of = |what: &dyn Fn(&Train) -> f64| trains.iter().map(|t| what(t)).sum::<f64>() / count;
    let profit = of(&|train| train.total.profit() as f64 / train.months.len() as f64);
    let carried = of(&|train| {
        let (all, months) = crate::traffic::sum(&train.months, KNOWN);
        f64::from(all.carried) / months as f64
    });
    let stations = (line.stops[0].station, line.stops[1].station);
    let kind = world.sites[line.from].kind;
    let offered = monthly(world, stations, line.cargo, kind);
    Some((
        profit,
        offered / carried.max(1.0) - line.trains.len() as f64,
    ))
}

/// What is kept for the trains and the first months of a line.
const RESERVE: Money = 34_000 * POUND;

/// The heights of the rails every ten metres or so from the first to the second station.
fn heights(world: &World, opened: &Opened) -> Vec<f64> {
    let network = &world.network;
    let mut at = world.stations[&opened.stations.0].at;
    let mut heights = Vec::new();
    let near = |place: &DVec2| Some(network.nearest(*place, 1.0)?.segment);
    for segment in opened.places.iter().filter_map(near) {
        let track = &network.segments[&segment];
        let steps = (track.length() / PACED).ceil() as usize;
        let ends = [0.0, track.length()].map(|end| track.path.at(end).0);
        let is_back = ends[1].distance(at) < ends[0].distance(at);
        for i in 0..=steps {
            let share = i as f64 / steps as f64;
            let share = if is_back { 1.0 - share } else { share };
            heights.push(track.profile.height(track.length() * share));
        }
        at = ends[usize::from(!is_back)];
    }
    heights
}

/// The steepest slope a train as long as `wagons` make it meets on `heights`.
fn steepest(heights: &[f64], wagons: usize, both_ways: bool) -> f64 {
    let window = (length_of(wagons) / PACED) as usize;
    let rises = heights.windows(window + 1).map(|part| {
        let rise = part[window] - part[0];
        let rise = if both_ways { rise.abs() } else { rise };
        rise / (window as f64 * PACED)
    });
    rises.fold(0.0, f64::max)
}

/// As many wagons as an engine takes up the steepest part of a line without creeping.
fn fitting(heights: &[f64], cargo: Cargo) -> Vec<Wagon> {
    let wagons = |count: usize| vec![cargo.wagon(); count];
    let is_light = |count: &usize| {
        let slope = steepest(heights, *count, cargo == Cargo::Passengers);
        strain(mass_of(&wagons(*count), cargo), slope) < STRAIN
    };
    wagons((3..=6).rev().find(is_light).unwrap_or(3))
}

/// The seconds a full train takes there, and an empty one back.
fn trip(heights: &[f64], wagons: &[Wagon], cargo: Cargo) -> [f64; 2] {
    let full = mass_of(wagons, cargo);
    let empty = mass_of(wagons, cargo) - loaded(wagons, cargo);
    let back = if cargo == Cargo::Passengers {
        full
    } else {
        empty
    };
    // Over the length of the train the slopes even out.
    let window = (length_of(wagons.len()) / PACED) as usize;
    let time = |mass: f64, sign: f64| -> f64 {
        let last = heights.len().saturating_sub(1);
        let slope = |i: usize| {
            let from = i.saturating_sub(window);
            (heights[i] - heights[from]) / ((i - from) as f64 * PACED)
        };
        let slopes = (1..=last).map(|i| slope(i) * sign);
        slopes
            .map(|slope| PACED / pace(mass, slope).min(USUAL))
            .sum()
    };
    [time(full, 1.0), time(back, -1.0)]
}

fn line(offer: &Offer, opened: Opened, wagons: Vec<Wagon>) -> Line {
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
        wagons,
        trains: Vec::new(),
        most: opened.most(),
        places: opened.places,
        doubled: false,
    }
}

/// Every line worth building between two sites, the soonest paid back first.
#[must_use]
pub fn survey_lines(session: &Session) -> Vec<Offer> {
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
                let Some(opened) = open_line(&mut trial, from, to) else {
                    continue;
                };
                let stations = opened.stations;
                let price = before - trial.world.cash;
                let units = monthly(&trial.world, stations, cargo, site.kind);
                // Not more than the trains of a single line can carry, and paid less if late.
                let heights = heights(&trial.world, &opened);
                let wagons = fitting(&heights, cargo);
                let [there, back] = trip(&heights, &wagons, cargo);
                let most = opened.most() as f64 * f64::from(Wagon::CAPACITY) * wagons.len() as f64;
                let ways = if cargo == Cargo::Passengers { 2.0 } else { 1.0 };
                let units = units.min(ways * most * MONTH_SECONDS / (there + back + TURNING));
                let income = cargo.payment(1000, apart, there + TURNING / 4.0) as f64;
                let income = income * units / 1000.0;
                let track = &trial.world.network.segments;
                let of = |what: &dyn Fn(&Segment) -> f64| track.values().map(what).sum();
                let offer = Offer {
                    from,
                    to,
                    cargo,
                    price,
                    income: income as Money,
                    length: of(&|track| track.length()),
                    bored: of(&|track| track.tunnels.iter().map(Tunnel::length).sum()),
                    bridged: of(&|track| track.bridges.iter().map(Bridge::length).sum()),
                    climb: of(&|track| track.profile.climb()),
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

impl Opened {
    /// How many trains can run on it.
    fn most(&self) -> usize {
        if self.passing { 3 } else { 1 }
    }
}

/// Builds two stations and a line between two sites, with a passing loop where there is room.
pub fn open_line(session: &mut Session, from: usize, to: usize) -> Option<Opened> {
    let [a, b] = [from, to].map(|index| session.world.sites[index].at);
    // A little aside, so that the line need not start by going round the site.
    let aside = perp((b - a).normalize_or(DVec2::X)) * 0.1 * a.distance(b);
    let first = build_station(session, from, b + aside).ok()?;
    let second = build_station(session, to, a + aside).ok()?;
    let line = best_line(session, first, second)?;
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
