//! How the traffic goes, told for the player: the blocks on the track, who waits for whom and why,
//! and where the railway is full.
use std::collections::BTreeMap;

use glam::DVec3;
use railhead_sim::track::{NodeId, Segment, StationId, TrainId};
use railhead_sim::traffic::{Month, REMEMBERED, sum};
use railhead_sim::train::{Doing, TICKS_PER_SECOND, Train, Why};
use railhead_sim::world::World;

use crate::ui::{BRASS, FADED, GREEN, RED};
use crate::view::Mark;

/// A block with a train in it: the track the train has, and the rest of the block.
const HELD: u32 = 0xe04a35;
const CLOSED: u32 = 0xe6a33e;
/// Free blocks; two that meet have different ones.
const FREE: [u32; 4] = [0x59b46a, 0x4aa3b8, 0x9cc24d, 0x7f8fd6];
/// Track without signals.
const OPEN: u32 = 0xb9bcb6;

/// A band over all of `segment`.
#[must_use]
pub fn band(segment: &Segment, half: f32, color: u32) -> Mark {
    let count = (segment.length() / 8.0).ceil().max(1.0) as usize;
    let points = (0..=count).map(|index| {
        let along = segment.length() * index as f64 / count as f64;
        let (at, _) = segment.rails(along);
        (at + DVec3::Y * 1.6, segment.path.at(along).1)
    });
    Mark {
        points: points.collect(),
        half,
        color,
    }
}

/// Every block as a band over its track, seen from `distance`: whether it is free, and what a
/// train has of it.
#[must_use]
pub fn blocks(world: &World, distance: f64) -> Vec<Mark> {
    // From afar the bands of two tracks side by side all but meet.
    let half = if distance > 650.0 { 4.6 } else { 2.6 };
    let network = &world.network;
    let mut meets: Vec<Vec<usize>> = vec![Vec::new(); network.blocks.list.len()];
    for node in network.nodes.values() {
        let ids = node.branches.iter();
        let mut around: Vec<usize> = ids.map(|b| network.blocks.of(b.leg.segment)).collect();
        around.sort_unstable();
        around.dedup();
        for block in &around {
            let others = around.iter().filter(|other| *other != block);
            meets[*block].extend(others);
        }
    }
    let mut hues: Vec<usize> = Vec::new();
    for others in &meets {
        // The blocks before this one have theirs.
        let taken: Vec<usize> = others
            .iter()
            .filter_map(|i| hues.get(*i).copied())
            .collect();
        let free = (0..FREE.len()).find(|hue| !taken.contains(hue));
        hues.push(free.unwrap_or(0));
    }
    let mut marks = Vec::new();
    for (block, hue) in network.blocks.list.iter().zip(hues) {
        let holder = |id| network.segments[id].holder;
        let is_closed = block.signalled && block.segments.iter().any(|id| holder(id).is_some());
        for id in &block.segments {
            let color = match (holder(id), block.signalled) {
                (Some(_), _) => HELD,
                (None, _) if is_closed => CLOSED,
                (None, true) => FREE[hue],
                (None, false) => OPEN,
            };
            marks.push(band(&network.segments[id], half, color));
        }
    }
    marks
}

/// How many seconds `train` has waited for track.
#[must_use]
pub fn waited(world: &World, train: &Train) -> u64 {
    (world.tick - train.held_since.min(world.tick)) / u64::from(TICKS_PER_SECOND)
}

/// What a train is doing.
#[must_use]
pub fn status(world: &World, train: &Train) -> (String, u32) {
    let next = train.route.get(train.next);
    let next = next.and_then(|stop| world.stations.get(&stop.station));
    let next = next.map_or("?", |station| station.name.as_str());
    if let Some(hold) = train.hold.filter(|_| train.waits()) {
        let other = hold.by.and_then(|id| world.trains.get(&id));
        let other = other.map_or("another train", |train| train.name.as_str());
        let at = hold.post.and_then(|post| world.network.signal(post));
        let at = at.map_or(String::new(), |signal| {
            format!(" at signal {}", signal.number)
        });
        let seconds = waited(world, train);
        let text = match hold.why {
            _ if train.locked => format!("Locked in{at} with {other}"),
            Why::Held => format!("Waits {seconds} s{at} for {other}"),
            Why::Oncoming => format!("Waits {seconds} s{at}, {other} comes"),
            Why::Closing => format!("Waits {seconds} s{at} to let {other} out"),
            Why::NoWay => format!("No track leads to {next}"),
            Why::Barred => format!("Signals close the way to {next}"),
        };
        let is_lost = train.locked || matches!(hold.why, Why::NoWay | Why::Barred);
        return (text, if is_lost { RED } else { BRASS });
    }
    match train.doing {
        Doing::Travelling => match train.refuge.and_then(|id| world.stations.get(&id)) {
            Some(back) => (format!("Goes back to {}", back.name), BRASS),
            None => (format!("On the way to {next}"), GREEN),
        },
        Doing::Standing { station, .. } => {
            let here = world.stations.get(&station);
            let here = here.map_or("a station", |station| station.name.as_str());
            if train.route.len() < 2 {
                (format!("Has no route yet, stands at {here}"), BRASS)
            } else if train.running {
                (format!("Loading at {here}"), GREEN)
            } else {
                (format!("Stopped at {here}"), FADED)
            }
        }
    }
}

/// The trains that call at the same stations.
pub struct Line {
    pub name: String,
    pub trains: Vec<TrainId>,
    /// Whether all its stations have two tracks, as doubling a line leaves them.
    pub is_double: bool,
    /// The last months together, and how many they are.
    pub sum: Month,
    pub months: usize,
}

impl Line {
    /// Units delivered a month.
    #[must_use]
    pub fn carried(&self) -> f64 {
        f64::from(self.sum.carried) / self.months.max(1) as f64
    }
}

/// The lines by what they carry, most first.
#[must_use]
pub fn lines(world: &World) -> Vec<Line> {
    let mut lines: BTreeMap<Vec<StationId>, Line> = BTreeMap::new();
    for (id, train) in &world.trains {
        let mut calls: Vec<StationId> = train.route.iter().map(|stop| stop.station).collect();
        calls.sort_unstable();
        calls.dedup();
        if calls.len() < 2 {
            continue;
        }
        let name = |id: &StationId| {
            let station = world.stations.get(id);
            station.map_or("?", |station| station.name.as_str())
        };
        let line = lines.entry(calls.clone()).or_insert_with(|| Line {
            name: match calls.as_slice() {
                [one, other] => format!("{} - {}", name(one), name(other)),
                [one, .., last] => {
                    let more = calls.len() - 2;
                    format!("{} - {} and {more} more", name(one), name(last))
                }
                _ => String::new(),
            },
            trains: Vec::new(),
            is_double: calls.iter().all(|id| {
                let station = world.stations.get(id);
                station.is_some_and(|station| station.platforms.len() > 1)
            }),
            sum: Month::default(),
            months: 0,
        });
        // The open month counts as long as there is no other.
        let (own, months) = match sum(&train.months, 3) {
            (_, 0) => (train.month, 1),
            all => all,
        };
        line.trains.push(*id);
        line.sum = line.sum.with(own);
        line.months = line.months.max(months);
    }
    let mut lines: Vec<Line> = lines.into_values().collect();
    lines.sort_by(|a, b| b.carried().total_cmp(&a.carried()));
    lines
}

/// What the whole company carried in the last months, the oldest first, the open one last.
#[must_use]
pub fn carried(world: &World) -> Vec<Month> {
    let past = world.months.iter().take(REMEMBERED - 1).rev();
    past.copied().chain([world.month]).collect()
}

/// A place trains wait at.
pub struct Queue {
    pub node: NodeId,
    pub name: String,
    /// Seconds waited there, by all trains, in this month and the last.
    pub seconds: u32,
}

/// Where trains waited longest, this month and the last.
#[must_use]
pub fn queues(world: &World, most: usize) -> Vec<Queue> {
    let mut seconds: BTreeMap<NodeId, u32> = BTreeMap::new();
    for (id, waited) in world.waits.iter().flatten() {
        *seconds.entry(*id).or_default() += waited;
    }
    let mut places: Vec<Queue> = seconds
        .into_iter()
        .filter_map(|(node, seconds)| {
            let place = world.network.nodes.get(&node)?;
            let near = world
                .stations
                .values()
                .min_by(|a, b| a.at.distance(place.at).total_cmp(&b.at.distance(place.at)));
            let near = near.map_or("the end of the line", |station| station.name.as_str());
            let signal = place.signals.iter().flatten().next();
            let name = match signal {
                Some(signal) => format!("Signal {}, near {near}", signal.number),
                None => format!("Near {near}"),
            };
            Some(Queue {
                node,
                name,
                seconds,
            })
        })
        .collect();
    places.sort_by_key(|place| std::cmp::Reverse(place.seconds));
    places.truncate(most);
    places
}
