//! Where things stand on a platform: the kit's units along the track, the house or the shelter behind them, and the places
//! people take there.
use glam::{DVec2, DVec3};
use railhead_sim::geometry::perp;
use railhead_sim::track::Segment;

use crate::models::{PLATFORM_ASIDE, PLATFORM_UNIT};

/// What a station keeps free of its platform at each end, for the ramp and the water tower.
pub const RAMP: f64 = 5.0;
pub const TOWER: f64 = 9.0;
/// The platform's floor over the track's bed.
const FLOOR: f64 = 1.32;
/// From a platform's middle to its edge, towards the track, as far as somebody goes.
pub const EDGE: f64 = 2.35;

/// A platform. A place on it is so far along, seen with the track on the right, and so far from its middle towards the track.
#[derive(Clone, Debug)]
pub struct Quay {
    segment: Segment,
    left: bool,
    pub from: f64,
    pub to: f64,
    /// How many units it has and how long each is.
    pub count: usize,
    pub unit: f64,
    /// Where the house or the shelter is.
    pub house: f64,
    pub is_first: bool,
}

impl Quay {
    /// The platform beside `segment`, on its left or its right; the station's first has the house.
    #[must_use]
    pub fn new(segment: &Segment, left: bool, is_first: bool) -> Self {
        let (from, to) = (RAMP, segment.length() - RAMP - TOWER);
        let count = ((to - from) / PLATFORM_UNIT).round().max(1.0);
        let unit = (to - from) / count;
        let middle = (count / 2.0).floor();
        // A shelter stands where two units meet, clear of their lamps.
        let house = from + unit * if is_first { middle + 0.5 } else { middle };
        Self {
            segment: segment.clone(),
            left,
            from,
            to,
            count: count as usize,
            unit,
            house,
            is_first,
        }
    }

    fn along(&self, along: f64) -> (f64, f64) {
        if self.left {
            (along, 1.0)
        } else {
            (self.segment.length() - along, -1.0)
        }
    }

    /// The way it runs `along` metres in.
    #[must_use]
    pub fn heading(&self, along: f64) -> DVec2 {
        let (along, sign) = self.along(along);
        self.segment.path.at(along).1 * sign
    }

    /// The bed of the track beside the place `along`, `aside` metres from the track's middle.
    #[must_use]
    pub fn beside(&self, along: f64, aside: f64) -> DVec3 {
        let (at, _) = self.segment.rails(self.along(along).0);
        let out = -perp(self.heading(along)) * aside;
        at + DVec3::new(out.x, 0.0, out.y)
    }

    /// The floor so far along and so far from the middle towards the track.
    #[must_use]
    pub fn floor(&self, along: f64, near: f64) -> DVec3 {
        self.beside(along, PLATFORM_ASIDE - near) + DVec3::Y * FLOOR
    }

    /// The way from the platform to its track.
    #[must_use]
    pub fn ahead(&self, along: f64) -> DVec2 {
        perp(self.heading(along))
    }

    /// How far along `at` is, and whether that is on the platform.
    #[must_use]
    pub fn find(&self, at: DVec2) -> (f64, bool) {
        let (along, off) = self.segment.path.nearest(at);
        let along = self.along(along).0;
        (along, off < 6.0 && (self.from..=self.to).contains(&along))
    }

    /// The door people come from and go to, on the floor.
    #[must_use]
    pub fn door(&self) -> DVec3 {
        self.floor(self.house, if self.is_first { -2.4 } else { -1.4 })
    }

    /// The places people wait at, the ones they like best first: near the door, not one behind the other.
    #[must_use]
    pub fn spots(&self, luck: impl Fn(usize) -> f64) -> Vec<(f64, f64)> {
        let columns = ((self.to - self.from - 2.0) / 1.25) as usize;
        let mut spots: Vec<(f64, (f64, f64))> = (0..columns * 3)
            .map(|index| {
                let (column, row) = (index / 3, index % 3);
                let shift = |salt: usize| luck(index * 7 + salt) - 0.5;
                let along =
                    self.from + 1.0 + 1.25 * (column as f64 + 0.33 * row as f64) + 0.7 * shift(0);
                let near = 1.05 - 0.95 * row as f64 + 0.5 * shift(1);
                let liking = (along - self.house).abs() * 0.55 + 26.0 * luck(index * 7 + 2);
                (liking, (along, near))
            })
            .filter(|(_, (along, near))| {
                // Clear of the benches, the barrels and the lamps by the fence, and of the house's columns.
                let place = (along - self.from).rem_euclid(self.unit) - self.unit / 2.0;
                let by_fence = *near < -0.6;
                let taken = (2.6..5.8).contains(&place)
                    || (-5.8..-3.6).contains(&place)
                    || place.abs() < 0.7;
                let house = (along - self.house).abs() < if self.is_first { 5.5 } else { 5.6 };
                !(by_fence && (taken || house)) && *along < self.to - 0.6
            })
            .collect();
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        spots.into_iter().map(|(_, spot)| spot).collect()
    }
}
