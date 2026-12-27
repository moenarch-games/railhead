//! A range of hills across the map, with one gap in it and one saddle.
//!
//! worldgen's regional relief has hills everywhere and a barrier nowhere: a line always finds an easy
//! way somewhere. The range gives every map a question instead: through the gap, over the saddle or
//! under the hill. What lies beyond it is worth the trouble (`places`).

use glam::DVec2;

use crate::geometry::{perp, turned};
use crate::hash::Scatter;
use crate::terrain::{SIDE, Terrain};

/// How far from the map's middle it runs: the smaller part of the land lies beyond it.
const AWAY: (f64, f64) = (250.0, 700.0);
/// How high it stands over the land, and how far its foot is from its crest.
const HEIGHT: (f64, f64) = (44.0, 66.0);
const HALF_WIDTH: (f64, f64) = (250.0, 340.0);
/// How far along it from the map's middle the gap and the saddle may be, and how far from each other.
const PLACED: f64 = 1_150.0;
const APART: f64 = 800.0;
/// How far the gap and the saddle reach to each side, and how much of the height they take.
const GAP: (f64, f64) = (330.0, 0.94);
const SADDLE: (f64, f64) = (380.0, 0.45);

/// Where the range runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// The way it runs, and the middle of its course.
    along: DVec2,
    middle: DVec2,
    phases: [f64; 2],
    height: f64,
    half: f64,
    gap: f64,
    saddle: f64,
}

/// One in the middle, nothing at one and beyond, and smooth.
fn bump(at: f64) -> f64 {
    let rest = (1.0 - at * at).max(0.0);
    rest * rest
}

impl Range {
    fn of(seed: u64) -> Self {
        let mut scatter = Scatter::new(seed, 0x7a11);
        let along = turned(DVec2::X, scatter.between(0.0, std::f64::consts::TAU));
        let turn = |scatter: &mut Scatter| scatter.between(0.0, std::f64::consts::TAU);
        let gap = scatter.between(-PLACED, PLACED);
        // The saddle has what is left on both sides of the gap to be in.
        let below = (gap - APART + PLACED).max(0.0);
        let above = (PLACED - gap - APART).max(0.0);
        let place = scatter.between(0.0, below + above);
        let saddle = if place < below {
            place - PLACED
        } else {
            gap + APART + place - below
        };
        Self {
            along,
            middle: perp(along) * scatter.between(AWAY.0, AWAY.1),
            phases: [turn(&mut scatter), turn(&mut scatter)],
            height: scatter.between(HEIGHT.0, HEIGHT.1),
            half: scatter.between(HALF_WIDTH.0, HALF_WIDTH.1),
            gap,
            saddle,
        }
    }

    /// How far along the range `at` lies, and how far beyond its crest: below zero on the near side.
    #[must_use]
    pub fn place(&self, at: DVec2) -> (f64, f64) {
        let off = at - self.middle;
        let along = off.dot(self.along);
        let bend = 110.0 * libm::sin(along / 520.0 + self.phases[0])
            + 45.0 * libm::sin(along / 210.0 + self.phases[1]);
        (along, off.dot(perp(self.along)) - bend)
    }

    /// How far its foot is from its crest.
    #[must_use]
    pub fn half_width(&self) -> f64 {
        self.half
    }

    /// How much it adds to the land at `at`.
    fn rise(&self, at: DVec2) -> f64 {
        let (along, beyond) = self.place(at);
        let crest = 0.88 + 0.12 * libm::sin(along / 330.0 + self.phases[1]);
        let gap = 1.0 - GAP.1 * bump((along - self.gap) / GAP.0);
        let saddle = 1.0 - SADDLE.1 * bump((along - self.saddle) / SADDLE.0);
        self.height * crest * gap * saddle * bump(beyond / self.half)
    }
}

/// Raises the range of `seed` on `heights`, which stay whole multiples of `step`.
pub fn raise(seed: u64, heights: &mut [f32], step: f32) -> Range {
    let range = Range::of(seed);
    for (index, height) in heights.iter_mut().enumerate() {
        let rise = range.rise(Terrain::sample_position(index % SIDE, index / SIDE));
        if rise > 0.0 {
            *height = ((*height + rise as f32) / step).round() * step;
        }
    }
    range
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_has_a_gap_and_a_saddle_apart_from_each_other() {
        for seed in 1..=60 {
            let range = Range::of(seed);
            assert!(
                (range.gap - range.saddle).abs() >= APART - 1e-6,
                "{range:?}"
            );
            assert!(range.gap.abs() <= PLACED && range.saddle.abs() <= PLACED);
            // The crest where the bends put it.
            let crest = |along: f64| {
                let on = range.middle + range.along * along;
                let (_, beyond) = range.place(on);
                range.rise(on - perp(range.along) * beyond)
            };
            assert!(crest(range.gap) < 0.1 * range.height);
            assert!(crest(range.saddle) < 0.6 * range.height);
            assert!(crest(range.saddle) > 2.0 * crest(range.gap));
        }
    }
}
