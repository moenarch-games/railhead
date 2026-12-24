//! A scripted player. It only gives [`Command`]s, so what it reaches a person can reach: the
//! tests play whole scenarios with it, and the client stages its pictures with it.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

use glam::DVec2;

use crate::cargo::{Cargo, Wagon};
use crate::command::{Anchor, Command, StationSite};
use crate::geometry::{Path, perp, turned};
use crate::places::SiteKind;
use crate::replay::Session;
use crate::survey::{Ends, MAX_GRADIENT, MIN_RADIUS, Money, POUND, Refusal, survey};
use crate::track::{NodeId, SegmentId, Spot, StationId, TrainId};
use crate::train::{Stop, price_of};
use crate::world::{ROOM, World};

/// How far one leg of a line goes, in metres, and how far it may turn, in radians.
const STRIDE: f64 = 200.0;
const TURNS: [f64; 7] = [0.0, 0.2, -0.2, 0.55, -0.55, 1.0, -1.0];
/// How far it goes at once where a bridge may be needed, and how far it then may turn.
const LEAPS: [f64; 3] = [320.0, 450.0, 620.0];
const LEAP_TURN: f64 = 0.2;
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
    let segment = &world.network.segments[&world.stations[&station].segment];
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

/// What a competent player does: surveys what could be connected, builds the best line first with
/// a passing loop and two trains, adds a third when goods pile up, and puts the profits into the
/// next line.
#[derive(Default)]
pub struct Manager {
    lines: Vec<Line>,
    /// The lines that could be built, the cheapest for its length first, once surveyed.
    offers: Option<Vec<Offer>>,
}

struct Offer {
    from: usize,
    to: usize,
    cargo: Cargo,
    price: Money,
}

struct Line {
    stops: [Stop; 2],
    wagons: Vec<Wagon>,
    trains: usize,
    /// How many can run without locking the line: one where there was no room for a loop.
    most: usize,
}

impl Manager {
    /// Looks after the railway. Called every few seconds of the session.
    pub fn manage(&mut self, session: &mut Session) {
        let cash = session.world.cash;
        for line in &mut self.lines {
            let price = price_of(&line.wagons);
            let from = &session.world.stations[&line.stops[0].station];
            let piling = from.waiting.iter().any(|amount| *amount > 0.6 * ROOM);
            let wanted = line.trains < 2.min(line.most) || (line.trains < line.most && piling);
            if wanted && cash > price + 4_000 * POUND {
                let mut stops = line.stops;
                stops.rotate_left(line.trains % 2);
                if add_train(session, &line.wagons, &stops).is_ok() {
                    line.trains += 1;
                    return;
                }
            }
        }
        if self.lines.iter().any(|line| line.trains < 2.min(line.most)) {
            return;
        }
        let offers = self.offers.get_or_insert_with(|| survey_lines(session));
        let Some(offer) = offers.first() else { return };
        if cash < offer.price + 34_000 * POUND {
            return;
        }
        let Offer {
            from, to, cargo, ..
        } = offers.remove(0);
        // Track laid since may be in the way: a trial shows whether the line still fits.
        let mut trial = session.clone();
        let Some((stations, passing)) = open_line(&mut trial, from, to) else {
            return;
        };
        if trial.world.cash < 30_000 * POUND {
            return;
        }
        *session = trial;
        let wagon = Wagon::ALL.into_iter().find(|wagon| wagon.carries(cargo));
        let full_load = cargo != Cargo::Passengers;
        self.lines.push(Line {
            stops: [
                Stop {
                    station: stations.0,
                    full_load,
                },
                Stop {
                    station: stations.1,
                    full_load: false,
                },
            ],
            wagons: vec![wagon.expect("every cargo has a wagon"); 6],
            trains: 0,
            most: if passing { 3 } else { 1 },
        });
    }
}

/// Every line worth building between two sites, the cheapest for its length first.
fn survey_lines(session: &Session) -> Vec<Offer> {
    let sites = &session.world.sites;
    let mut offers = Vec::new();
    for (from, site) in sites.iter().enumerate() {
        let Some((cargo, _)) = site.makes() else {
            continue;
        };
        for (to, other) in sites.iter().enumerate() {
            let apart = site.at.distance(other.at);
            let twice = site.kind == SiteKind::Town && to < from;
            let near = (800.0..2000.0).contains(&apart);
            if to == from || twice || !near || !other.accepts(cargo) {
                continue;
            }
            let mut trial = session.clone();
            trial.world.cash = 1_000_000 * POUND;
            let before = trial.world.cash;
            if open_line(&mut trial, from, to).is_some() {
                let price = before - trial.world.cash;
                offers.push((
                    price as f64 / apart,
                    Offer {
                        from,
                        to,
                        cargo,
                        price,
                    },
                ));
            }
        }
    }
    offers.sort_by(|a, b| a.0.total_cmp(&b.0));
    offers.into_iter().map(|(_, offer)| offer).collect()
}

/// Two stations and a line between two sites, and whether there was room for a passing loop.
pub fn open_line(
    session: &mut Session,
    from: usize,
    to: usize,
) -> Option<((StationId, StationId), bool)> {
    let [a, b] = [from, to].map(|index| session.world.sites[index].at);
    // A little aside, so that the line need not start by going round the site.
    let aside = perp((b - a).normalize_or(DVec2::X)) * 0.1 * a.distance(b);
    let first = build_station(session, from, b + aside).ok()?;
    let second = build_station(session, to, a + aside).ok()?;
    let line = [0.03, MAX_GRADIENT]
        .into_iter()
        .find_map(|gradient| connect(session, first, second, gradient))?;
    let passing = build_loop(session, &line);
    Some(((first, second), passing))
}
