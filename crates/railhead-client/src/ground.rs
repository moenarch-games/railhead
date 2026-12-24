//! The ground's meshes: the land in square chunks, reshaped along the railway's earthworks.
use glam::{DVec2, Vec2, Vec3, Vec4};
use railhead_sim::geometry::perp;
use railhead_sim::places::{Site, SiteKind};
use railhead_sim::survey::{BANK, HALF_FORMATION};
use railhead_sim::terrain::{CELL, MAP_SIZE, SIDE, Terrain};
use railhead_sim::track::Segment;
use render_engine::mesh::MeshData;

use crate::ui::rgb;

/// How far beyond its track's formation a station's ground is level.
const STATION_YARD: f64 = 15.0;
/// Cells along a chunk's side.
const CELLS: usize = 64;
/// Chunks along the map's side.
pub const CHUNKS: usize = (SIDE - 1) / CELLS;
/// Steps a cell is divided into where earth is moved.
const FINE: usize = 4;
const STEP: f64 = CELL / FINE as f64;
/// Fine samples along a chunk's side, with one more all round for the normals.
const WIDE: usize = CELLS * FINE + 3;
/// How far earthworks can reach from the track.
pub const WORKS: f64 = HALF_FORMATION + 12.0 * BANK + 2.0 * STEP;
/// Metres the detail texture covers.
const TILE: f32 = 40.0;
/// How deep the map's cut edge shows.
const EDGE: f32 = 70.0;

/// A segment, and on which side a platform stands beside it: true for the left of the way it runs.
pub type Bed<'a> = (&'a Segment, Option<bool>);

/// The chunks within `reach` of the segment's bounding box.
pub fn touched(segment: &Segment) -> Vec<(usize, usize)> {
    let length = segment.length();
    let mut low = DVec2::INFINITY;
    let mut high = DVec2::NEG_INFINITY;
    let count = (length / 20.0).ceil() as usize;
    for index in 0..=count {
        let at = segment.path.at(length * index as f64 / count as f64).0;
        low = low.min(at);
        high = high.max(at);
    }
    let chunk = |at: DVec2| {
        ((at + MAP_SIZE / 2.0) / (CELL * CELLS as f64))
            .clamp(DVec2::ZERO, DVec2::splat(CHUNKS as f64 - 1.0))
            .as_uvec2()
    };
    let (low, high) = (chunk(low - WORKS), chunk(high + WORKS));
    (low.y..=high.y)
        .flat_map(|row| (low.x..=high.x).map(move |column| (column as usize, row as usize)))
        .collect()
}

/// A chunk's fine heights and which of its cells the earthworks reshape.
struct Works {
    corner: DVec2,
    heights: Vec<f32>,
    /// How much of the ground at a sample is bare earth.
    bare: Vec<f32>,
    cells: Vec<bool>,
}

impl Works {
    fn at(&self, column: usize, row: usize) -> DVec2 {
        self.corner + DVec2::new(column as f64 - 1.0, row as f64 - 1.0) * STEP
    }

    /// The earthworks of `segments` in the chunk with the given corner, if any reach it.
    fn new(land: &Terrain, segments: &[Bed], corner: DVec2) -> Option<Self> {
        if segments.is_empty() {
            return None;
        }
        // The nearest track of every sample: its distance and the height of its bed there.
        let mut nearest = vec![(f64::INFINITY, 0.0); WIDE * WIDE];
        let reach = (WORKS / STEP).ceil() as i64;
        for (segment, platform) in segments {
            let length = segment.length();
            let count = (length / STEP).ceil() as usize;
            for index in 0..=count {
                let along = length * index as f64 / count as f64;
                if segment.is_bridge(along) {
                    continue;
                }
                let (at, direction) = segment.path.at(along);
                let bed = segment.profile.height(along);
                let gradient = segment.profile.gradient(along);
                let middle = ((at - corner) / STEP + 1.0).round().as_i64vec2();
                for row in (middle.y - reach).max(0)..=(middle.y + reach).min(WIDE as i64 - 1) {
                    for column in
                        (middle.x - reach).max(0)..=(middle.x + reach).min(WIDE as i64 - 1)
                    {
                        let sample =
                            corner + DVec2::new(column as f64 - 1.0, row as f64 - 1.0) * STEP;
                        let distance = sample.distance(at);
                        // A station stands beside its track, on the level of the bed.
                        let is_left = (at - sample).dot(perp(direction)) > 0.0;
                        let distance = if *platform == Some(is_left) {
                            (distance - STATION_YARD).max(0.0)
                        } else {
                            distance
                        };
                        let near = &mut nearest[row as usize * WIDE + column as usize];
                        if distance < near.0 {
                            *near = (distance, bed + gradient * (sample - at).dot(direction));
                        }
                    }
                }
            }
        }
        let mut works = Self {
            corner,
            heights: Vec::with_capacity(WIDE * WIDE),
            bare: vec![0.0; WIDE * WIDE],
            cells: vec![false; CELLS * CELLS],
        };
        for row in 0..WIDE {
            for column in 0..WIDE {
                let index = row * WIDE + column;
                let ground = land.height(works.at(column, row));
                let (distance, bed) = nearest[index];
                let slope = (distance - HALF_FORMATION).max(0.0) / BANK;
                let height = if distance > WORKS {
                    ground
                } else {
                    ground.clamp(bed - slope, bed + slope)
                };
                works.heights.push(height as f32);
                if (height - ground).abs() > 1e-3 {
                    works.bare[index] = ((height - ground).abs() / 1.2).min(1.0) as f32;
                    // Every cell the sample is a corner of.
                    for (down, right) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let cell = |sample: usize, back: usize| {
                            (sample as i64 - 1 - back as i64).div_euclid(FINE as i64)
                        };
                        let (x, y) = (cell(column, right), cell(row, down));
                        let inside = 0..CELLS as i64;
                        if inside.contains(&x) && inside.contains(&y) {
                            works.cells[y as usize * CELLS + x as usize] = true;
                        }
                    }
                }
            }
        }
        Some(works)
    }

    fn normal(&self, column: usize, row: usize) -> Vec3 {
        let height = |column: usize, row: usize| self.heights[row * WIDE + column];
        Vec3::new(
            height(column - 1, row) - height(column + 1, row),
            2.0 * STEP as f32,
            height(column, row - 1) - height(column, row + 1),
        )
        .normalize()
    }
}

/// The mesh of chunk (`column`, `row`) in world space, reshaped by the `segments` near it.
#[must_use]
pub fn chunk(
    land: &Terrain,
    sites: &[Site],
    segments: &[Bed],
    (column, row): (usize, usize),
) -> MeshData {
    let (first_column, first_row) = (column * CELLS, row * CELLS);
    let works = Works::new(
        land,
        segments,
        Terrain::sample_position(first_column, first_row),
    );
    let mut mesh = MeshData::default();
    let paint = Paint { land, sites };
    let mut push = |at: DVec2, height: f32, normal: Vec3, bare: f32| {
        mesh.positions
            .push(Vec3::new(at.x as f32, height, at.y as f32));
        mesh.normals.push(normal);
        mesh.uvs.push(at.as_vec2() / TILE);
        mesh.colors.push(paint.at(at, height, normal, bare));
        mesh.positions.len() as u32 - 1
    };
    let mut indices = Vec::new();
    let mut quad = |a: u32, b: u32, c: u32, d: u32| {
        // a b over c d, split as the simulation's surface is.
        indices.extend([a, c, b, b, c, d]);
    };
    // The land's own samples, shared by the cells nothing reshapes.
    for y in 0..=CELLS {
        for x in 0..=CELLS {
            let (column, row) = (first_column + x, first_row + y);
            let sample = |column: usize, row: usize| {
                land.sample(column.min(SIDE - 1), row.min(SIDE - 1)) as f32
            };
            let normal = Vec3::new(
                sample(column.saturating_sub(1), row) - sample(column + 1, row),
                2.0 * CELL as f32,
                sample(column, row.saturating_sub(1)) - sample(column, row + 1),
            );
            push(
                Terrain::sample_position(column, row),
                sample(column, row),
                normal.normalize(),
                0.0,
            );
        }
    }
    for y in 0..CELLS {
        for x in 0..CELLS {
            match &works {
                Some(works) if works.cells[y * CELLS + x] => {
                    let first = (0..=FINE)
                        .flat_map(|down| (0..=FINE).map(move |right| (right, down)))
                        .map(|(right, down)| {
                            let (column, row) = (x * FINE + right + 1, y * FINE + down + 1);
                            let index = row * WIDE + column;
                            push(
                                works.at(column, row),
                                works.heights[index],
                                works.normal(column, row),
                                works.bare[index],
                            )
                        })
                        .min()
                        .expect("a cell has corners");
                    for down in 0..FINE as u32 {
                        for right in 0..FINE as u32 {
                            let a = first + down * (FINE as u32 + 1) + right;
                            let c = a + FINE as u32 + 1;
                            quad(a, a + 1, c, c + 1);
                        }
                    }
                }
                _ => {
                    let a = (y * (CELLS + 1) + x) as u32;
                    let c = a + CELLS as u32 + 1;
                    quad(a, a + 1, c, c + 1);
                }
            }
        }
    }
    mesh.indices = indices;
    mesh
}

/// The cut edge of the map all round, down to below the lakes.
#[must_use]
pub fn edge(land: &Terrain) -> MeshData {
    let mut mesh = MeshData::default();
    let last = SIDE - 1;
    let floor = land.water_level() as f32 - EDGE;
    type Along = fn(usize, usize) -> (usize, usize);
    let sides: [(Along, Vec3); 4] = [
        (|i, last| (last - i, 0), Vec3::NEG_Z),
        (|i, last| (i, last), Vec3::Z),
        (|i, _| (0, i), Vec3::NEG_X),
        (|i, last| (last, last - i), Vec3::X),
    ];
    for (place, normal) in sides {
        for index in 0..=last {
            let (column, row) = place(index, last);
            let at = Terrain::sample_position(column, row).as_vec2();
            let height = land.sample(column, row) as f32;
            for (y, color) in [(height, 0x6f5a3e), (floor, 0x3b3026)] {
                mesh.positions.push(Vec3::new(at.x, y, at.y));
                mesh.normals.push(normal);
                mesh.uvs.push(Vec2::new(index as f32 / 6.0, y / TILE));
                mesh.colors.push(rgb(color).extend(1.0));
            }
            if index > 0 {
                let top = mesh.positions.len() as u32 - 4;
                mesh.indices
                    .extend([top, top + 1, top + 2, top + 2, top + 1, top + 3]);
            }
        }
    }
    mesh
}

/// What colour the ground is.
struct Paint<'a> {
    land: &'a Terrain,
    sites: &'a [Site],
}

impl Paint<'_> {
    fn at(&self, at: DVec2, height: f32, normal: Vec3, bare: f32) -> Vec4 {
        let patch = noise(at / 190.0) * 0.6 + noise(at / 47.0) * 0.4;
        let woods = self.land.woods(at) as f32;
        let meadow = rgb(0x7f9447).lerp(rgb(0x9aa55a), patch);
        let forest = rgb(0x4d6433).lerp(rgb(0x5d7340), patch);
        let mut color = meadow.lerp(forest, smooth(0.4, 0.75, woods));
        if let Some((field, share)) = self.field(at) {
            color = color.lerp(field, share);
        }
        for site in self.sites.iter().filter(|site| site.kind != SiteKind::Town) {
            let far = site.at.distance(at) as f32 + patch * 14.0;
            let yard = match site.kind {
                SiteKind::Colliery => 0x57534d,
                _ => 0x8d7b5c,
            };
            color = color.lerp(rgb(yard), 0.85 * (1.0 - smooth(34.0, 56.0, far)));
        }
        let steep = 1.0 - smooth(0.86, 0.95, normal.y + (patch - 0.5) * 0.04);
        color = color.lerp(rgb(0x8b8171), steep);
        let shore = height - self.land.water_level() as f32;
        color = color.lerp(rgb(0xb9a876), 1.0 - smooth(0.6, 3.0, shore + patch));
        color = color.lerp(rgb(0x2f4a4a), 1.0 - smooth(-7.0, -0.5, shore));
        color.lerp(rgb(0x92805a), bare * 0.85).extend(1.0)
    }

    /// The field at `at` in the farmland round a town, and how much of it shows.
    fn field(&self, at: DVec2) -> Option<(Vec3, f32)> {
        let town = self
            .sites
            .iter()
            .filter(|site| site.kind == SiteKind::Town)
            .min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at)))?;
        let far = town.at.distance(at);
        if !(60.0..620.0).contains(&far) || self.land.slope(at, 24.0) > 0.12 {
            return None;
        }
        let turned = DVec2::new(
            (at - town.at).dot(town.facing),
            (at - town.at).perp_dot(town.facing),
        );
        let lane = turned / DVec2::new(118.0, 74.0);
        let cell = lane.floor();
        let kind = scatter(cell + town.at.round());
        // Fewer fields the further from the town.
        if kind > 1.0 - 0.75 * smooth(180.0, 620.0, far as f32) {
            return None;
        }
        let edge = (lane - cell - 0.5).abs() * DVec2::new(118.0, 74.0);
        let hedge = (DVec2::new(59.0, 37.0) - edge).min_element() < 5.0;
        let colors = [0xb7a253, 0xc4b368, 0x8a9a45, 0x7a6644, 0xa3a857];
        let field = if hedge {
            0x55703a
        } else {
            colors[(scatter(cell * 3.7 + 11.0) * 4.99) as usize]
        };
        Some((rgb(field), 0.8))
    }
}

fn smooth(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number in 0..1 for a whole-numbered place, for looks only.
#[must_use]
pub fn scatter(at: DVec2) -> f32 {
    let mut hash = (at.x as i64 as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add((at.y as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    hash = (hash ^ (hash >> 29)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 32;
    (hash & 0xff_ffff) as f32 / 16_777_216.0
}

/// Smooth noise in 0..1.
fn noise(at: DVec2) -> f32 {
    let cell = at.floor();
    let part = (at - cell).as_vec2();
    let part = part * part * (3.0 - 2.0 * part);
    let corner = |x: f64, y: f64| scatter(cell + DVec2::new(x, y));
    let top = corner(0.0, 0.0) * (1.0 - part.x) + corner(1.0, 0.0) * part.x;
    let bottom = corner(0.0, 1.0) * (1.0 - part.x) + corner(1.0, 1.0) * part.x;
    top * (1.0 - part.y) + bottom * part.y
}

/// The detail texture's texels along a side.
const TEXELS: usize = 256;

/// A bright grain that tiles, one grey sRGB value a texel, and its smaller levels.
#[must_use]
pub fn grain() -> (u32, Vec<Vec<u8>>) {
    let mut level: Vec<f32> = (0..TEXELS * TEXELS)
        .map(|index| {
            let (x, y) = (index % TEXELS, index / TEXELS);
            let octave = |cells: usize| {
                let scale = TEXELS / cells;
                let (cx, cy) = (x / scale, y / scale);
                let part = |v: usize| {
                    let t = (v % scale) as f32 / scale as f32;
                    t * t * (3.0 - 2.0 * t)
                };
                let corner = |x: usize, y: usize| {
                    scatter(DVec2::new((x % cells) as f64, (y % cells) as f64) + cells as f64)
                };
                let (u, v) = (part(x), part(y));
                (corner(cx, cy) * (1.0 - u) + corner(cx + 1, cy) * u) * (1.0 - v)
                    + (corner(cx, cy + 1) * (1.0 - u) + corner(cx + 1, cy + 1) * u) * v
            };
            0.74 + 0.26 * (octave(8) * 0.25 + octave(32) * 0.35 + octave(128) * 0.4)
        })
        .collect();
    let mut levels = Vec::new();
    let mut side = TEXELS;
    loop {
        let bytes = |v: &f32| {
            let v = (v * 255.0) as u8;
            [v, v, v, 255]
        };
        levels.push(level.iter().flat_map(bytes).collect());
        if side == 1 {
            return (TEXELS as u32, levels);
        }
        let half = side / 2;
        level = (0..half * half)
            .map(|index| {
                let (x, y) = (index % half * 2, index / half * 2);
                (level[y * side + x]
                    + level[y * side + x + 1]
                    + level[(y + 1) * side + x]
                    + level[(y + 1) * side + x + 1])
                    / 4.0
            })
            .collect();
        side = half;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::command::{Anchor, Command};
    use railhead_sim::crossing::Crossing;
    use railhead_sim::scenario::Scenario;
    use railhead_sim::world::World;

    #[test]
    fn the_ground_makes_room_for_a_cutting_and_faces_up() {
        // A ridge across the line, 5 m high.
        let land = Terrain::from_fn(-50.0, |at| (5.0 - (at.x - 200.0).abs() / 12.0).max(0.0));
        let mut world = World::with(1, Scenario::FIRST_PAYING_LINE, land, Vec::new());
        let lay = Command::LayTrack {
            from: Anchor::Ground(DVec2::new(60.0, 250.0)),
            to: Anchor::Ground(DVec2::new(400.0, 250.0)),
            gradient: 0.005,
            crossing: Crossing::Level,
            double: false,
        };
        world.apply(&lay).expect("the line is laid");
        let segments: Vec<Bed> = world.network.segments.values().map(|s| (s, None)).collect();
        assert_eq!(touched(segments[0].0), [(4, 4)]);
        let mesh = chunk(&world.land, &[], &segments, (4, 4));
        for corner in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize]);
            assert!((b - a).cross(c - a).y > 0.0);
        }
        for (at, _) in mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .filter(|(at, _)| (at.z - 250.0).abs() < 1.0 && (70.0..390.0).contains(&at.x))
        {
            let (along, _) = segments[0]
                .0
                .path
                .nearest(DVec2::new(f64::from(at.x), f64::from(at.z)));
            let bed = segments[0].0.profile.height(along) as f32;
            assert!((at.y - bed).abs() < 0.2, "{at} over a bed at {bed}");
        }
    }
}
