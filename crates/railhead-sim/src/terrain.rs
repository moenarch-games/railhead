//! The land: a square heightfield with one water level and how wooded each place is.
//!
//! [`Terrain`] is the only thing the rest of the game knows about the land. Where its samples
//! come from is [`Terrain::generate`]'s business alone: today worldgen's regional relief, which
//! has no water of its own yet (worldgen#181), so the lakes are the lowest ground flooded to one
//! level, one range of hills is raised across the map (`range`), and one river finds its way from
//! edge to edge through them (`river`).

use std::sync::Arc;

use glam::DVec2;
use worldgen_core::{RegionSettings, TerrainSurface, WorldConfig};

use crate::hash::Hasher;
use crate::range::{self, Range};
use crate::river;

/// The map's side in metres; the map's centre is the origin.
pub const MAP_SIZE: f64 = 4096.0;
/// Spacing of the height samples in metres.
pub const CELL: f64 = 8.0;
/// Samples along one side.
pub const SIDE: usize = (MAP_SIZE / CELL) as usize + 1;
/// The share of the map the lakes cover, before the river.
const WATER_SHARE: f64 = 0.07;
/// Heights are whole steps of this many metres. That hides most of the difference between two
/// builds' `sin` in worldgen, not all of it (worldgen#298).
const STEP: f32 = 1.0 / 64.0;

/// The relief a railway map wants: hills a line has to find its way around, a kilometre apart.
const RELIEF: RegionSettings = RegionSettings {
    cell: 32.0,
    tile_cells: 64,
    ridge_wavelength: 1_500.0,
    ridge_height: 165.0,
    basin_wavelength: 2_800.0,
    basin_depth: 40.0,
    uplift_wavelength: 4_500.0,
    strata_thickness: 9.0,
    strata_dip: 0.035,
    detail_height: 1.0,
    resident_tiles: 32,
};

/// The mean steepness up to which the relief stays as worldgen makes it, before the range is raised.
const ROUGH: f64 = 0.034;

/// Lowers the hills of the maps that are rugged already, towards [`ROUGH`] but not to it: they stay
/// the steeper ones.
fn soften(heights: &mut [f32]) {
    // Over 32 m, as a line feels it.
    const FAR: usize = 4;
    let mut climbs = 0.0;
    let mut count = 0.0;
    for row in (0..SIDE - FAR).step_by(FAR) {
        for column in (0..SIDE - FAR).step_by(FAR) {
            let at = |column: usize, row: usize| f64::from(heights[row * SIDE + column]);
            let here = at(column, row);
            let east = (at(column + FAR, row) - here).abs();
            let south = (at(column, row + FAR) - here).abs();
            climbs += (east + south) / 2.0;
            count += 1.0;
        }
    }
    let steepness = climbs / count / (FAR as f64 * CELL);
    if steepness > ROUGH {
        let share = libm::pow(ROUGH / steepness, 0.7) as f32;
        for height in heights {
            *height = (*height * share / STEP).round() * STEP;
        }
    }
}

/// The generated land of one map. It never changes, so copies of a world share it.
#[derive(Clone, Debug)]
pub struct Terrain {
    heights: Arc<[f32]>,
    woods: Arc<[u8]>,
    water_level: f64,
    range: Option<Range>,
}

impl Terrain {
    /// The land of `seed`.
    #[must_use]
    pub fn generate(seed: u64) -> Self {
        let surface = TerrainSurface::new(WorldConfig::new(seed))
            .regional(RELIEF)
            .expect("the relief settings are valid");
        let mut heights = Vec::with_capacity(SIDE * SIDE);
        let mut woods = Vec::with_capacity(SIDE * SIDE);
        for row in 0..SIDE {
            for column in 0..SIDE {
                let at = Self::sample_position(column, row).as_vec2();
                let sample = surface.sample(at.x, at.y);
                heights.push((sample.height / STEP).round() * STEP);
                let wet = (sample.climate.moisture + 0.12) * 2.4;
                woods.push((wet.clamp(0.0, 1.0) * 255.0) as u8);
            }
        }
        soften(&mut heights);
        let range = range::raise(seed, &mut heights, STEP);
        let mut sorted = heights.clone();
        sorted.sort_by(f32::total_cmp);
        let water_level = f64::from(sorted[(sorted.len() as f64 * WATER_SHARE) as usize]);
        river::carve(seed, &mut heights, water_level, STEP);
        Self {
            heights: heights.into(),
            woods: woods.into(),
            water_level,
            range: Some(range),
        }
    }

    /// Land of the given heights, for tests: `height` is asked at every sample.
    #[must_use]
    pub fn from_fn(water_level: f64, height: impl Fn(DVec2) -> f64) -> Self {
        let mut heights = Vec::with_capacity(SIDE * SIDE);
        for row in 0..SIDE {
            for column in 0..SIDE {
                heights.push(height(Self::sample_position(column, row)) as f32);
            }
        }
        Self {
            woods: vec![0; heights.len()].into(),
            heights: heights.into(),
            water_level,
            range: None,
        }
    }

    /// The range of hills across the map; land made for a test has none.
    #[must_use]
    pub fn range(&self) -> Option<&Range> {
        self.range.as_ref()
    }

    /// Where the sample in `column` and `row` lies: x east, y south.
    #[must_use]
    pub fn sample_position(column: usize, row: usize) -> DVec2 {
        DVec2::new(column as f64, row as f64) * CELL - DVec2::splat(MAP_SIZE / 2.0)
    }

    /// The height of the sample in `column` and `row`.
    #[must_use]
    pub fn sample(&self, column: usize, row: usize) -> f64 {
        f64::from(self.heights[row * SIDE + column])
    }

    /// The hash of every height and the water level.
    #[must_use]
    pub fn hash(&self) -> u64 {
        let mut hasher = Hasher::default();
        hasher.real(self.water_level);
        self.heights
            .iter()
            .for_each(|height| hasher.real(f64::from(*height)));
        hasher.finish()
    }

    /// The level every lake stands at.
    #[must_use]
    pub fn water_level(&self) -> f64 {
        self.water_level
    }

    /// Whether `at` lies on the map, at least `margin` metres from its edge.
    #[must_use]
    pub fn contains(at: DVec2, margin: f64) -> bool {
        at.abs().max_element() <= MAP_SIZE / 2.0 - margin
    }

    /// The ground's height at `at`, on the triangles the land is drawn with; the edge's beyond it.
    #[must_use]
    pub fn height(&self, at: DVec2) -> f64 {
        let (column, row, u, v) = cell(at);
        let [a, b, c, d] = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .map(|(right, down)| self.sample(column + right, row + down));
        if u + v <= 1.0 {
            a + (b - a) * u + (c - a) * v
        } else {
            d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v)
        }
    }

    /// Whether `at` is under water.
    #[must_use]
    pub fn is_water(&self, at: DVec2) -> bool {
        self.height(at) < self.water_level
    }

    /// The height of the ground, or of the water over it.
    #[must_use]
    pub fn surface(&self, at: DVec2) -> f64 {
        self.height(at).max(self.water_level)
    }

    /// The steepest rise over run around `at`, measured across `reach` metres.
    #[must_use]
    pub fn slope(&self, at: DVec2, reach: f64) -> f64 {
        let along = |axis: DVec2| {
            (self.height(at + axis * reach) - self.height(at - axis * reach)) / (2.0 * reach)
        };
        DVec2::new(along(DVec2::X), along(DVec2::Y)).length()
    }

    /// How densely trees stand at `at`, from 0 to 1.
    #[must_use]
    pub fn woods(&self, at: DVec2) -> f64 {
        let (column, row, _, _) = cell(at);
        f64::from(self.woods[row * SIDE + column]) / 255.0
    }

    /// Where the ray from `origin` along `direction` first meets the surface (y is up here).
    #[must_use]
    pub fn cast(&self, origin: glam::DVec3, direction: glam::DVec3) -> Option<DVec2> {
        let below = |t: f64| {
            let at = origin + direction * t;
            at.y < self.surface(DVec2::new(at.x, at.z))
        };
        // Steps grow with the distance, as what a pixel covers does.
        let (mut near, mut t) = (0.0, 0.0);
        while t < 4.0 * MAP_SIZE {
            if below(t) {
                for _ in 0..24 {
                    let middle = 0.5 * (near + t);
                    if below(middle) {
                        t = middle
                    } else {
                        near = middle
                    }
                }
                let at = origin + direction * t;
                let at = DVec2::new(at.x, at.z);
                return Self::contains(at, 0.0).then_some(at);
            }
            near = t;
            t += 2.0 + t * 0.004;
        }
        None
    }
}

/// The cell holding `at` and the place inside it, both kept on the map.
fn cell(at: DVec2) -> (usize, usize, f64, f64) {
    let last = (SIDE - 1) as f64;
    let grid = ((at + DVec2::splat(MAP_SIZE / 2.0)) / CELL).clamp(DVec2::ZERO, DVec2::splat(last));
    let column = (grid.x as usize).min(SIDE - 2);
    let row = (grid.y as usize).min(SIDE - 2);
    (column, row, grid.x - column as f64, grid.y - row as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_fixes_the_land() {
        let (a, b, c) = (
            Terrain::generate(5),
            Terrain::generate(5),
            Terrain::generate(6),
        );
        assert_eq!(a.heights, b.heights);
        assert_ne!(a.heights, c.heights);
        let wet = a
            .heights
            .iter()
            .filter(|h| f64::from(**h) < a.water_level)
            .count();
        let share = wet as f64 / a.heights.len() as f64;
        assert!(
            (WATER_SHARE..WATER_SHARE + 0.08).contains(&share),
            "{share}"
        );
    }

    #[test]
    fn a_ray_meets_the_ground_it_points_at() {
        let land = Terrain::generate(5);
        let aim = DVec2::new(300.0, -500.0);
        let eye = glam::DVec3::new(0.0, 900.0, 0.0);
        let target = glam::DVec3::new(aim.x, land.surface(aim), aim.y);
        let hit = land.cast(eye, (target - eye).normalize()).unwrap();
        assert!(hit.distance(aim) < 0.5, "{hit}");
        assert!(land.cast(eye, glam::DVec3::Y).is_none());
    }
}
