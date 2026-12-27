//! What lies between two places: how high the ground stands in the straight way, how much of that a
//! tunnel would go through, and how far it is on the surface instead.
//!
//! It looks at the land coarsely, to settle places where the way matters. What a line really costs
//! only a [`crate::survey`] tells.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::DVec2;

use crate::terrain::{MAP_SIZE, Terrain};
use crate::tunnel::PORTAL;

/// The cells the way over the surface goes by, and how many of them it goes at once at most.
const CELL: f64 = 64.0;
const SIDE: usize = (MAP_SIZE / CELL) as usize;
const REACH: i64 = 3;
/// What cuttings and embankments even out between two cells, and how
/// far off the straight climb the ground between them may be.
const PACKED: f64 = 2.0;
const OFF: f64 = 9.0;
/// What a metre climbed is worth in metres of way.
const CLIMB: f64 = 10.0;
/// How far apart the straight way is looked at.
const PACE: f64 = 20.0;

/// The hill in the straight way between two places, in metres.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hill {
    /// How far it stands over the straight climb from one place to the other.
    pub height: f64,
    /// How much of the way lies so deep under it that a tunnel is the straight answer.
    pub under: f64,
}

/// The hill between `from` and `to`.
#[must_use]
pub fn between(land: &Terrain, from: DVec2, to: DVec2) -> Hill {
    let (low, high) = (land.height(from), land.height(to));
    let steps = (from.distance(to) / PACE).ceil().max(1.0) as usize;
    let mut hill = Hill::default();
    for step in 1..steps {
        let share = step as f64 / steps as f64;
        let over = land.height(from.lerp(to, share)) - (low + (high - low) * share);
        hill.height = hill.height.max(over);
        if over > PORTAL {
            hill.under += from.distance(to) / steps as f64;
        }
    }
    hill
}

/// How far it is from one place to every other on the surface, no steeper than a line may be.
pub struct Around {
    metres: Vec<f64>,
}

fn middle(cell: usize) -> DVec2 {
    let (column, row) = (cell % SIDE, cell / SIDE);
    DVec2::new(column as f64 + 0.5, row as f64 + 0.5) * CELL - DVec2::splat(MAP_SIZE / 2.0)
}

fn cell(at: DVec2) -> usize {
    let last = DVec2::splat((SIDE - 1) as f64);
    let place = ((at + DVec2::splat(MAP_SIZE / 2.0)) / CELL).clamp(DVec2::ZERO, last);
    place.y as usize * SIDE + place.x as usize
}

impl Around {
    #[must_use]
    pub fn from(land: &Terrain, from: DVec2, steepest: f64) -> Self {
        let height = |cell| {
            let sides = [DVec2::ZERO, DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y];
            let around = sides.map(|side| land.surface(middle(cell) + side * CELL / 3.0));
            around.iter().sum::<f64>() / around.len() as f64
        };
        let heights: Vec<f64> = (0..SIDE * SIDE).map(height).collect();
        let is_even = |here: usize, next: usize| {
            [0.25, 0.5, 0.75].into_iter().all(|share| {
                let ground = land.surface(middle(here).lerp(middle(next), share));
                let climb = heights[here] + (heights[next] - heights[here]) * share;
                (ground - climb).abs() < OFF
            })
        };
        let mut metres = vec![f64::INFINITY; SIDE * SIDE];
        let start = cell(from);
        metres[start] = 0.0;
        // Whole centimetres, which have an order.
        let mut queue = BinaryHeap::from([Reverse((0u64, start))]);
        while let Some(Reverse((gone, here))) = queue.pop() {
            let gone = gone as f64 / 100.0;
            if gone > metres[here] + 0.02 {
                continue;
            }
            for (right, down) in
                (-REACH..=REACH).flat_map(|x| (-REACH..=REACH).map(move |y| (x, y)))
            {
                let column = (here % SIDE) as i64 + right;
                let row = (here / SIDE) as i64 + down;
                let inside = 0..SIDE as i64;
                if !inside.contains(&column) || !inside.contains(&row) {
                    continue;
                }
                let next = row as usize * SIDE + column as usize;
                let far = CELL * ((right * right + down * down) as f64).sqrt();
                let climb = (heights[next] - heights[here]).abs();
                let then = gone + far + CLIMB * climb;
                if then < metres[next] && climb <= steepest * far + PACKED && is_even(here, next) {
                    metres[next] = then;
                    queue.push(Reverse(((then * 100.0) as u64, next)));
                }
            }
        }
        Self { metres }
    }

    /// The way to `at` with its climbs, in metres; infinite where no surface line leads.
    #[must_use]
    pub fn to(&self, at: DVec2) -> f64 {
        self.metres[cell(at)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ridge from north to south, 60 m high, with a gap far in the south.
    fn ridge() -> Terrain {
        Terrain::from_fn(-100.0, |at| {
            let gap = ((at.y - 1_000.0).abs() / 300.0).min(1.0);
            60.0 * gap * (1.0 - at.x.abs() / 300.0).max(0.0)
        })
    }

    #[test]
    fn a_ridge_is_a_hill_to_bore_and_a_long_way_round() {
        let land = ridge();
        let (west, east) = (DVec2::new(-800.0, 0.0), DVec2::new(800.0, 0.0));
        let hill = between(&land, west, east);
        assert!((hill.height - 60.0).abs() < 1.0, "{hill:?}");
        assert!((450.0..550.0).contains(&hill.under), "{hill:?}");
        let around = Around::from(&land, west, 0.04);
        assert!(
            (2_200.0..3_400.0).contains(&around.to(east)),
            "{}",
            around.to(east)
        );
        let beside = DVec2::new(-800.0, 1_600.0);
        assert!((1_590.0..1_750.0).contains(&around.to(beside)));
        assert_eq!(between(&land, west, beside), Hill::default());
    }
}
