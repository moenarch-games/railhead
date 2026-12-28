//! A scripted player. It only gives [`Command`]s, so what it reaches a person can reach: the
//! tests play whole scenarios with it, and the client stages its pictures with it.

mod manager;

pub use manager::{Aid, Fleet, Gain, Manager, Offer, Plan, Remedy, Work};
pub(crate) use manager::{Running, aid, carriers, fastest, room_for, suited};

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::bridge::Bridge;
use crate::cargo::{Cargo, Wagon};
use crate::command::{Anchor, Command, Course, StationSite};
use crate::crossing::Crossing;
use crate::double::SPACING;
use crate::errand::{at_once, pause};
use crate::geometry::{Path, perp, turned};
use crate::hills::Around;
use crate::places::{Site, SiteKind};
use crate::replay::Session;
use crate::signal::SignalKind;
use crate::survey::{
    CLIMB_WORTH, Ends, MAX_GRADIENT, MIN_RADIUS, Money, POUND, Refusal, survey_across,
};
use crate::terrain::Terrain;
use crate::track::{Leg, NodeId, Segment, SegmentId, Spot, StationId, TrainId};
use crate::train::{Engine, Stop};
use crate::tunnel::{PORTAL, Through, Tunnel};
use crate::world::World;
use crate::{dispatch, forecast};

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
/// How near to other track the search for a line may come, in metres.
const TRACK_ROOM: f64 = 15.0;

struct Reached {
    at: DVec2,
    direction: DVec2,
    height: f64,
    before: usize,
}

/// What a line is chosen by: how steep it may be, how it gets past hills, and what is held to be
/// worth how much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub name: &'static str,
    /// The gradients tried, the one that is preferred first.
    pub gradients: [f64; 2],
    pub through: Through,
    /// What a metre of climbing there and back is worth, and a metre of track besides its price, in
    /// pounds.
    pub climb_worth: f64,
    pub metre_worth: f64,
}

impl Style {
    /// Whatever is best for its price.
    pub const FAIR: Self = Self {
        name: "fair",
        gradients: [0.03, 0.04],
        through: Through::Auto,
        climb_worth: CLIMB_WORTH,
        metre_worth: 0.0,
    };
    /// The way round: on the surface, and gentle.
    pub const ROUND: Self = Self {
        name: "round",
        gradients: [0.025, 0.03],
        through: Through::Open,
        climb_worth: CLIMB_WORTH,
        metre_worth: 0.0,
    };
    /// The way over: whatever is cheapest to lay.
    pub const OVER: Self = Self {
        name: "over",
        gradients: [MAX_GRADIENT, 0.05],
        through: Through::Open,
        climb_worth: 0.0,
        metre_worth: 0.0,
    };
    /// The way through: short and gentle, by whatever that takes.
    pub const THROUGH: Self = Self {
        name: "through",
        gradients: [0.02, 0.03],
        through: Through::Auto,
        climb_worth: CLIMB_WORTH,
        metre_worth: 150.0,
    };

    /// What tells which of two lines is the better one, in pounds.
    fn burden(&self, price: Money, climb: f64, length: f64) -> f64 {
        price as f64 / POUND as f64 + self.climb_worth * climb + self.metre_worth * length
    }
}

/// The points of an affordable line from the free side of `from` to the free side of `to`.
#[must_use]
pub fn find_line(
    world: &World,
    from: NodeId,
    to: NodeId,
    gradient: f64,
    style: &Style,
) -> Option<Vec<DVec2>> {
    at_once(feel_line(world, from, to, gradient, style))
}

/// What a line must keep away from, each with a box round it.
struct InTheWay<'a> {
    sites: Vec<(Area, &'a Site)>,
    tracks: Vec<(Area, &'a Path)>,
}

/// The corners of a box.
type Area = (DVec2, DVec2);

impl<'a> InTheWay<'a> {
    fn of(world: &'a World) -> Self {
        let tracks = world.network.segments.values().map(|track| {
            let (low, high) = track.path.bounds();
            (
                (low - TRACK_ROOM - 1.0, high + TRACK_ROOM + 1.0),
                &track.path,
            )
        });
        Self {
            sites: world
                .sites
                .iter()
                .map(|site| (site.bounds(), site))
                .collect(),
            tracks: tracks.collect(),
        }
    }

    /// Whether `path` keeps away from all of it, but for the tracks near its goals.
    fn is_clear(&self, path: &Path, goals: [DVec2; 2]) -> bool {
        let (low, high) = path.bounds();
        let meets = |(least, most): &Area| least.cmple(high).all() && most.cmpge(low).all();
        let sites: Vec<_> = self.sites.iter().filter(|(area, _)| meets(area)).collect();
        let tracks: Vec<_> = self.tracks.iter().filter(|(area, _)| meets(area)).collect();
        let holds = |(least, most): &Area, at: DVec2| least.cmple(at).all() && most.cmpge(at).all();
        let steps = (path.length() / 20.0) as usize;
        (1..steps).all(|i| {
            let at = path.at(i as f64 * 20.0).0;
            let is_near = || {
                tracks
                    .iter()
                    .any(|(area, track)| holds(area, at) && track.nearest(at).1 <= TRACK_ROOM)
            };
            sites
                .iter()
                .all(|(area, site)| !holds(area, at) || !site.blocks(at))
                && (goals.iter().any(|goal| at.distance(*goal) < 140.0) || !is_near())
        })
    }
}

/// [`find_line`], a place at a time.
async fn feel_line(
    world: &World,
    from: NodeId,
    to: NodeId,
    gradient: f64,
    style: &Style,
) -> Option<Vec<DVec2>> {
    let survey = |path, ends| survey_across(&world.land, path, gradient, ends, &[], style.through);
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
    let in_the_way = InTheWay::of(world);
    let clear = |path: &Path| in_the_way.is_clear(path, [start, goal]);
    // How far it still is: on the surface, where the line keeps to it.
    let around = (style.through == Through::Open).then(|| {
        let last = goal + goal_out * STRIDE;
        Around::from(&world.land, last, gradient)
    });
    let still = |at: DVec2| {
        let straight = at.distance(goal);
        let around = around.as_ref().map_or(0.0, |around| around.to(at));
        // Off the ways the coarse look finds there may be one all the same.
        if around.is_finite() {
            around.max(straight)
        } else {
            2.0 * straight + 500.0
        }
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
        pause().await;
        if at.distance(goal) < 700.0
            && let Some(path) = Path::between(at, Some(direction), goal, Some(-goal_out))
        {
            let ends = Ends {
                start: Some(height),
                end: Some(goal_height),
            };
            if clear(&path) && survey(path, ends).is_ok() {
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
                let survey = survey(path, ends).ok()?;
                Some((next, survey))
            };
            let mut legs = [&STRIDE].into_iter().chain(leaps).filter_map(leg);
            let way = legs.next();
            let is_hilly = way.as_ref().is_some_and(|(_, survey)| {
                survey.tunnels.is_empty() && survey.profile.steepest() > 0.6 * gradient
            });
            let through = if is_hilly && style.through != Through::Open {
                legs.find(|(_, survey)| !survey.tunnels.is_empty())
            } else {
                None
            };
            for (next, survey) in way.into_iter().chain(through) {
                let length = survey.path.length();
                let burden = style.burden(survey.price, survey.profile.climb(), length);
                let paid = paid + burden as u64 * POUND as u64;
                let metre = 60.0 + style.metre_worth;
                let left = (still(next) * metre * POUND as f64) as u64;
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
pub(crate) fn find_station(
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
    let course = at_once(find_course(
        &session.world,
        from,
        to,
        gradient,
        &Style::FAIR,
    ))?;
    lay(session, from, to, &course)
}

/// Where a line between two stations runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Track {
    /// The end of each station's track it joins.
    ends: [usize; 2],
    points: Vec<DVec2>,
    gradient: f64,
    through: Through,
}

/// A line that feels its way over the land, from whichever ends of the two stations have one.
async fn find_course(
    world: &World,
    from: StationId,
    to: StationId,
    gradient: f64,
    style: &Style,
) -> Option<Track> {
    let places = [to, from].map(|id| world.stations[&id].at);
    let (starts, ends) = (
        ways_out(world, from, places[0]),
        ways_out(world, to, places[1]),
    );
    for start in starts {
        for end in &ends {
            let nodes = [(from, start), (to, *end)].map(|(id, end)| end_node(world, id, end));
            let Some(points) = feel_line(world, nodes[0], nodes[1], gradient, style).await else {
                continue;
            };
            return Some(Track {
                ends: [start, *end],
                points,
                gradient,
                through: style.through,
            });
        }
    }
    None
}

/// One end of a station's first track.
fn end_node(world: &World, station: StationId, end: usize) -> NodeId {
    world.network.segments[&world.stations[&station].platforms[0].segment].nodes[end]
}

/// Lays `track` from station to station. Other lines are crossed on the level, but their passing
/// loops and double track on bridges: one of two tracks is nearly always taken, and who has to find
/// both free waits for good.
fn lay(
    session: &mut Session,
    from: StationId,
    to: StationId,
    track: &Track,
) -> Option<Vec<SegmentId>> {
    // Two stations and their platforms: there is nothing to cross yet.
    if session.world.stations.len() <= 2 {
        return lay_crossing(session, from, to, track, Crossing::Level);
    }
    let mut trial = session.clone();
    let laid = lay_crossing(&mut trial, from, to, track, Crossing::Level)?;
    let network = &trial.world.network;
    let is_of_two = |id: SegmentId| {
        let crossed = &network.segments[&id];
        let mut others = network.segments.iter();
        crossed.running.is_some()
            || others.any(|(other, segment)| *other != id && is_beside(crossed, segment))
    };
    if laid.iter().any(|id| network.crossed(*id).any(is_of_two)) {
        return lay_crossing(session, from, to, track, Crossing::Over);
    }
    *session = trial;
    Some(laid)
}

fn lay_crossing(
    session: &mut Session,
    from: StationId,
    to: StationId,
    track: &Track,
    crossing: Crossing,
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
                crossing,
                double: false,
                course: Course {
                    through: track.through,
                    lift: None,
                },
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

/// How far before and behind a hill a piece of line that goes through it begins and ends.
const CLEAR: f64 = 70.0;

/// Where the pieces of a line about `length` metres long along `place` meet if one of them is to take
/// the largest hill in its way whole, from portal to portal.
fn joints_past_hill(
    land: &Terrain,
    length: f64,
    place: impl Fn(f64) -> DVec2,
) -> Option<Vec<DVec2>> {
    let steps = (length / 20.0).ceil() as usize;
    let share = |step: usize| step as f64 / steps as f64;
    let (low, high) = (land.height(place(0.0)), land.height(place(1.0)));
    let is_under = |step: &usize| {
        let climb = low + (high - low) * share(*step);
        land.height(place(share(*step))) - climb > PORTAL
    };
    let first = (0..=steps).find(is_under)?;
    let last = (0..=steps).rev().find(is_under)?;
    let [from, to] = [share(first) - CLEAR / length, share(last) + CLEAR / length];
    if from < CLEAR / length || to > 1.0 - CLEAR / length {
        return None;
    }
    let parts = |from: f64, to: f64| {
        let count = ((to - from) * length / PIECES[1]).ceil().max(1.0) as usize;
        (1..count).map(move |part| from + (to - from) * part as f64 / count as f64)
    };
    let joints = parts(0.0, from).chain([from, to]).chain(parts(to, 1.0));
    Some(joints.map(place).collect())
}

/// Lays the best line between two stations: of the one that feels its way over the land, and of a
/// few that go straight for the other end, through the hills if need be, the one that is worth its
/// price and its climbs.
pub(crate) async fn best_line(
    session: &mut Session,
    from: StationId,
    to: StationId,
    style: &Style,
) -> Option<(Vec<SegmentId>, Track)> {
    let burden = |after: &Session, line: &[SegmentId]| {
        let track = |id| &after.world.network.segments[id];
        let climb = line.iter().map(|id| track(id).profile.climb()).sum();
        let length = line.iter().map(|id| track(id).length()).sum();
        style.burden(session.world.cash - after.world.cash, climb, length)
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
    for gradient in style.gradients {
        let found = find_course(world, from, to, gradient, style).await;
        if found.is_some_and(&mut offer) {
            break;
        }
    }
    let places = [to, from].map(|id| world.stations[&id].at);
    let start = *ways_out(world, from, places[0]).first()?;
    let end = *ways_out(world, to, places[1]).first()?;
    let [a, b] = [(from, start), (to, end)]
        .map(|(id, end)| world.network.nodes[&end_node(world, id, end)].at);
    let mut courses: Vec<Vec<DVec2>> = Vec::new();
    for bow in BOWS {
        let place = |share: f64| a.lerp(b, share) + perp(b - a) * bow * 4.0 * share * (1.0 - share);
        for piece in PIECES {
            let count = (a.distance(b) / piece).ceil().max(2.0) as usize;
            let joints = (1..count).map(|index| place(index as f64 / count as f64));
            courses.push(joints.collect());
        }
        if style.through != Through::Open {
            courses.extend(joints_past_hill(&world.land, a.distance(b), place));
        }
    }
    for points in courses {
        for gradient in style.gradients {
            pause().await;
            offer(Track {
                ends: [start, end],
                points: points.clone(),
                gradient,
                through: style.through,
            });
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
pub(crate) fn find_loop(session: &mut Session, line: &[SegmentId]) -> Option<(DVec2, bool)> {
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
/// Places none where they would close a platform's way to another station.
pub fn signal_both(session: &mut Session, line: &[DVec2]) -> bool {
    let before = reached(&session.world);
    let mut trial = session.clone();
    let is_right = place_signals(&mut trial, line) && reached(&trial.world).is_superset(&before);
    if is_right {
        *session = trial;
    }
    is_right
}

/// The stations a train gets to from each platform.
fn reached(world: &World) -> BTreeSet<(SegmentId, StationId)> {
    let platforms = world
        .stations
        .values()
        .flat_map(|station| &station.platforms);
    let ways = platforms.flat_map(|platform| {
        let segment = platform.segment;
        let starts = [true, false].map(|forward| Leg { segment, forward });
        let stations = world.stations.keys().copied();
        stations
            .filter(move |to| dispatch::is_reachable(&world.network, &starts, *to))
            .map(move |to| (segment, to))
    });
    ways.collect()
}

fn place_signals(session: &mut Session, line: &[DVec2]) -> bool {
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
    /// Which of the styles that were asked for it follows.
    pub style: usize,
    stations: [StationSite; 2],
    track: Track,
    /// Where a passing loop fits and whether it lies on the left there.
    passing: Option<(DVec2, bool)>,
    /// The sites each station serves and what share of each.
    pub serves: [Vec<(usize, f64)>; 2],
    pub price: Money,
    /// How far apart the stations are, which is what is paid for.
    pub distance: f64,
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
        room_for(usize::from(self.passing.is_some()))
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
pub fn survey_way(session: &Session, from: usize, to: usize, style: &Style) -> Option<Way> {
    at_once(find_way(session, from, to, style))
}

/// [`survey_way`], a bit at a time.
pub(crate) async fn find_way(
    session: &Session,
    from: usize,
    to: usize,
    style: &Style,
) -> Option<Way> {
    let mut trial = session.clone();
    trial.world.cash = 1_000_000 * POUND;
    let before = trial.world.cash;
    let [a, b] = [from, to].map(|index| session.world.sites[index].at);
    // A little aside, so that the line need not start by going round the site.
    let aside = perp((b - a).normalize_or(DVec2::X)) * 0.1 * a.distance(b);
    let (first, one) = find_station(&mut trial, from, b + aside).ok()?;
    let (second, other) = find_station(&mut trial, to, a + aside).ok()?;
    let (line, track) = best_line(&mut trial, first, second, style).await?;
    let passing = find_loop(&mut trial, &line);
    // Some trains take the loop, whose switches slow them down.
    let course = trial.world.course(first, second)?;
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
        style: 0,
        stations: [one, other],
        track,
        passing,
        serves: [first, second].map(|id| trial.world.stations[&id].serves.clone()),
        price: before - trial.world.cash,
        distance: trial.world.stations[&first]
            .at
            .distance(trial.world.stations[&second].at),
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

/// Every line in each of the `styles` that could be built between two sites one of which sends what
/// the other takes.
#[must_use]
pub fn survey_ways(session: &Session, styles: &[Style]) -> Vec<Way> {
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
            for (index, style) in styles.iter().enumerate() {
                let way = survey_way(session, from, to, style);
                ways.extend(way.map(|way| Way {
                    style: index,
                    ..way
                }));
            }
        }
    }
    ways
}
