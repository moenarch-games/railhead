//! What a stretch of track would be on the ground: its heights, its earthworks, its price, and
//! why it cannot be built.

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::bridge::{self, Bridge, Opening, Section};
use crate::geometry::Path;
use crate::terrain::Terrain;
use crate::tunnel::{self, Through, Tunnel};

/// Money, in hundredths of a pound.
pub type Money = i64;

/// One pound.
pub const POUND: Money = 100;

/// The steepest gradient any track may have.
pub const MAX_GRADIENT: f64 = 0.06;
/// The gentlest gradient a player can ask the surveyor to keep to.
pub const MIN_GRADIENT: f64 = 0.005;
/// The tightest curve, as a radius in metres.
pub const MIN_RADIUS: f64 = 110.0;
/// The furthest one stretch may turn, in radians.
pub const MAX_TURN: f64 = 2.2;
/// The shortest and longest stretch laid at once, in metres.
pub const MIN_LENGTH: f64 = 20.0;
pub const MAX_LENGTH: f64 = 1600.0;
/// The deepest cutting and the highest embankment; where the rails are higher a bridge carries them,
/// where they are deeper they run through a tunnel.
pub const MAX_EARTH: f64 = 12.0;
/// How far the map's edge track must stay.
const EDGE: f64 = 40.0;
/// How far apart the heights of a profile lie, at most.
const SPACING: f64 = 10.0;
/// Half the formation's width, and how far its banks run out for each metre of height.
pub const HALF_FORMATION: f64 = 4.0;
pub const BANK: f64 = 1.5;

/// What a metre of climbing there and back is held to be worth, in pounds, when a tunnel is weighed
/// against the open line: the steam some years of trains burn on it.
pub const CLIMB_WORTH: f64 = 400.0;
pub(crate) const RAILS_PER_METRE: f64 = 45.0;
pub(crate) const EARTH_PER_CUBIC_METRE: f64 = 0.8;

/// Why something cannot be built or done, in the player's terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Refusal {
    TooShort,
    TooLong,
    TooTight {
        radius: f64,
    },
    TurnsBack,
    /// The ground climbs `slope`; keeping to `limit` would need `depth` metres of earthworks.
    TooSteep {
        slope: f64,
        limit: f64,
        depth: f64,
    },
    /// A station's ground is under water.
    Water,
    /// A piece of track ends over water, short of the other bank.
    EndsInWater,
    /// The rails would be only `over` metres above the water.
    LowOverWater {
        over: f64,
    },
    BridgeTooHigh {
        height: f64,
    },
    /// Water too deep for piers is `span` metres wide here.
    SpanTooLong {
        span: f64,
    },
    BridgeTooTight {
        radius: f64,
        limit: f64,
    },
    /// Nothing joins or stands on a bridge.
    OnABridge,
    /// The rails would lie `depth` metres under the ground at the end of the track.
    EndsInHill {
        depth: f64,
    },
    /// A tunnel is asked for, but the rails are at most `depth` metres under the ground.
    TunnelTooShallow {
        depth: f64,
    },
    TunnelTooLong {
        length: f64,
    },
    TunnelTooTight {
        radius: f64,
    },
    /// The ground at a portal climbs `slope`.
    PortalTooSteep {
        slope: f64,
    },
    /// A tunnel would run under water, or its portal below the lakes' level.
    UnderWater,
    /// Nothing joins or stands in a tunnel.
    InATunnel,
    /// Only `apart` metres are between a tunnel's rails and those over it.
    TooNearTunnel {
        apart: f64,
    },
    ShaftInTheWay,
    OffTheMap,
    TrackInTheWay,
    /// It would cross other track at `angle` radians.
    CrossesTooFlat {
        angle: f64,
        least: f64,
    },
    /// Other track is crossed too near a junction, a signal, a station or a track's end.
    CrossesTooNear {
        needed: f64,
    },
    /// The rails would be only `over` metres above the track they cross.
    LowOverTrack {
        over: f64,
    },
    /// A support of the bridge above stands where the track would go.
    PierInTheWay,
    /// Track crosses here on the level.
    CrossingHere,
    BuildingInTheWay(String),
    JunctionFull,
    NoTrackHere,
    NotLevel {
        gradient: f64,
    },
    Curved,
    NoRoom {
        needed: f64,
    },
    StationHere,
    SignalHere,
    NoSignalHere,
    /// A second track there cannot have the signals it needs.
    NoSignals,
    /// Not so near a junction or a crossing.
    SignalTooNear {
        needed: f64,
    },
    /// A second track is there already.
    Doubled,
    /// No track runs beside this one.
    NoTrackBeside,
    TrainInTheWay,
    /// No train has anything to carry on this line.
    NothingCarried,
    /// The line would bring no more for it.
    NothingGained,
    TooExpensive {
        price: Money,
        cash: Money,
    },
    TooManyWagons {
        most: usize,
    },
    NoWagons,
    UnknownTrain,
    UnknownStation,
    ShortRoute,
    NoWay {
        from: String,
        to: String,
    },
    StationBusy,
    /// With another train there the trains could no longer all get past each other.
    Closes,
    OnTheLine,
    /// The train is moving.
    Moving,
    /// No station lies behind the train.
    NoWayBack,
    GameOver,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort => write!(f, "Too short: lay at least {MIN_LENGTH:.0} m"),
            Self::TooLong => write!(f, "Too long: lay at most {MAX_LENGTH:.0} m at once"),
            Self::TooTight { radius } => write!(
                f,
                "Too tight: a {radius:.0} m curve, the limit is {MIN_RADIUS:.0} m"
            ),
            Self::TurnsBack => write!(f, "Too tight: the track cannot turn back on itself"),
            Self::TooSteep {
                slope,
                limit,
                depth,
            } => write!(
                f,
                "Too steep: the ground climbs {:.1}%, the track may {:.1}% ({depth:.0} m of earth to move, the limit is {MAX_EARTH:.0} m)",
                slope * 100.0,
                limit * 100.0
            ),
            Self::Water => write!(f, "Water: a station needs dry ground"),
            Self::EndsInWater => write!(
                f,
                "Over water: a bridge is laid in one piece from bank to bank"
            ),
            Self::LowOverWater { over } => write!(
                f,
                "Too low: the rails would be {:.0} m over the water, a bridge needs {:.0} m; climb before the bank",
                over.max(0.0),
                bridge::CLEARANCE
            ),
            Self::BridgeTooHigh { height } => write!(
                f,
                "Too high: a bridge of {height:.0} m, the limit is {:.0} m",
                bridge::MAX_HEIGHT
            ),
            Self::SpanTooLong { span } => write!(
                f,
                "Too long a span: the water is too deep for piers over {span:.0} m, the limit is {:.0} m",
                bridge::MAX_SPAN
            ),
            Self::BridgeTooTight { radius, limit } => write!(
                f,
                "Too tight for a bridge: a {radius:.0} m curve, it needs {limit:.0} m here"
            ),
            Self::OnABridge => write!(f, "Not on a bridge: go to where the track is on the ground"),
            Self::EndsInHill { depth } => write!(
                f,
                "Ends in the hill, {depth:.0} m under the ground: a tunnel is laid in one piece from portal to portal"
            ),
            Self::TunnelTooShallow { depth } => write!(
                f,
                "Too shallow for a tunnel: {depth:.0} m under the ground, it needs {:.0} m over {:.0} m; a cutting will do",
                tunnel::PORTAL,
                tunnel::MIN_LENGTH
            ),
            Self::TunnelTooLong { length } => write!(
                f,
                "Too long a tunnel: {length:.0} m, the limit is {:.0} m",
                tunnel::MAX_LENGTH
            ),
            Self::TunnelTooTight { radius } => write!(
                f,
                "Too tight for a tunnel: a {radius:.0} m curve, it needs {:.0} m",
                tunnel::MIN_RADIUS
            ),
            Self::PortalTooSteep { slope } => write!(
                f,
                "Too steep for a portal: the ground there climbs {:.0}%, the limit is {:.0}%",
                slope * 100.0,
                tunnel::STEEPEST * 100.0
            ),
            Self::UnderWater => write!(f, "Under water: a tunnel stays under dry land"),
            Self::InATunnel => write!(f, "Not in a tunnel: go to where the track is in the open"),
            Self::TooNearTunnel { apart } => write!(
                f,
                "Too little ground between the tracks: {:.0} m, over a tunnel it takes {:.0} m",
                apart.abs(),
                tunnel::APART
            ),
            Self::ShaftInTheWay => write!(f, "A tunnel's shaft is in the way"),
            Self::OffTheMap => write!(f, "The map ends here"),
            Self::TrackInTheWay => write!(f, "Other track is in the way: join it or keep clear"),
            Self::CrossesTooFlat { angle, least } => write!(
                f,
                "Too flat a crossing: {:.0} degrees, it needs {:.0}",
                angle.to_degrees(),
                least.to_degrees()
            ),
            Self::CrossesTooNear { needed } => write!(
                f,
                "Too near a junction, a signal or a track's end: cross other track {needed:.0} m from it"
            ),
            Self::LowOverTrack { over } => write!(
                f,
                "Too low: the rails would be {:.0} m over the other track, trains need {:.0} m; begin the climb earlier",
                over.max(0.0),
                crate::crossing::OVER
            ),
            Self::PierInTheWay => write!(f, "A support of the bridge above is in the way"),
            Self::CrossingHere => write!(f, "Not on a crossing: go to plain track"),
            Self::BuildingInTheWay(name) => write!(f, "{name} is in the way"),
            Self::JunctionFull => write!(f, "No more track can join here"),
            Self::NoTrackHere => write!(f, "There is no track here"),
            Self::NotLevel { gradient } => write!(
                f,
                "Not level: the track climbs {:.1}% here, a station needs less than 1.0%",
                gradient * 100.0
            ),
            Self::Curved => write!(f, "A station needs straighter track"),
            Self::NoRoom { needed } => {
                write!(
                    f,
                    "No room: this needs {needed:.0} m of track without a junction"
                )
            }
            Self::StationHere => write!(f, "A station is here"),
            Self::SignalHere => write!(f, "A signal is here"),
            Self::NoSignalHere => write!(f, "There is no signal here"),
            Self::NoSignals => write!(f, "There is no room for the signals it needs"),
            Self::SignalTooNear { needed } => write!(
                f,
                "Too near a junction or a crossing: a signal stands {needed:.0} m from it, so that a train before it keeps clear"
            ),
            Self::Doubled => write!(f, "This track is double already"),
            Self::NoTrackBeside => write!(
                f,
                "No second track here: a crossover joins two tracks side by side"
            ),
            Self::NothingCarried => write!(f, "No train has anything to carry here"),
            Self::NothingGained => write!(f, "The line would bring no more for it"),
            Self::TrainInTheWay => write!(f, "A train is here"),
            Self::TooExpensive { price, cash } => write!(
                f,
                "Too expensive: £{} with £{} in hand",
                price / POUND,
                cash / POUND
            ),
            Self::TooManyWagons { most } => write!(f, "A train has at most {most} wagons"),
            Self::NoWagons => write!(f, "A train needs a wagon"),
            Self::UnknownTrain => write!(f, "This train is gone"),
            Self::UnknownStation => write!(f, "This station is gone"),
            Self::ShortRoute => write!(f, "A route needs two different stations"),
            Self::NoWay { from, to } => write!(f, "No track leads from {from} to {to}"),
            Self::StationBusy => write!(f, "Another train stands in the station"),
            Self::Closes => write!(
                f,
                "No room: the trains could not get past each other. Wait until one has left, or lay a loop or a second track"
            ),
            Self::OnTheLine => write!(f, "The train must stand in a station first"),
            Self::Moving => write!(f, "The train is moving"),
            Self::NoWayBack => write!(f, "No station lies behind the train"),
            Self::GameOver => write!(f, "The company is no more"),
        }
    }
}

/// The heights of a track, evenly spaced from its start to its end.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    heights: Vec<f64>,
    step: f64,
}

impl Profile {
    fn place(&self, along: f64) -> (usize, f64) {
        let place = (along / self.step).clamp(0.0, (self.heights.len() - 1) as f64);
        let index = (place as usize).min(self.heights.len() - 2);
        (index, place - index as f64)
    }

    /// The height of the rails `along` metres in.
    #[must_use]
    pub fn height(&self, along: f64) -> f64 {
        let (index, rest) = self.place(along);
        self.heights[index] + (self.heights[index + 1] - self.heights[index]) * rest
    }

    /// Rise over run `along` metres in, positive where the track climbs from start to end.
    #[must_use]
    pub fn gradient(&self, along: f64) -> f64 {
        let (index, _) = self.place(along);
        (self.heights[index + 1] - self.heights[index]) / self.step
    }

    #[must_use]
    pub fn steepest(&self) -> f64 {
        self.heights
            .windows(2)
            .map(|pair| ((pair[1] - pair[0]) / self.step).abs())
            .fold(0.0, f64::max)
    }

    /// The metres a train climbs on its way there and back.
    #[must_use]
    pub fn climb(&self) -> f64 {
        self.heights
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .sum()
    }

    /// The profile whose height `along` metres in is `height(along)`.
    #[must_use]
    pub fn sampled(length: f64, height: impl Fn(f64) -> f64) -> Self {
        let steps = steps(length);
        let step = length / steps as f64;
        Self {
            heights: (0..=steps).map(|i| height(step * i as f64)).collect(),
            step,
        }
    }

    /// The profile of the part from `from` to `to`.
    #[must_use]
    pub fn part(&self, from: f64, to: f64) -> Self {
        Self::sampled(to - from, |along| self.height(from + along))
    }
}

fn steps(length: f64) -> usize {
    (length / SPACING).ceil().max(1.0) as usize
}

/// A track that can be built.
#[derive(Clone, Debug)]
pub struct Survey {
    pub path: Path,
    pub profile: Profile,
    pub price: Money,
    /// Earth moved, in cubic metres.
    pub earth: f64,
    /// The deepest cutting, tunnels apart, and the highest embankment.
    pub deepest: f64,
    pub highest: f64,
    pub bridges: Vec<Bridge>,
    /// The part of the price the bridges cost.
    pub bridge_price: Money,
    pub tunnels: Vec<Tunnel>,
    pub tunnel_price: Money,
}

impl Survey {
    /// The rails' place and the way they run, `along` metres in.
    #[must_use]
    pub fn rails(&self, along: f64) -> (DVec3, DVec3) {
        rails(&self.path, &self.profile, along)
    }

    /// Whether the place `along` metres in is in a tunnel.
    #[must_use]
    pub fn is_tunnel(&self, along: f64) -> bool {
        self.tunnels.iter().any(|tunnel| tunnel.holds(along))
    }

    /// What tells which of two ways through a hill is the better one.
    #[must_use]
    pub fn burden(&self) -> f64 {
        self.price as f64 / POUND as f64 + CLIMB_WORTH * self.profile.climb()
    }
}

/// The rails' place, x east, y up, z south, and the direction travelled, `along` metres in.
#[must_use]
pub fn rails(path: &Path, profile: &Profile, along: f64) -> (DVec3, DVec3) {
    let (at, direction) = path.at(along);
    let slope = DVec3::new(direction.x, profile.gradient(along), direction.y);
    (
        DVec3::new(at.x, profile.height(along), at.y),
        slope.normalize(),
    )
}

/// What the ends of a track must meet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ends {
    pub start: Option<f64>,
    pub end: Option<f64>,
}

/// What track that is crossed asks of the rails that cross it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pin {
    /// The rails meet others at `height`, `along` metres in.
    Level { along: f64, height: f64 },
    /// From `opening.from` to `opening.to` the rails are at least at `height` on a bridge
    /// without a support.
    Over { opening: Opening, height: f64 },
}

/// How high between the lowest and the highest sensible profile the surveyor tries to go.
const TRIES: [f64; 4] = [0.5, 0.7, 0.85, 1.0];

/// Surveys `path` over `land`, keeping to `limit` as its steepest gradient. Bridges carry it over
/// water and where it is too high for an embankment.
///
/// The heights lie between the ground's highest profile below it and its lowest profile above it
/// that both keep to the gradient, high enough over water. Of a few such profiles the cheapest is
/// taken, and weighed against a few that go through the hills instead of over them.
///
/// # Errors
///
/// Why the track cannot be built.
pub fn survey(land: &Terrain, path: Path, limit: f64, ends: Ends) -> Result<Survey, Refusal> {
    survey_across(land, path, limit, ends, &[], Through::Auto)
}

/// Two tracks crossed on the level may differ this much in height where the way between them is
/// too short to climb it: the crossing is packed up to both.
const LEVEL_SLACK: f64 = 0.05;

/// Surveys `path` as [`survey`] does where it crosses other track, which `pins` tell of.
///
/// # Errors
///
/// Why the track cannot be built.
pub fn survey_across(
    land: &Terrain,
    path: Path,
    limit: f64,
    ends: Ends,
    pins: &[Pin],
    through: Through,
) -> Result<Survey, Refusal> {
    let length = path.length();
    if length < MIN_LENGTH {
        return Err(Refusal::TooShort);
    }
    if length > MAX_LENGTH {
        return Err(Refusal::TooLong);
    }
    if path.tightest_radius() < MIN_RADIUS {
        return Err(Refusal::TooTight {
            radius: path.tightest_radius(),
        });
    }
    if path.turn() > MAX_TURN {
        return Err(Refusal::TurnsBack);
    }
    let steps = steps(length);
    let step = length / steps as f64;
    let mut ground = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let at = path.at(step * i as f64).0;
        if !Terrain::contains(at, EDGE) {
            return Err(Refusal::OffTheMap);
        }
        ground.push(land.height(at));
    }
    // The places whose height is given: from index to index, for a crossing lies between two,
    // and how far along it is.
    let mut fixed: Vec<(usize, usize, f64, f64)> = Vec::new();
    fixed.extend(ends.start.map(|height| (0, 0, height, 0.0)));
    for pin in pins {
        if let Pin::Level { along, height } = pin {
            let place = along / step;
            let last = (place.ceil() as usize).min(steps);
            fixed.push((place.floor() as usize, last, *height, *along));
        }
    }
    fixed.extend(ends.end.map(|height| (steps, steps, height, length)));
    fixed.sort_by(|a, b| a.3.total_cmp(&b.3));
    for pair in fixed.windows(2) {
        let (climb, apart) = ((pair[1].2 - pair[0].2).abs(), pair[1].3 - pair[0].3);
        if climb > limit * apart + LEVEL_SLACK {
            return Err(Refusal::TooSteep {
                slope: climb / apart.max(step),
                limit,
                depth: climb,
            });
        }
    }
    let openings: Vec<Opening> = pins
        .iter()
        .filter_map(|pin| match pin {
            Pin::Over { opening, .. } => Some(*opening),
            Pin::Level { .. } => None,
        })
        .collect();
    if openings
        .iter()
        .any(|opening| opening.from < step || opening.to > length - step)
    {
        return Err(Refusal::CrossesTooNear { needed: 2.0 * step });
    }
    let rise = limit * step;
    // The highest profile nowhere over `heights`, and the lowest nowhere under them.
    let settle = |heights: &mut [f64]| {
        for i in 1..=steps {
            heights[i] = heights[i].min(heights[i - 1] + rise);
        }
        for i in (0..steps).rev() {
            heights[i] = heights[i].min(heights[i + 1] + rise);
        }
    };
    let lift = |heights: &mut [f64]| {
        for i in 1..=steps {
            heights[i] = heights[i].max(heights[i - 1] - rise);
        }
        for i in (0..steps).rev() {
            heights[i] = heights[i].max(heights[i + 1] - rise);
        }
    };
    let level = land.water_level();
    let over_water = level + bridge::CLEARANCE;
    // Over water the track means to go level from bank to bank, not down to the water.
    let mut bed = ground.clone();
    let mut i = 0;
    while i <= steps {
        if ground[i] >= level {
            i += 1;
            continue;
        }
        let first = i;
        while i <= steps && ground[i] < level {
            i += 1;
        }
        let banks = [first.checked_sub(1), (i <= steps).then_some(i)];
        let [before, after] = banks.map(|bank| bank.map(|bank| ground[bank]));
        let from = before.or(after).unwrap_or(over_water);
        let to = after.unwrap_or(from);
        for (place, height) in bed[first..i].iter_mut().enumerate() {
            let share = (place + 1) as f64 / (i - first + 1) as f64;
            *height = (from + (to - from) * share).max(over_water);
        }
    }
    let mut below: Vec<f64> = (0..=steps)
        .map(|i| {
            let around = i.saturating_sub(2)..(i + 3).min(steps + 1);
            let count = around.len() as f64;
            bed[around].iter().sum::<f64>() / count
        })
        .collect();
    let smooth = below.clone();
    let mut above = below.clone();
    settle(&mut below);
    lift(&mut above);
    // The lowest the rails may be, if they may be `deep` metres under the ground.
    let floor = |deep: f64| {
        let mut least: Vec<f64> = (0..=steps)
            .map(|i| {
                if ground[i] < level {
                    over_water
                } else {
                    ground[i] - deep
                }
            })
            .collect();
        for pin in pins {
            if let Pin::Over { opening, height } = pin {
                let from = (opening.from / step).floor() as usize;
                let to = ((opening.to / step).ceil() as usize).min(steps);
                for least in &mut least[from..=to] {
                    *least = least.max(*height);
                }
            }
        }
        lift(&mut least);
        least
    };
    let finish = |mut heights: Vec<f64>, least: &[f64], through: Through| {
        for (height, least) in heights.iter_mut().zip(least) {
            *height = height.max(*least);
        }
        // Track that must meet other track bends towards it as steeply as it may.
        for (first, last, fixed, _) in &fixed {
            for (i, height) in heights.iter_mut().enumerate() {
                let away = (first.saturating_sub(i) + i.saturating_sub(*last)) as f64;
                *height = height.clamp(fixed - rise * away, fixed + rise * away);
            }
        }
        let low = pins.iter().find_map(|pin| {
            let Pin::Over { opening, height } = pin else {
                return None;
            };
            let along = 0.5 * (opening.from + opening.to);
            let over = heights[(along / step).round() as usize] - height;
            (over < -0.05).then_some(Refusal::LowOverTrack {
                over: over + crate::crossing::OVER,
            })
        });
        match low {
            Some(refusal) => Err(refusal),
            None => build(land, &path, &ground, heights, limit, &openings, through),
        }
    };

    let mut best: Result<Survey, Refusal> = Err(Refusal::NoTrackHere);
    let least = floor(MAX_EARTH);
    let open = if through == Through::Tunnel {
        &[][..]
    } else {
        &TRIES
    };
    for (index, share) in open.iter().enumerate() {
        let heights = (0..=steps)
            .map(|i| below[i] + (above[i] - below[i]) * share)
            .collect();
        let survey = finish(heights, &least, Through::Open);
        let better = match (&survey, &best) {
            (Ok(new), Ok(old)) => new.price < old.price,
            (Ok(_), Err(_)) => true,
            (Err(_), _) => index == 0,
        };
        if better {
            best = survey;
        }
    }
    // Only where the lowest line of all is deep in the ground is there a hill to go through.
    let is_hilly = || (0..=steps).any(|i| ground[i] - below[i] > tunnel::PORTAL);
    if through == Through::Open || (through == Through::Auto && !is_hilly()) {
        return best;
    }
    // Through the hill: as the lowest line goes, ever more level, a little nearer to the ground,
    // and straight from end to end.
    let least = floor(f64::INFINITY);
    let level_at = |share: f64| {
        let mut heights = smooth.clone();
        let rise = rise * share;
        for i in 1..=steps {
            heights[i] = heights[i].min(heights[i - 1] + rise);
        }
        for i in (0..steps).rev() {
            heights[i] = heights[i].min(heights[i + 1] + rise);
        }
        heights
    };
    let ends = [
        fixed.first().map_or(smooth[0], |place| place.2),
        fixed.last().map_or(smooth[steps], |place| place.2),
    ];
    let straight = |i: usize| ends[0] + (ends[1] - ends[0]) * i as f64 / steps as f64;
    let nearer = |i: usize| below[i] + (above[i] - below[i]) * 0.25;
    let mut ways = vec![
        below.clone(),
        level_at(0.5),
        level_at(0.1),
        (0..=steps).map(nearer).collect(),
    ];
    if (ends[1] - ends[0]).abs() <= limit * length {
        ways.push((0..=steps).map(straight).collect());
    }
    let mut bored: Result<Survey, Refusal> = Err(Refusal::NoTrackHere);
    for (index, heights) in ways.into_iter().enumerate() {
        let survey = finish(heights, &least, through);
        let better = match (&survey, &bored) {
            (Ok(new), Ok(old)) => new.burden() < old.burden(),
            (Ok(_), Err(_)) => true,
            (Err(new), Err(old)) => index == 0 || (is_of_tunnel(new) && !is_of_tunnel(old)),
            (Err(_), Ok(_)) => false,
        };
        if better {
            bored = survey;
        }
    }
    match (best, bored) {
        (Ok(open), Ok(bored)) if open.burden() <= bored.burden() => Ok(open),
        (_, Ok(bored)) => Ok(bored),
        (Ok(open), Err(_)) => Ok(open),
        // The hill is too much for a cutting: why no tunnel goes through it says more.
        (Err(Refusal::TooSteep { .. }), Err(why)) if is_of_tunnel(&why) => Err(why),
        (Err(_), Err(why)) if through == Through::Tunnel => Err(why),
        (Err(why), Err(_)) => Err(why),
    }
}

/// Whether the reason is one that only a tunnel has.
fn is_of_tunnel(refusal: &Refusal) -> bool {
    matches!(
        refusal,
        Refusal::TunnelTooLong { .. }
            | Refusal::TunnelTooTight { .. }
            | Refusal::PortalTooSteep { .. }
            | Refusal::UnderWater
    )
}

/// Surveys `path` for a platform: level, and all of it on the ground.
///
/// # Errors
///
/// Why it cannot be built.
pub fn survey_level(land: &Terrain, path: Path) -> Result<Survey, Refusal> {
    let count = steps(path.length());
    let mut places = (0..=count).map(|i| path.at(path.length() * i as f64 / count as f64).0);
    if places.any(|at| land.is_water(at)) {
        return Err(Refusal::Water);
    }
    let survey = survey_across(land, path, 0.0, Ends::default(), &[], Through::Open)?;
    match survey.bridges.first() {
        None => Ok(survey),
        Some(bridge) => Err(Refusal::TooSteep {
            slope: bridge.height / bridge.length().max(1.0),
            limit: 0.0,
            depth: bridge.height,
        }),
    }
}

/// The track along `path` with its rails at `heights` over the `ground`.
fn build(
    land: &Terrain,
    path: &Path,
    ground: &[f64],
    heights: Vec<f64>,
    limit: f64,
    openings: &[Opening],
    through: Through,
) -> Result<Survey, Refusal> {
    let water_level = land.water_level();
    let length = path.length();
    let last = heights.len() - 1;
    let step = length / last as f64;
    let too_deep = |depth| Refusal::TooSteep {
        slope: climb(ground, step).max(limit),
        limit,
        depth,
    };
    let (tunnels, bored) = tunnel::Section {
        land,
        path,
        step,
        ground,
        rails: &heights,
        through,
    }
    .tunnels()?;
    let is_in = |index: usize| {
        let along = step * index as f64;
        tunnels.iter().any(|tunnel| tunnel.holds(along))
    };
    let cut = (0..=last).filter(|index| !is_in(*index));
    let deepest = cut
        .map(|index| ground[index] - heights[index])
        .fold(0.0, f64::max);
    if deepest > MAX_EARTH {
        return Err(too_deep(deepest));
    }
    for end in [0, last] {
        if ground[end] < water_level {
            return Err(Refusal::EndsInWater);
        }
        if heights[end] - ground[end] > MAX_EARTH {
            return Err(too_deep(heights[end] - ground[end]));
        }
    }
    let section = Section {
        step,
        ground,
        rails: &heights,
        water_level,
        openings,
    };
    let (bridges, spanned) = section.bridges(path)?;
    let (mut earth, mut highest) = (0.0, 0.0f64);
    for (i, (rails, ground)) in heights.iter().zip(ground).enumerate() {
        let along = step * i as f64;
        if is_in(i) || bridges.iter().any(|bridge| bridge.holds(along)) {
            continue;
        }
        let fill = rails - ground;
        highest = highest.max(fill);
        let depth = fill.abs();
        earth += depth * (2.0 * HALF_FORMATION + BANK * depth) * step;
    }
    let price =
        (length * RAILS_PER_METRE + earth * EARTH_PER_CUBIC_METRE + spanned + bored) * POUND as f64;
    Ok(Survey {
        path: path.clone(),
        profile: Profile { heights, step },
        price: price as Money,
        earth,
        deepest,
        highest,
        bridges,
        bridge_price: (spanned * POUND as f64) as Money,
        tunnels,
        tunnel_price: (bored * POUND as f64) as Money,
    })
}

/// The steepest climb of the ground over a hundred metres or so.
fn climb(ground: &[f64], step: f64) -> f64 {
    let window = ((100.0 / step) as usize).clamp(1, ground.len() - 1);
    ground
        .windows(window + 1)
        .map(|part| (part[window] - part[0]).abs() / (step * window as f64))
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    fn hill(slope: f64) -> Terrain {
        Terrain::from_fn(-100.0, move |at| (at.x * slope).clamp(0.0, 60.0))
    }

    fn along_x(from: f64, to: f64) -> Path {
        Path::straight(DVec2::new(from, 0.0), DVec2::new(to, 0.0)).unwrap()
    }

    #[test]
    fn level_ground_costs_only_the_rails() {
        let survey = survey(&hill(0.0), along_x(0.0, 1000.0), 0.02, Ends::default()).unwrap();
        assert_eq!(survey.price, 45_000 * POUND);
        assert_eq!(survey.profile.steepest(), 0.0);
    }

    #[test]
    fn a_gentler_line_moves_more_earth() {
        let land = hill(0.03);
        let steep = survey(&land, along_x(-200.0, 500.0), 0.04, Ends::default()).unwrap();
        let gentle = survey(&land, along_x(-200.0, 500.0), 0.02, Ends::default()).unwrap();
        assert!(gentle.price > steep.price);
        assert!(steep.profile.steepest() <= 0.04 + 1e-9);
        assert!(gentle.profile.steepest() <= 0.02 + 1e-9);
    }

    #[test]
    fn an_illegal_gradient_is_refused() {
        let refusal =
            survey(&hill(0.12), along_x(-100.0, 500.0), 0.04, Ends::default()).unwrap_err();
        let Refusal::TooSteep {
            slope,
            limit,
            depth,
        } = refusal
        else {
            panic!("{refusal:?}");
        };
        assert!((slope - 0.12).abs() < 0.01 && limit == 0.04 && depth > MAX_EARTH);
        let ends = Ends {
            start: Some(0.0),
            end: Some(10.0),
        };
        assert!(matches!(
            survey(&hill(0.0), along_x(0.0, 100.0), 0.04, ends),
            Err(Refusal::TooSteep { .. })
        ));
    }

    #[test]
    fn a_tight_curve_and_water_are_refused() {
        let tight =
            Path::between(DVec2::ZERO, Some(DVec2::X), DVec2::new(60.0, 60.0), None).unwrap();
        assert!(matches!(
            survey(&hill(0.0), tight, 0.04, Ends::default()),
            Err(Refusal::TooTight { .. })
        ));
        let lake = Terrain::from_fn(0.0, |at| if at.x > 200.0 { -5.0 } else { 5.0 });
        assert_eq!(
            survey(&lake, along_x(0.0, 300.0), 0.04, Ends::default()).unwrap_err(),
            Refusal::EndsInWater
        );
        assert_eq!(
            survey_level(&lake, along_x(150.0, 300.0)).unwrap_err(),
            Refusal::Water
        );
    }
}
