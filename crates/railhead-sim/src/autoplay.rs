//! A scripted player. It only gives [`Command`]s, so what it reaches a person can reach: the
//! tests play whole scenarios with it, and the client stages its pictures with it.

mod manager;

pub use manager::{Fleet, Manager, Offer, Plan};

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::bridge::Bridge;
use crate::cargo::{Cargo, Wagon};
use crate::command::{Anchor, Command, Course, StationSite};
use crate::crossing::Crossing;
use crate::double::SPACING;
use crate::forecast;
use crate::geometry::{Path, perp, turned};
use crate::places::SiteKind;
use crate::replay::Session;
use crate::signal::SignalKind;
use crate::survey::{Ends, MIN_RADIUS, Money, POUND, Refusal, survey};
use crate::track::{NodeId, Segment, SegmentId, Spot, StationId, TrainId};
use crate::train::{Engine, Stop};
use crate::tunnel::Tunnel;
use crate::world::World;

/// How far one leg of a line goes, in metres, and how far it may turn, in radians.
const STRIDE: f64 = 200.0;
const TURNS: [f64; 7] = [0.0, 0.2, -0.2, 0.55, -0.55, 1.0, -1.0];
/// How far it goes at once where a bridge may be needed, and how far it then may turn.
const LEAPS: [f64; 3] = [320.0, 450.0, 620.0];
const LEAP_TURN: f64 = 0.2;
/// How far apart the scripted player puts signals.
const SIGHT: f64 = 300.0;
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
    Ok(find_station(session, index, towards)?.0)
}

/// Builds a station beside a site and returns it and where it stands.
fn find_station(
    session: &mut Session,
    index: usize,
    towards: DVec2,
) -> Result<(StationId, StationSite), Refusal> {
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
                        return Ok((*newest.expect("a station was built").0, site));
                    }
                    Err(reason) => refusal = reason,
                }
            }
        }
    }
    Err(refusal)
}

/// The free ends of a station's track, the one nearest to `towards` first.
fn ways_out(world: &World, station: StationId, towards: DVec2) -> Vec<usize> {
    let node = |end: &usize| &world.network.nodes[&end_node(world, station, *end)];
    let mut ends = vec![0, 1];
    ends.retain(|end| node(end).branches.len() == 1);
    let off = |end: &usize| node(end).at.distance(towards);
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
    let course = find_course(&session.world, from, to, gradient)?;
    lay(session, from, to, &course)
}

/// Where a line between two stations runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Track {
    /// The end of each station's track it joins.
    ends: [usize; 2],
    points: Vec<DVec2>,
    gradient: f64,
}

/// A line that feels its way over the land, from whichever ends of the two stations have one.
fn find_course(world: &World, from: StationId, to: StationId, gradient: f64) -> Option<Track> {
    let places = [to, from].map(|id| world.stations[&id].at);
    let (starts, ends) = (
        ways_out(world, from, places[0]),
        ways_out(world, to, places[1]),
    );
    let mut pairs = starts
        .iter()
        .flat_map(|start| ends.iter().map(move |end| (*start, *end)));
    pairs.find_map(|(start, end)| {
        let nodes = [(from, start), (to, end)].map(|(id, end)| end_node(world, id, end));
        Some(Track {
            ends: [start, end],
            points: find_line(world, nodes[0], nodes[1], gradient)?,
            gradient,
        })
    })
}

/// One end of a station's first track.
fn end_node(world: &World, station: StationId, end: usize) -> NodeId {
    world.network.segments[&world.stations[&station].platforms[0].segment].nodes[end]
}

/// Lays `track` from station to station.
fn lay(
    session: &mut Session,
    from: StationId,
    to: StationId,
    track: &Track,
) -> Option<Vec<SegmentId>> {
    let mut at = Anchor::Node(end_node(&session.world, from, track.ends[0]));
    let last = Anchor::Node(end_node(&session.world, to, track.ends[1]));
    let mut laid = Vec::new();
    for next in track
        .points
        .iter()
        .copied()
        .map(Anchor::Ground)
        .chain([last])
    {
        session
            .apply(Command::LayTrack {
                from: at,
                to: next,
                gradient: track.gradient,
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
fn best_line(
    session: &mut Session,
    from: StationId,
    to: StationId,
    plan: &Plan,
) -> Option<(Vec<SegmentId>, Track)> {
    let burden = |after: &Session, line: &[SegmentId]| {
        let network = &after.world.network;
        let climb: f64 = line
            .iter()
            .map(|id| network.segments[id].profile.climb())
            .sum();
        let price = (session.world.cash - after.world.cash) / POUND;
        price as f64 + plan.climb_worth * climb
    };
    let mut best: Option<(f64, Session, Vec<SegmentId>, Track)> = None;
    let mut offer = |track: Track| {
        let mut after = session.clone();
        let Some(line) = lay(&mut after, from, to, &track) else {
            return false;
        };
        let burden = burden(&after, &line);
        if best.as_ref().is_none_or(|(least, ..)| burden < *least) {
            best = Some((burden, after, line, track));
        }
        true
    };
    let world = &session.world;
    let found = |gradient: &f64| find_course(world, from, to, *gradient);
    for gradient in &plan.gradients {
        if found(gradient).is_some_and(&mut offer) {
            break;
        }
    }
    let places = [to, from].map(|id| world.stations[&id].at);
    let start = *ways_out(world, from, places[0]).first()?;
    let end = *ways_out(world, to, places[1]).first()?;
    let [a, b] = [(from, start), (to, end)]
        .map(|(id, end)| world.network.nodes[&end_node(world, id, end)].at);
    for piece in PIECES {
        let count = (a.distance(b) / piece).ceil().max(2.0) as usize;
        for bow in BOWS {
            let points = (1..count).map(|index| {
                let share = index as f64 / count as f64;
                a.lerp(b, share) + perp(b - a) * bow * 4.0 * share * (1.0 - share)
            });
            let points: Vec<DVec2> = points.collect();
            for gradient in plan.gradients {
                offer(Track {
                    ends: [start, end],
                    points: points.clone(),
                    gradient,
                });
            }
        }
    }
    let (_, after, line, track) = best?;
    *session = after;
    Some((line, track))
}

/// Builds a passing loop as near to the middle of the line as the land lets it.
pub fn build_loop(session: &mut Session, line: &[SegmentId]) -> bool {
    find_loop(session, line).is_some()
}

/// Builds a passing loop and returns the place and whether it lies on the left there.
fn find_loop(session: &mut Session, line: &[SegmentId]) -> Option<(DVec2, bool)> {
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
fn loop_in(session: &mut Session, order: Vec<SegmentId>) -> Option<(DVec2, bool)> {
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
        let place = track.path.at(at.along).0;
        for left in [true, false] {
            if session.apply(Command::BuildLoop { at, left }).is_ok() {
                return Some((place, left));
            }
        }
    }
    None
}

/// Lays a second track beside the whole line, on the side where there is room, and signals for the
/// way trains run on each. `line` are places on the line. Where a train stands on the line's loop
/// the track is only ordered, and the answer is false: [`signal_both`] once it is laid.
///
/// # Errors
///
/// The last refusal, where nothing works.
pub fn double_line(session: &mut Session, line: &[DVec2]) -> Result<bool, Refusal> {
    let mut refusal = Refusal::NoTrackHere;
    // The side where most stations get a second platform comes first.
    let mut ways = Vec::new();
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
                Ok(plan) => {
                    let works = plan.works.expect("a second track is built");
                    ways.push((works.platforms.len(), plan.clear.is_empty(), second));
                }
                // Money will come.
                Err(reason @ Refusal::TooExpensive { .. }) => return Err(reason),
                Err(reason) => refusal = reason,
            }
        }
        if !ways.is_empty() {
            break;
        }
    }
    ways.sort_by_key(|(platforms, ..)| std::cmp::Reverse(*platforms));
    for (_, is_laid, second) in ways {
        let mut trial = session.clone();
        if trial.apply(second).is_ok() && (!is_laid || signal_both(&mut trial, line)) {
            *session = trial;
            return Ok(is_laid);
        }
    }
    Err(refusal)
}

/// Places signals along both of two tracks, each for the way trains run there, where the most of
/// them lies between two crossovers. Beside a platform trains run both ways up to the crossover.
pub fn signal_both(session: &mut Session, line: &[DVec2]) -> bool {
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
    engine: Engine,
    wagons: &[Wagon],
    stops: &[Stop],
) -> Result<TrainId, Refusal> {
    let station = stops.first().ok_or(Refusal::ShortRoute)?.station;
    session.apply(Command::BuyTrain {
        station,
        engine,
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

/// A line worked out between two sites. It costs a search, so it is kept until it is built, and
/// plans that lay lines the same way can share it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub from: usize,
    pub to: usize,
    stations: [StationSite; 2],
    track: Track,
    /// Where a passing loop fits and whether it lies on the left there.
    passing: Option<(DVec2, bool)>,
    /// The sites each station serves and what share of each.
    pub serves: [Vec<(usize, f64)>; 2],
    pub price: Money,
    /// Metres of track, how many of them in tunnels and on bridges, and what a train climbs there
    /// and back.
    pub length: f64,
    pub bored: f64,
    pub bridged: f64,
    pub climb: f64,
    pub course: forecast::Course,
}

impl Way {
    /// How many trains can run on it while it is a single line.
    #[must_use]
    pub fn most(&self) -> usize {
        if self.passing.is_some() { 3 } else { 1 }
    }
}

/// A line that was built.
pub struct Opened {
    pub stations: (StationId, StationId),
    /// Whether there was room for a passing loop.
    pub passing: bool,
    /// Places along it.
    pub places: Vec<DVec2>,
}

/// Surveys two stations and a line between two sites, with a passing loop where there is room.
#[must_use]
pub fn survey_way(session: &Session, from: usize, to: usize, plan: &Plan) -> Option<Way> {
    let mut trial = session.clone();
    trial.world.cash = 1_000_000 * POUND;
    let before = trial.world.cash;
    let [a, b] = [from, to].map(|index| session.world.sites[index].at);
    // A little aside, so that the line need not start by going round the site.
    let aside = perp((b - a).normalize_or(DVec2::X)) * 0.1 * a.distance(b);
    let (first, one) = find_station(&mut trial, from, b + aside).ok()?;
    let (second, other) = find_station(&mut trial, to, a + aside).ok()?;
    let (line, track) = best_line(&mut trial, first, second, plan)?;
    let course = trial.world.course(first, second)?;
    let passing = find_loop(&mut trial, &line);
    let network = &trial.world.network;
    let laid = || {
        network
            .segments
            .iter()
            .filter(|(id, _)| !session.world.network.segments.contains_key(id))
    };
    let of = |what: &dyn Fn(&Segment) -> f64| laid().map(|(_, track)| what(track)).sum();
    Some(Way {
        from,
        to,
        stations: [one, other],
        track,
        passing,
        serves: [first, second].map(|id| trial.world.stations[&id].serves.clone()),
        price: before - trial.world.cash,
        length: of(&|track| track.length()),
        bored: of(&|track| track.tunnels.iter().map(Tunnel::length).sum()),
        bridged: of(&|track| track.bridges.iter().map(Bridge::length).sum()),
        climb: of(&|track| track.profile.climb()),
        course,
    })
}

/// Builds the line that was surveyed. `None`, with the session half changed, where something has
/// come in the way since.
pub fn open_way(session: &mut Session, way: &Way) -> Option<Opened> {
    let mut station = |site: StationSite| {
        session.apply(Command::BuildStation(site)).ok()?;
        Some(*session.world.stations.last_key_value()?.0)
    };
    let (first, second) = (station(way.stations[0])?, station(way.stations[1])?);
    let line = lay(session, first, second, &way.track)?;
    let middle = |id| {
        let track = &session.world.network.segments[id];
        track.path.at(track.length() / 2.0).0
    };
    let places = line.iter().map(middle).collect();
    let passing = way.passing.is_some_and(|(place, left)| {
        let at = session.world.network.nearest(place, 1.0);
        at.is_some_and(|at| session.apply(Command::BuildLoop { at, left }).is_ok())
    });
    Some(Opened {
        stations: (first, second),
        passing,
        places,
    })
}

/// Every line that could be built between two sites one of which sends what the other takes.
#[must_use]
pub fn survey_ways(session: &Session, plan: &Plan) -> Vec<Way> {
    let sites = &session.world.sites;
    let mut ways = Vec::new();
    for (from, site) in sites.iter().enumerate() {
        for (to, other) in sites.iter().enumerate() {
            let apart = site.at.distance(other.at);
            let twice = site.kind == SiteKind::Town && to < from;
            let trades = |cargo: Cargo| site.offers(cargo) && other.accepts(cargo);
            if to == from
                || twice
                || !(700.0..2600.0).contains(&apart)
                || !Cargo::ALL.into_iter().any(trades)
            {
                continue;
            }
            ways.extend(survey_way(session, from, to, plan));
        }
    }
    ways
}
