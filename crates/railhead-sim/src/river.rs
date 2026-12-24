//! A river from one edge of the map to the other, cut into the generated land.
//!
//! worldgen's regional relief has no rivers yet (worldgen#181); until it has, this small stand-in
//! gives every map a valley to cross. The river stands at the lakes' level, so where it goes
//! through high ground it runs in a deep valley.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::DVec2;

use crate::geometry::perp;
use crate::hash::Scatter;
use crate::terrain::{MAP_SIZE, SIDE, Terrain};

/// Land samples between two places the river may go through.
const STRIDE: usize = 16;
const PLACES: usize = (SIDE - 1) / STRIDE + 1;
/// Half the water's width where it is narrowest and widest, and how deep it is, in metres.
const HALF_WIDTH: (f64, f64) = (22.0, 48.0);
const DEPTH: (f64, f64) = (4.0, 8.0);
/// How far the valley's floor lies over the water, how wide it is beside the widest river, and the slope
/// of the valley's sides.
const FLOOR: f64 = 2.0;
const MEADOW: f64 = 14.0;
const SIDES: f64 = 0.24;

/// The way of the river: the easiest from one edge to the opposite one, along low ground and not
/// far from the map's middle.
fn course(scatter: &mut Scatter, heights: &[f32], level: f64) -> Vec<DVec2> {
    let place = |cell: usize| {
        let (column, row) = (cell % PLACES, cell / PLACES);
        Terrain::sample_position(column * STRIDE, row * STRIDE)
    };
    // Some luck in the ground, so that it winds where the land is level.
    let costs: Vec<u64> = (0..PLACES * PLACES)
        .map(|cell| {
            let (column, row) = (cell % PLACES, cell / PLACES);
            let high = f64::from(heights[row * STRIDE * SIDE + column * STRIDE]) - level;
            let climb = high.max(0.0) / 14.0;
            let outside = (place(cell).abs().max_element() - 700.0).max(0.0) / 250.0;
            let ground = 1.0 + climb * climb + 1.6 * scatter.unit();
            (100.0 * (ground + outside * outside)) as u64
        })
        .collect();
    let run = |across: bool| -> (u64, Vec<DVec2>) {
        // `across` runs from west to east, otherwise from north to south.
        let cell = |step: usize, aside: usize| {
            if across {
                aside * PLACES + step
            } else {
                step * PLACES + aside
            }
        };
        let last = PLACES - 1;
        let mut best = vec![(u64::MAX, usize::MAX); PLACES * PLACES];
        let mut queue = BinaryHeap::new();
        for aside in last / 4..=last - last / 4 {
            let start = cell(0, aside);
            best[start] = (costs[start], usize::MAX);
            queue.push(Reverse((costs[start], start)));
        }
        while let Some(Reverse((cost, at))) = queue.pop() {
            if cost > best[at].0 {
                continue;
            }
            let (column, row) = (at % PLACES, at / PLACES);
            let step = if across { column } else { row };
            if step == last {
                let mut way = vec![place(at)];
                let mut from = best[at].1;
                while from != usize::MAX {
                    way.push(place(from));
                    from = best[from].1;
                }
                way.reverse();
                return (cost, way);
            }
            for (right, down) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let (x, y) = (column as i64 + right, row as i64 + down);
                let inside = 0..PLACES as i64;
                if !inside.contains(&x) || !inside.contains(&y) {
                    continue;
                }
                let next = y as usize * PLACES + x as usize;
                let far = if right != 0 && down != 0 { 14 } else { 10 };
                let cost = cost + costs[next] * far / 10;
                if cost < best[next].0 {
                    best[next] = (cost, at);
                    queue.push(Reverse((cost, next)));
                }
            }
        }
        unreachable!("every place can be reached")
    };
    let (west, north) = (run(true), run(false));
    let mut way = if west.0 <= north.0 { west.1 } else { north.1 };
    // Corners are cut until the way is round.
    for _ in 0..4 {
        let mut round = vec![way[0]];
        for pair in way.windows(2) {
            round.push(pair[0].lerp(pair[1], 0.25));
            round.push(pair[0].lerp(pair[1], 0.75));
        }
        round.push(way[way.len() - 1]);
        way = round;
    }
    wind(scatter, &way)
}

/// Lets the way swing from side to side, by more and by less.
fn wind(scatter: &mut Scatter, way: &[DVec2]) -> Vec<DVec2> {
    let mut phase = scatter.between(0.0, std::f64::consts::TAU);
    let (mut wave, mut swing) = (0.0, 0.0);
    let mut left = 0.0;
    let last = way.len() - 1;
    (0..=last)
        .map(|index| {
            let along = way[(index + 1).min(last)] - way[index.saturating_sub(1)];
            let gone = way[index].distance(way[index.saturating_sub(1)]);
            left -= gone;
            if left <= 0.0 {
                wave = scatter.between(420.0, 900.0);
                left = wave;
            }
            // The swing follows the wave, so that a new one makes no corner.
            swing += (wave * 0.11 - swing) * (gone / 160.0).min(1.0);
            phase += std::f64::consts::TAU * gone / wave;
            way[index] + perp(along.normalize_or(DVec2::X)) * swing * libm::sin(phase)
        })
        .collect()
}

/// Cuts the river of `seed` into `heights`, which stay whole multiples of `step`.
pub fn carve(seed: u64, heights: &mut [f32], level: f64, step: f32) {
    let mut scatter = Scatter::new(seed, 0x21f3);
    let way = course(&mut scatter, heights, level);
    // How wide and deep it is changes slowly along the way.
    let knots: Vec<(f64, f64)> = (0..way.len() / 24 + 2)
        .map(|_| {
            (
                scatter.between(HALF_WIDTH.0, HALF_WIDTH.1),
                scatter.between(DEPTH.0, DEPTH.1),
            )
        })
        .collect();
    let shape = |index: usize| {
        let (knot, rest) = (index / 24, (index % 24) as f64 / 24.0);
        let mix = |a: f64, b: f64| a + (b - a) * rest;
        let (a, b) = (knots[knot], knots[knot + 1]);
        (mix(a.0, b.0), mix(a.1, b.1))
    };
    let cell = MAP_SIZE / (SIDE - 1) as f64;
    let reach = 560.0;
    // Of every sample the nearest part of the river: the distance squared, and which it is.
    let mut nearest = vec![(f64::INFINITY, 0usize); SIDE * SIDE];
    for (index, pair) in way.windows(2).enumerate() {
        let (from, along) = (pair[0], pair[1] - pair[0]);
        let square = along.length_squared();
        let low = ((pair[0].min(pair[1]) - reach + MAP_SIZE / 2.0) / cell).max(DVec2::ZERO);
        let high = ((pair[0].max(pair[1]) + reach + MAP_SIZE / 2.0) / cell)
            .min(DVec2::splat((SIDE - 1) as f64));
        for row in low.y as usize..=high.y as usize {
            for column in low.x as usize..=high.x as usize {
                let at = Terrain::sample_position(column, row);
                let share = ((at - from).dot(along) / square).clamp(0.0, 1.0);
                let far = at.distance_squared(from + along * share);
                let known = &mut nearest[row * SIDE + column];
                if far < known.0 {
                    *known = (far, index);
                }
            }
        }
    }
    for (height, (far, index)) in heights.iter_mut().zip(nearest) {
        if far > reach * reach {
            continue;
        }
        let (half, depth) = shape(index);
        let far = far.sqrt();
        let valley = if far < half {
            let share = far / half;
            level - depth * (1.0 - share * share)
        } else {
            // The sides do not follow the width: two bends' valleys meet without a step.
            let floor = FLOOR * ((far - half) / 10.0).min(1.0);
            level + floor + (far - HALF_WIDTH.1 - MEADOW).max(0.0) * SIDES
        };
        // The valley's edge is rounded off, not a crease.
        let ground = f64::from(*height);
        let blend = (12.0 - (valley - ground).abs()).max(0.0);
        let cut = valley.min(ground) - blend * blend / 48.0 * f64::from(u8::from(far > half));
        let floor = if far > half { level + 0.4 } else { f64::MIN };
        if ground > cut {
            *height = (cut.max(floor.min(ground)) as f32 / step).round() * step;
        }
    }
}
