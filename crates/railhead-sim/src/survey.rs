//! What a stretch of track would be on the ground: its heights, its earthworks, its price, and
//! why it cannot be built.

use serde::{Deserialize, Serialize};

use crate::geometry::Path;
use crate::terrain::Terrain;

/// Money, in hundredths of a pound.
pub type Money = i64;

/// One pound.
pub const POUND: Money = 100;

/// The steepest gradient any track may have.
pub const MAX_GRADIENT: f64 = 0.04;
/// The gentlest gradient a player can ask the surveyor to keep to.
pub const MIN_GRADIENT: f64 = 0.005;
/// The tightest curve, as a radius in metres.
pub const MIN_RADIUS: f64 = 110.0;
/// The furthest one stretch may turn, in radians.
pub const MAX_TURN: f64 = 2.2;
/// The shortest and longest stretch laid at once, in metres.
pub const MIN_LENGTH: f64 = 20.0;
pub const MAX_LENGTH: f64 = 1600.0;
/// The deepest cutting and the highest embankment; more needs a tunnel or a bridge.
pub const MAX_EARTH: f64 = 12.0;
/// How far the map's edge track must stay.
const EDGE: f64 = 40.0;
/// How far apart the heights of a profile lie, at most.
const SPACING: f64 = 10.0;
/// Half the formation's width, and how far its banks run out for each metre of height.
pub const HALF_FORMATION: f64 = 4.0;
pub const BANK: f64 = 1.5;

const RAILS_PER_METRE: f64 = 45.0;
const EARTH_PER_CUBIC_METRE: f64 = 0.8;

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
    Water,
    OffTheMap,
    TrackInTheWay,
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
    TrainInTheWay,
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
    OnTheLine,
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
            Self::Water => write!(f, "Water: there are no bridges yet, go around"),
            Self::OffTheMap => write!(f, "The map ends here"),
            Self::TrackInTheWay => write!(f, "Other track is in the way: join it or keep clear"),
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
            Self::OnTheLine => write!(f, "The train must stand in a station first"),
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
    /// The deepest cutting and the highest embankment.
    pub deepest: f64,
    pub highest: f64,
}

/// What the ends of a track must meet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ends {
    pub start: Option<f64>,
    pub end: Option<f64>,
}

/// Surveys `path` over `land`, keeping to `limit` as its steepest gradient.
///
/// The heights are the ones that stay closest to the smoothed ground: the ground's highest
/// profile below it and its lowest profile above it that both keep to the gradient, met halfway.
/// No other profile of that gradient has a smaller greatest cut or fill.
///
/// # Errors
///
/// Why the track cannot be built.
pub fn survey(land: &Terrain, path: Path, limit: f64, ends: Ends) -> Result<Survey, Refusal> {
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
        if land.is_water(at) {
            return Err(Refusal::Water);
        }
        ground.push(land.height(at));
    }
    let smooth: Vec<f64> = (0..=steps)
        .map(|i| {
            let around = &ground[i.saturating_sub(2)..(i + 3).min(steps + 1)];
            around.iter().sum::<f64>() / around.len() as f64
        })
        .collect();
    let rise = limit * step;
    let (mut below, mut above) = (smooth.clone(), smooth);
    for i in 1..=steps {
        below[i] = below[i].min(below[i - 1] + rise);
        above[i] = above[i].max(above[i - 1] - rise);
    }
    for i in (0..steps).rev() {
        below[i] = below[i].min(below[i + 1] + rise);
        above[i] = above[i].max(above[i + 1] - rise);
    }
    let mut heights: Vec<f64> = below
        .iter()
        .zip(&above)
        .map(|(b, a)| 0.5 * (b + a))
        .collect();
    // Track that must meet other track bends towards it as steeply as it may.
    for (fixed, from_end) in [(ends.start, false), (ends.end, true)] {
        let Some(fixed) = fixed else { continue };
        for (i, height) in heights.iter_mut().enumerate() {
            let away = if from_end { steps - i } else { i } as f64;
            *height = height.clamp(fixed - rise * away, fixed + rise * away);
        }
    }
    if let (Some(start), Some(end)) = (ends.start, ends.end) {
        let needed = (end - start).abs() / length;
        if needed > limit + 1e-9 {
            return Err(Refusal::TooSteep {
                slope: needed,
                limit,
                depth: (end - start).abs(),
            });
        }
    }
    let (mut earth, mut deepest, mut highest) = (0.0, 0.0f64, 0.0f64);
    for (height, ground) in heights.iter().zip(&ground) {
        let fill = height - ground;
        deepest = deepest.max(-fill);
        highest = highest.max(fill);
        let depth = fill.abs();
        earth += depth * (2.0 * HALF_FORMATION + BANK * depth) * step;
    }
    let depth = deepest.max(highest);
    if depth > MAX_EARTH {
        let slope = climb(&ground, step);
        return Err(Refusal::TooSteep {
            slope: slope.max(limit),
            limit,
            depth,
        });
    }
    let price = (length * RAILS_PER_METRE + earth * EARTH_PER_CUBIC_METRE) * POUND as f64;
    Ok(Survey {
        path,
        profile: Profile { heights, step },
        price: price as Money,
        earth,
        deepest,
        highest,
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
            Refusal::Water
        );
    }
}
