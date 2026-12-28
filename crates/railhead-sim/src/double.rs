//! Double track: a second track beside one that is there, and crossovers between the two.
//!
//! The second track runs [`SPACING`] metres beside the first, at its height, over its crossings
//! on a deck of its own on its bridges and through a bore of its own beside its tunnels. Where the first ends at a station the second runs on
//! to a platform of its own; anywhere else it swings back to the first, or goes on from a second
//! track that is there. Trains keep left: each track gets the way they run on it.

use glam::DVec2;

use crate::bridge::{self, Bridge, Span};
use crate::build::{Draft, End, PLATFORM_PRICE, STUB};
use crate::geometry::{Path, perp};
use crate::survey::{
    BANK, EARTH_PER_CUBIC_METRE, HALF_FORMATION, MAX_EARTH, MIN_RADIUS, Money, POUND, Profile,
    RAILS_PER_METRE, Refusal, Survey,
};
use crate::track::{Leg, Network, NodeId, SegmentId, Spot, StationId};
use crate::tunnel::{self, Tunnel};
use crate::world::Platform;

/// Between the middles of the two tracks, in metres.
pub const SPACING: f64 = 10.0;
/// How long the second track takes to swing out from the first or back to it.
const THROW: f64 = 80.0;
/// How far beside its track a platform's building stands.
const PLATFORM_ASIDE: f64 = 14.0;
/// How long a crossover is, how far from a platform one is built with the second track, and what
/// one costs besides its rails.
const CROSSOVER: f64 = 70.0;
const FROM_PLATFORM: f64 = 26.0;
/// Steps in which a place for that crossover is looked for.
const SEARCH: f64 = 15.0;
const POINTS_PRICE: Money = 700 * POUND;
/// How much more earth than elsewhere the second track may take beside the first.
const LEEWAY: f64 = 4.0;
/// Over what length the second track's height is brought to what it meets.
const EASE: f64 = 50.0;
/// The share of a bridge's supports that a second deck beside the first needs.
const SUPPORTS: f64 = 0.6;

/// Which way crossovers lead between two tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Crossover {
    /// From the track it is built at to the other, along the way that one runs.
    Out,
    /// From the other to this one.
    In,
    /// Both, crossing each other.
    Both,
}

/// How the second track ends.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ending {
    /// Beside the end of the first, or of its platform.
    Open,
    /// It goes on from the end of a second track.
    Partner(NodeId),
    /// It swings back to the first.
    Merge,
}

/// Why following a track came to an end.
#[derive(Clone, Copy, Debug)]
enum Stop {
    End,
    /// At the platform that this leg is.
    Station(Leg),
    Junction,
    /// Far enough, on plain track.
    Reach,
}

struct Trace {
    legs: Vec<Leg>,
    stop: Stop,
    /// The tracks of passing loops it went past.
    loops: Vec<SegmentId>,
}

/// One end of the first track's part that is doubled.
struct Finish {
    /// The legs to add behind it.
    more: Vec<Leg>,
    /// How much of all legs the second track runs beside, less than all by this.
    short: f64,
    ending: Ending,
    /// The platform that gets one beside it.
    platform: Option<(SegmentId, StationId)>,
    /// The track by which the second track swung back until now.
    replaced: Option<SegmentId>,
}

impl Finish {
    fn plain(ending: Ending) -> Self {
        Self {
            more: Vec::new(),
            short: 0.0,
            ending,
            platform: None,
            replaced: None,
        }
    }
}

impl Draft<'_> {
    fn length(&self, leg: Leg) -> f64 {
        self.network().segments[&leg.segment].length()
    }

    /// The place at the end of `leg` and the way it is reached in.
    fn end_of(&self, leg: Leg) -> (DVec2, DVec2) {
        let segment = &self.network().segments[&leg.segment];
        if leg.forward {
            segment.path.at(segment.length())
        } else {
            let (at, way) = segment.path.at(0.0);
            (at, -way)
        }
    }

    fn node_after(&self, leg: Leg) -> NodeId {
        self.network().segments[&leg.segment].nodes[usize::from(leg.forward)]
    }

    /// The free end of a track at `at` that track which arrives there along `way` can join.
    fn partner(&self, at: DVec2, way: DVec2) -> Option<NodeId> {
        let id = self.network().nearest_node(at, 2.0)?;
        let node = &self.network().nodes[&id];
        let along = way.dot(node.direction);
        let side = along < 0.0;
        let free = node.branches.iter().all(|branch| branch.ahead != side);
        (along.abs() > 0.99 && free && !node.has_signal()).then_some(id)
    }

    /// The track that runs beside the one at `spot`, on its left or its right: where, and that side.
    pub fn beside(&self, spot: Spot, left: bool) -> Option<(Spot, bool)> {
        let segment = self.network().segments.get(&spot.segment)?;
        let (at, way) = segment.path.at(spot.along);
        let aside = if left { -SPACING } else { SPACING };
        let other = self.network().nearest(at + perp(way) * aside, 1.5)?;
        let track = &self.network().segments[&other.segment];
        let parallel = track.path.at(other.along).1.dot(way).abs() > 0.99;
        (parallel && other.segment != spot.segment).then_some((other, left))
    }

    /// Follows the track on after `leg`, past signals and passing loops, for `reach` metres.
    fn trace(&self, leg: Leg, reach: f64) -> Trace {
        let network = self.network();
        let mut trace = Trace {
            legs: Vec::new(),
            stop: Stop::Reach,
            loops: Vec::new(),
        };
        let mut at = leg;
        let mut gone = 0.0;
        // The far end of a passing loop just gone through is no junction once the loop is gone.
        let mut passed = None;
        while gone < reach {
            let node = self.node_after(at);
            let onward: Vec<Leg> = network.onward(at).collect();
            let plain =
                network.nodes[&node].branches.len() - onward.len() == 1 || passed == Some(node);
            let next = match (&onward[..], plain) {
                ([], true) => {
                    trace.stop = Stop::End;
                    return trace;
                }
                ([next], true) if network.segments[&next.segment].station.is_some() => {
                    trace.stop = Stop::Station(*next);
                    return trace;
                }
                ([next], true) => *next,
                ([a, b], true) => {
                    let is_platform = |leg: &Leg| network.segments[&leg.segment].station.is_some();
                    let end = self.node_after(*a);
                    // Another loop may begin right where this one ends.
                    let beyond: Vec<Leg> = network.onward(*a).collect();
                    let goes_on = match &beyond[..] {
                        [_] => true,
                        [c, d] => self.node_after(*c) == self.node_after(*d),
                        _ => false,
                    };
                    let simple = end == self.node_after(*b)
                        && !is_platform(a)
                        && !is_platform(b)
                        && goes_on
                        && network.nodes[&end].branches.len() == 2 + beyond.len();
                    if !simple {
                        trace.stop = Stop::Junction;
                        return trace;
                    }
                    let (line, aside) = if self.length(*a) <= self.length(*b) {
                        (*a, *b)
                    } else {
                        (*b, *a)
                    };
                    trace.loops.push(aside.segment);
                    passed = Some(end);
                    line
                }
                _ => {
                    trace.stop = Stop::Junction;
                    return trace;
                }
            };
            if next.segment == leg.segment || trace.legs.contains(&next) {
                trace.stop = Stop::Junction;
                return trace;
            }
            gone += self.length(next);
            trace.legs.push(next);
            at = next;
        }
        trace
    }

    /// What stands where the two outer platforms would be, if the track beside `platform` gets one.
    fn houses(&self, platform: Leg, aside: f64) -> Option<&crate::places::Site> {
        let segment = &self.network().segments[&platform.segment];
        let (at, way) = segment.path.at(0.5 * segment.length());
        let way = if platform.forward { way } else { -way };
        let out = PLATFORM_ASIDE * aside.signum();
        [-out, aside + out].into_iter().find_map(|along| {
            let house = at + perp(way) * along;
            self.world.sites.iter().find(|site| site.blocks(house))
        })
    }

    /// How the second track, `aside` metres beside the first, ends after `last`.
    fn finish(&self, last: Leg, stop: Stop, aside: f64) -> Result<Finish, Refusal> {
        let network = self.network();
        let (at, way) = self.end_of(last);
        if let Some(node) = self.partner(at + perp(way) * aside, way) {
            return Ok(Finish::plain(Ending::Partner(node)));
        }
        match stop {
            Stop::End => Ok(Finish::plain(Ending::Open)),
            Stop::Station(platform) => {
                let id = network.segments[&platform.segment].station;
                let id = id.expect("a platform has a station");
                // Where there is no room for a second platform the line comes in single.
                if self.world.stations[&id].platforms.len() > 1
                    || self.houses(platform, aside).is_some()
                {
                    return Ok(Finish::plain(Ending::Merge));
                }
                let mut finish = Finish {
                    more: vec![platform],
                    platform: Some((platform.segment, id)),
                    ..Finish::plain(Ending::Open)
                };
                if network.onward(platform).next().is_none() {
                    return Ok(finish);
                }
                let (at, way) = self.end_of(platform);
                if let Some(node) = self.partner(at + perp(way) * aside, way) {
                    finish.ending = Ending::Partner(node);
                    return Ok(finish);
                }
                // The line goes on behind the station, and the second track back to it.
                let behind = self.trace(platform, THROW + STUB);
                let length: f64 = behind.legs.iter().map(|leg| self.length(*leg)).sum();
                if length < THROW || !behind.loops.is_empty() {
                    return Err(Refusal::NoRoom { needed: THROW });
                }
                finish.more.extend(behind.legs);
                finish.ending = Ending::Merge;
                finish.short = if length < THROW + STUB {
                    0.0
                } else {
                    length - THROW
                };
                Ok(finish)
            }
            Stop::Junction => {
                // A second track that swings back here goes straight on instead.
                let onward: Vec<Leg> = network.onward(last).collect();
                if let [a, b] = onward[..] {
                    for (line, swing) in [(a, b), (b, a)] {
                        if self.length(swing) > 2.0 * THROW {
                            continue;
                        }
                        let (far, out) = self.end_of(swing);
                        let track = &network.segments[&line.segment];
                        let (along, off) = track.path.nearest(far);
                        let (near, heading) = track.path.at(along);
                        let heading = if line.forward { heading } else { -heading };
                        let side = (far - near).dot(perp(heading));
                        if (side - aside).abs() > 0.5
                            || (off - SPACING).abs() > 0.5
                            || out.dot(heading) < 0.99
                        {
                            continue;
                        }
                        let along = if line.forward {
                            along
                        } else {
                            track.length() - along
                        };
                        return Ok(Finish {
                            more: vec![line],
                            short: track.length() - along,
                            ending: Ending::Partner(self.node_after(swing)),
                            platform: None,
                            replaced: Some(swing.segment),
                        });
                    }
                }
                Ok(Finish::plain(Ending::Merge))
            }
            Stop::Reach => Ok(Finish::plain(Ending::Merge)),
        }
    }

    /// Lays a second track beside the line through `at`, on its left or its right: along all of
    /// it to the next stations or junctions, or `reach` metres of it.
    pub fn second(&mut self, at: Spot, left: bool, reach: Option<f64>) -> Result<(), Refusal> {
        let segment = self.network().segments.get(&at.segment);
        if segment.ok_or(Refusal::NoTrackHere)?.station.is_some() {
            return Err(Refusal::StationHere);
        }
        if self.beside(at, left).is_some() || self.beside(at, !left).is_some() {
            return Err(Refusal::Doubled);
        }
        let here = Leg {
            segment: at.segment,
            forward: true,
        };
        let aside = if left { -SPACING } else { SPACING };
        let length = self.length(here);
        let half = reach.map_or(f64::INFINITY, |reach| reach / 2.0);
        let ahead = self.trace(here, half - (length - at.along));
        let behind = self.trace(here.reversed(), half - at.along);
        let before: f64 = behind.legs.iter().map(|leg| self.length(*leg)).sum();
        let after: f64 = ahead.legs.iter().map(|leg| self.length(*leg)).sum();
        let last = |trace: &Trace, first: Leg| *trace.legs.last().unwrap_or(&first);
        let begin = self.finish(last(&behind, here.reversed()), behind.stop, -aside)?;
        let mut begin = begin;
        let mut end = self.finish(last(&ahead, here), ahead.stop, aside)?;
        if matches!(behind.stop, Stop::Reach) && begin.ending == Ending::Merge {
            begin.short = (before + at.along - half).max(0.0);
        }
        if matches!(ahead.stop, Stop::Reach) && end.ending == Ending::Merge {
            end.short = (after + length - at.along - half).max(0.0);
        }
        let mut line: Vec<Leg> = behind.legs.iter().rev().map(|leg| leg.reversed()).collect();
        line.push(here);
        line.extend(&ahead.legs);
        let loops = behind.loops.into_iter().chain(ahead.loops).collect();
        self.parallel(line, [begin, end], loops, aside)
    }

    /// Lays a second track beside the piece `laid`, on the side where there is one to go on from.
    pub fn second_to(&mut self, laid: SegmentId) -> Result<(), Refusal> {
        let leg = Leg {
            segment: laid,
            forward: true,
        };
        let stop = |leg: Leg| {
            let onward: Vec<Leg> = self.network().onward(leg).collect();
            let node = &self.network().nodes[&self.node_after(leg)];
            match (&onward[..], node.branches.len()) {
                ([], 1) => Stop::End,
                ([next], 2) => match self.network().segments[&next.segment].station {
                    Some(_) => Stop::Station(*next),
                    None => Stop::Reach,
                },
                _ => Stop::Junction,
            }
        };
        let (begin, end) = (stop(leg.reversed()), stop(leg));
        let finishes = |draft: &Self, aside: f64| -> Result<[Finish; 2], Refusal> {
            Ok([
                draft.finish(leg.reversed(), begin, -aside)?,
                draft.finish(leg, end, aside)?,
            ])
        };
        let goes_on = |finishes: &Result<[Finish; 2], Refusal>| {
            finishes.as_ref().is_ok_and(|finishes| {
                let joins = |finish: &Finish| matches!(finish.ending, Ending::Partner(_));
                finishes.iter().any(joins)
            })
        };
        let (right, left) = (finishes(self, SPACING), finishes(self, -SPACING));
        let order = if goes_on(&left) && !goes_on(&right) {
            [(left, -SPACING), (right, SPACING)]
        } else {
            [(right, SPACING), (left, -SPACING)]
        };
        let mut refusal = None;
        for (finishes, aside) in order {
            let mut trial = Self {
                works: self.works.clone(),
                surveys: self.surveys.clone(),
                ..*self
            };
            let done = finishes
                .and_then(|finishes| trial.parallel(vec![leg], finishes, Vec::new(), aside));
            match done {
                Ok(()) => {
                    *self = trial;
                    return Ok(());
                }
                Err(reason) => refusal = refusal.or(Some(reason)),
            }
        }
        Err(refusal.expect("neither side was free"))
    }

    fn parallel(
        &mut self,
        line: Vec<Leg>,
        [begin, end]: [Finish; 2],
        loops: Vec<SegmentId>,
        aside: f64,
    ) -> Result<(), Refusal> {
        let mut legs: Vec<Leg> = begin.more.iter().rev().map(|leg| leg.reversed()).collect();
        let first = legs.len();
        legs.extend(&line);
        let last = legs.len();
        legs.extend(&end.more);
        let lengths: Vec<f64> = legs.iter().map(|leg| self.length(*leg)).collect();
        let start_of = |index: usize| lengths[..index].iter().sum::<f64>();
        let total = start_of(legs.len());
        let main = self.network().path_of(&legs);
        let (from, to) = (begin.short, total - end.short);
        let [out, back] = [&begin, &end].map(|finish| {
            if finish.ending == Ending::Merge {
                THROW
            } else {
                0.0
            }
        });
        if to - from < out + back + 20.0 {
            return Err(Refusal::NoRoom {
                needed: out + back + 20.0,
            });
        }
        // Where it leaves or reaches the first track that is cut.
        for (finish, place) in [(&begin, from), (&end, to)] {
            if finish.ending != Ending::Merge {
                continue;
            }
            if finish.short > 1e-6 {
                self.check_cut(self.network().spot_in(&legs, place))?;
            } else {
                let node = self.network().nearest_node(main.at(place).0, 1.0);
                let node = &self.network().nodes[&node.expect("legs end at nodes")];
                let inward = if place == from { 1.0 } else { -1.0 };
                let ahead = (main.at(place).1 * inward).dot(node.direction) > 0.0;
                if node.has_signal() {
                    return Err(Refusal::SignalHere);
                }
                if !node.has_room(ahead) {
                    return Err(Refusal::JunctionFull);
                }
            }
        }

        // The way: out, beside, back. `known` tells how far along the one is how far along the other.
        let middle = main.split(to - back).0.split(from + out).1;
        let off = middle.offset(aside).ok_or(Refusal::Curved)?;
        let mut parts = Vec::new();
        let mut known = vec![(0.0, from)];
        if out > 0.0 {
            let (at, way) = main.at(from);
            let (there, heading) = off.at(0.0);
            let swing = Path::between(at, Some(way), there, Some(heading));
            let swing = swing.ok_or(Refusal::Curved)?;
            known.push((swing.length(), from + out));
            parts.push(swing);
        }
        let mut gone = known[known.len() - 1];
        for (piece, beside) in middle.pieces().iter().zip(off.pieces()) {
            gone = (gone.0 + beside.length, gone.1 + piece.length);
            known.push(gone);
        }
        let (there, heading) = off.at(off.length());
        parts.push(off);
        if back > 0.0 {
            let (at, way) = main.at(to);
            let swing = Path::between(there, Some(heading), at, Some(way));
            let swing = swing.ok_or(Refusal::Curved)?;
            known.push((gone.0 + swing.length(), to));
            parts.push(swing);
        }
        let path = Path::joined(parts);
        let radius = path.tightest_radius();
        if radius < MIN_RADIUS - 2.0 * SPACING {
            return Err(Refusal::TooTight { radius });
        }
        let main_at = |along: f64| interpolate(&known, along, false);
        let along_at = |main: f64| interpolate(&known, main, true);

        // What it joins and what it crosses.
        let mut shared = Vec::new();
        let mut fixes = Vec::new();
        let network = self.network();
        let first_height = |along: f64| network.height(network.spot_in(&legs, main_at(along)));
        for (finish, along) in [(&begin, 0.0), (&end, path.length())] {
            match finish.ending {
                Ending::Open => {}
                Ending::Merge => shared.push(path.at(along).0),
                Ending::Partner(node) => {
                    let node = &network.nodes[&node];
                    shared.push(node.at);
                    fixes.push((along, node.height - first_height(along)));
                }
            }
        }
        let gone: Vec<SegmentId> = loops
            .into_iter()
            .chain([begin.replaced, end.replaced].into_iter().flatten())
            .collect();
        let mine: Vec<SegmentId> = legs
            .iter()
            .map(|leg| leg.segment)
            .chain(gone.clone())
            .collect();
        let others = |path: &Path, shared: &[DVec2]| {
            let mut hits = network.hits(path, shared);
            hits.retain(|hit| !mine.contains(&hit.segment));
            hits
        };
        let hits = others(&path, &shared);
        let main_hits = others(&main, &[]);
        for hit in &hits {
            let along = hit.meeting.along[0];
            let gap = hit.height - first_height(along);
            if gap.abs() < 1.0 {
                fixes.push((along, gap));
            }
        }
        let profile = Profile::sampled(path.length(), |along| {
            let ease = |at: f64| (1.0 - (along - at).abs() / EASE).max(0.0);
            let fix: f64 = fixes.iter().map(|(at, by)| by * ease(*at)).sum();
            first_height(along) + fix
        });
        let mut bridges = Vec::new();
        for bridge in network.bridges_in(&legs) {
            if bridge.to < from || bridge.from > to {
                continue;
            }
            // Over other track the opening lies where this track crosses it.
            let shift = main_hits
                .iter()
                .find(|hit| bridge.holds(hit.meeting.along[0]) && !hit.bridged)
                .and_then(|hit| {
                    let here = hits.iter().filter(|other| other.segment == hit.segment);
                    let gap = |other: &crate::crossing::Hit| {
                        main_at(other.meeting.along[0]) - hit.meeting.along[0]
                    };
                    here.map(gap).min_by(|a, b| a.abs().total_cmp(&b.abs()))
                })
                .unwrap_or(0.0);
            let place = |main: f64| along_at(main + shift);
            let bridge = Bridge {
                from: place(bridge.from),
                to: place(bridge.to),
                spans: bridge
                    .spans
                    .iter()
                    .map(|span| Span {
                        from: place(span.from),
                        to: place(span.to),
                        ..*span
                    })
                    .collect(),
                height: bridge.height,
            };
            let limit = bridge::MIN_RADIUS - 2.0 * SPACING;
            let radius = path.tightest_between(bridge.from, bridge.to);
            if radius < limit {
                return Err(Refusal::BridgeTooTight { radius, limit });
            }
            bridges.push(bridge);
        }
        let mut tunnels = Vec::new();
        for tunnel in network.tunnels_in(&legs) {
            if tunnel.to < from || tunnel.from > to {
                continue;
            }
            // The two bores begin side by side, where the tracks have reached their distance.
            if tunnel.from < from + out || tunnel.to > to - back {
                return Err(Refusal::InATunnel);
            }
            let tunnel = tunnel.mapped(along_at);
            let limit = tunnel::MIN_RADIUS - 2.0 * SPACING;
            let radius = path.tightest_between(tunnel.from, tunnel.to);
            if radius < limit {
                return Err(Refusal::TunnelTooTight { radius });
            }
            tunnels.push(Tunnel {
                shafts: Vec::new(),
                ..tunnel
            });
        }
        let survey = self.widened(path, profile, bridges, tunnels)?;
        self.keep_off_sites(&survey)?;
        network.passes(&survey, &hits, &shared, &mine)?;
        let crossings = self.diamonds_price(&survey, &hits);

        // Platforms move to the outer sides, and the new ones lie beside them.
        let outer = perp(main.at(0.0).1);
        debug_assert!(outer.is_finite());
        let mut marks = Vec::new();
        for (finish, index) in [(&begin, first.wrapping_sub(1)), (&end, last)] {
            let Some((platform, station)) = finish.platform else {
                continue;
            };
            let (start, stop) = (start_of(index), start_of(index) + lengths[index]);
            self.works
                .turned
                .push((platform, (aside > 0.0) == legs[index].forward));
            self.price += PLATFORM_PRICE;
            marks.push((along_at(start), along_at(stop), station));
        }

        for id in gone {
            self.make_way(id);
        }
        let cuts_before = self.works.cuts.len();
        let end_at = |finish: &Finish, place: f64| match finish.ending {
            Ending::Open => End::Open,
            Ending::Partner(node) => End::Node(node),
            Ending::Merge => End::On(main.at(place).0),
        };
        let mut breaks: Vec<f64> = marks.iter().flat_map(|mark| [mark.0, mark.1]).collect();
        breaks.push(0.0);
        breaks.push(survey.path.length());
        breaks.sort_by(f64::total_cmp);
        breaks.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        let mut next = end_at(&begin, from);
        for (index, pair) in breaks.windows(2).enumerate() {
            let is_last = index + 2 == breaks.len();
            let reach = if is_last { end_at(&end, to) } else { End::Open };
            let mut part = part_of(&survey, pair[0], pair[1]);
            if index == 0 {
                part.price += crossings;
            }
            let id = self.lay(part, next, reach);
            let segment = self.works.network.segments.get_mut(&id);
            let segment = segment.expect("just laid");
            next = End::Node(segment.nodes[1]);
            let middle = 0.5 * (pair[0] + pair[1]);
            if let Some(mark) = marks.iter().find(|m| m.0 < middle && middle < m.1) {
                self.works.platforms.push((
                    mark.2,
                    Platform {
                        segment: id,
                        left: aside < 0.0,
                    },
                ));
            } else {
                // Trains keep left.
                segment.running = Some(aside < 0.0);
            }
        }

        // The first track runs the other way.
        let mut ids: Vec<SegmentId> = legs.iter().map(|leg| leg.segment).collect();
        for (cut, rest) in &self.works.cuts[cuts_before..] {
            if ids.contains(cut) {
                ids.push(*rest);
            }
        }
        for id in ids {
            let segment = self.works.network.segments.get_mut(&id);
            let segment = segment.expect("the first track stays");
            let (at, way) = segment.path.at(0.5 * segment.length());
            let along = main.nearest(at).0;
            if segment.station.is_none() && along > from && along < to {
                let same = main.at(along).1.dot(way) > 0.0;
                segment.running = Some((aside > 0.0) == same);
            }
        }

        // Before a station trains can change to either platform: as near to it as there is room.
        let gap = FROM_PLATFORM + CROSSOVER / 2.0;
        for (finish, index, way) in [(&begin, first.wrapping_sub(1), 1.0), (&end, last, -1.0)] {
            let Some((platform, _)) = finish.platform else {
                continue;
            };
            let near = start_of(index) + if way > 0.0 { lengths[index] } else { 0.0 };
            let mut refusal = None;
            for step in 0.. {
                let middle = near + way * (gap + SEARCH * f64::from(step));
                if middle - gap < from || middle + gap > to {
                    break;
                }
                let spot = self.network().nearest(main.at(middle).0, 1.0);
                let spot = spot.ok_or(Refusal::NoTrackHere)?;
                refusal = self.crossover(spot, aside < 0.0, Crossover::Both).err();
                if refusal.is_none() {
                    break;
                }
            }
            // Where the line ends no train could leave the platform it came to.
            let nodes = self.network().segments[&platform].nodes;
            let is_last = nodes
                .iter()
                .any(|id| self.network().nodes[id].branches.len() == 1);
            if let (Some(_), true) = (refusal, is_last) {
                return Err(Refusal::NoRoom { needed: CROSSOVER });
            }
        }
        Ok(())
    }

    /// Prices track beside other, whose earthworks and piers are made wider for it.
    fn widened(
        &self,
        path: Path,
        profile: Profile,
        bridges: Vec<Bridge>,
        tunnels: Vec<Tunnel>,
    ) -> Result<Survey, Refusal> {
        let steps = (path.length() / 10.0).ceil() as usize;
        let step = path.length() / steps as f64;
        let water = self.land.water_level();
        let fill = |along: f64| {
            let ground = self.land.height(path.at(along).0);
            (profile.height(along) - ground, ground < water)
        };
        let (mut earth, mut deepest, mut highest) = (0.0, 0.0f64, 0.0f64);
        for index in 0..=steps {
            let along = step * index as f64;
            if bridges.iter().any(|bridge| bridge.holds(along))
                || tunnels.iter().any(|tunnel| tunnel.holds(along))
            {
                continue;
            }
            let (fill, wet) = fill(along);
            if wet && profile.height(along) < water + 1.0 {
                return Err(Refusal::EndsInWater);
            }
            deepest = deepest.max(-fill);
            highest = highest.max(fill);
            earth += fill.abs() * (SPACING + 0.2 * (HALF_FORMATION + BANK * fill.abs())) * step;
        }
        if deepest.max(highest) > MAX_EARTH + LEEWAY {
            return Err(Refusal::TooSteep {
                slope: profile.steepest(),
                limit: profile.steepest(),
                depth: deepest.max(highest),
            });
        }
        let spanned: f64 = bridges
            .iter()
            .map(|bridge| {
                let (decks, supports) = bridge::price(&bridge.spans, fill);
                decks + SUPPORTS * supports
            })
            .sum();
        let bored: f64 = tunnels.iter().map(tunnel::second_price).sum();
        let pounds =
            path.length() * RAILS_PER_METRE + earth * EARTH_PER_CUBIC_METRE + spanned + bored;
        Ok(Survey {
            path,
            profile,
            price: (pounds * POUND as f64) as Money,
            earth,
            deepest,
            highest,
            bridges,
            bridge_price: (spanned * POUND as f64) as Money,
            tunnels,
            tunnel_price: (bored * POUND as f64) as Money,
        })
    }

    /// Builds a crossover around `at` to the track on its left or right.
    pub fn crossover(&mut self, at: Spot, left: bool, shape: Crossover) -> Result<(), Refusal> {
        let network = self.network();
        let segment = network.segments.get(&at.segment);
        let segment = segment.ok_or(Refusal::NoTrackHere)?;
        if segment.station.is_some() {
            return Err(Refusal::StationHere);
        }
        self.beside(at, left).ok_or(Refusal::NoTrackBeside)?;
        let half = CROSSOVER / 2.0;
        let run = network.run(at.segment, CROSSOVER);
        let before: f64 = run
            .iter()
            .take_while(|leg| leg.segment != at.segment)
            .map(|leg| self.length(*leg))
            .sum();
        let whole: f64 = run.iter().map(|leg| self.length(*leg)).sum();
        let middle = before + at.along;
        if middle - half < 0.0 || middle + half > whole {
            return Err(Refusal::NoRoom { needed: CROSSOVER });
        }
        // The four places where it may leave a track, and whether they can be cut.
        let spots = [-half, half].map(|by| network.spot_in(&run, middle + by));
        let mut others = Vec::new();
        for spot in spots {
            self.check_cut(spot)?;
            let (other, _) = self.beside(spot, left).ok_or(Refusal::NoTrackBeside)?;
            self.check_cut(other)?;
            others.push(other);
        }
        let line = network.path_of(&run);
        let ways = [-half, half].map(|by| line.at(middle + by).1);
        let place = |spot: Spot| network.segments[&spot.segment].path.at(spot.along).0;
        let mut ends = Vec::new();
        if shape != Crossover::In {
            ends.push((spots[0], others[1]));
        }
        if shape != Crossover::Out {
            ends.push((others[0], spots[1]));
        }
        let mut surveys = Vec::new();
        for (from, to) in ends {
            let (a, b) = (place(from), place(to));
            let path = Path::between(a, Some(ways[0]), b, Some(ways[1]));
            let path = path.ok_or(Refusal::Curved)?;
            let radius = path.tightest_radius();
            if radius < MIN_RADIUS - 2.0 * SPACING {
                return Err(Refusal::TooTight { radius });
            }
            let (low, high) = (network.height(from), network.height(to));
            let length = path.length();
            let profile = Profile::sampled(length, |along| low + (high - low) * along / length);
            let runs_through = |what: fn(&Network, Spot) -> bool| {
                (0..=10).any(|index| {
                    let at = path.at(length * f64::from(index) / 10.0).0;
                    let spot = network.nearest(at, SPACING);
                    spot.is_some_and(|spot| what(network, spot))
                })
            };
            if runs_through(crate::build::is_bridge) {
                return Err(Refusal::OnABridge);
            }
            if runs_through(crate::build::is_tunnel) {
                return Err(Refusal::InATunnel);
            }
            surveys.push(Survey {
                price: (length * RAILS_PER_METRE) as Money * POUND + 2 * POINTS_PRICE,
                path,
                profile,
                earth: 0.0,
                deepest: 0.0,
                highest: 0.0,
                bridges: Vec::new(),
                bridge_price: 0,
                tunnels: Vec::new(),
                tunnel_price: 0,
            });
        }
        if shape == Crossover::Both {
            surveys[1].price += crate::build::DIAMOND_PRICE;
        }
        for survey in surveys {
            let ends = [0.0, survey.path.length()].map(|along| End::On(survey.path.at(along).0));
            self.lay(survey, ends[0], ends[1]);
        }
        Ok(())
    }
}

/// The survey of the part from `from` to `to`, with its share of the price.
fn part_of(survey: &Survey, from: f64, to: f64) -> Survey {
    let share = (to - from) / survey.path.length();
    let of = |money: Money| (money as f64 * share) as Money;
    Survey {
        path: survey.path.split(to).0.split(from).1,
        profile: survey.profile.part(from, to),
        price: of(survey.price),
        earth: survey.earth * share,
        deepest: survey.deepest,
        highest: survey.highest,
        bridges: survey
            .bridges
            .iter()
            .filter(|bridge| bridge.from >= from - 1.0 && bridge.to <= to + 1.0)
            .map(|bridge| bridge.shifted(-from))
            .collect(),
        bridge_price: of(survey.bridge_price),
        tunnels: survey
            .tunnels
            .iter()
            .filter(|tunnel| tunnel.from >= from - 1.0 && tunnel.to <= to + 1.0)
            .map(|tunnel| tunnel.mapped(|at| at - from))
            .collect(),
        tunnel_price: of(survey.tunnel_price),
    }
}

/// Goes along pairs of places that belong together; from the second to the first if `back`.
fn interpolate(known: &[(f64, f64)], at: f64, back: bool) -> f64 {
    let turned = |pair: (f64, f64)| if back { (pair.1, pair.0) } else { pair };
    let index = known[1..known.len() - 1]
        .iter()
        .take_while(|pair| turned(**pair).0 <= at)
        .count();
    let (a, b) = (turned(known[index]), turned(known[index + 1]));
    a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0).max(1e-9)
}
