//! The meshes made in code: track bent along its line, smoke, and what marks the map.
use std::f32::consts::{PI, TAU};

use glam::{DVec2, DVec3, Vec2, Vec3};
use render_engine::mesh::MeshData;

use crate::ui::rgb;

/// The top of the rails over the track's bed.
pub const RAIL_TOP: f32 = 0.9;
/// The length of the kit's units of track and of platform.
pub const TRACK_UNIT: f64 = 10.0;
pub const PLATFORM_UNIT: f64 = 15.0;
/// How far a platform's middle is from its track.
pub const PLATFORM_ASIDE: f64 = 6.2;

/// A mesh under construction, flat shaded.
#[derive(Default)]
pub struct Mold {
    mesh: MeshData,
}

impl Mold {
    #[must_use]
    pub fn mesh(self) -> MeshData {
        self.mesh
    }

    /// A flat polygon, its corners counter-clockwise from outside.
    fn face(&mut self, corners: &[Vec3], color: u32) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or(Vec3::Y);
        let first = self.mesh.positions.len() as u32;
        for corner in corners {
            self.mesh.positions.push(*corner);
            self.mesh.normals.push(normal);
            self.mesh.uvs.push(Vec2::ZERO);
            self.mesh.colors.push(rgb(color).extend(1.0));
        }
        for index in 1..corners.len() as u32 - 1 {
            self.mesh
                .indices
                .extend([first, first + index, first + index + 1]);
        }
    }

    /// A round lump, smoothly shaded.
    fn ball(&mut self, center: [f32; 3], size: [f32; 3], sides: usize, color: u32) {
        let first = self.mesh.positions.len();
        let (c, size) = (Vec3::from(center), Vec3::from(size));
        let ring = |lift: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|index| {
                    let angle = -(index as f32) / sides as f32 * TAU;
                    let flat = lift.cos();
                    c + size * Vec3::new(angle.cos() * flat, lift.sin(), angle.sin() * flat)
                })
                .collect()
        };
        for band in 0..4 {
            let lift = |band: usize| -PI / 2.0 + PI * band as f32 / 4.0;
            let (low, high) = (ring(lift(band)), ring(lift(band + 1)));
            for index in 0..sides {
                let next = (index + 1) % sides;
                let side = [low[index], low[next], high[next], high[index]];
                match band {
                    0 => self.face(&[side[0], side[2], side[3]], color),
                    3 => self.face(&[side[0], side[1], side[2]], color),
                    _ => self.face(&side, color),
                }
            }
        }
        for index in first..self.mesh.positions.len() {
            let out = (self.mesh.positions[index] - c) / (size * size);
            self.mesh.normals[index] = out.normalize();
        }
    }
}

/// A puff of smoke, one metre in radius.
#[must_use]
pub fn puff() -> MeshData {
    let mut m = Mold::default();
    m.ball([0.0; 3], [1.0; 3], 10, 0xe8e6e0);
    m.mesh()
}

/// The track between `from` and `to` along a line, relative to `origin`: as many copies of the
/// straight `unit` as fit, bent along `rails`, which gives the bed and its direction.
#[must_use]
pub fn track(
    unit: &MeshData,
    rails: impl Fn(f64) -> (DVec3, DVec3),
    [from, to]: [f64; 2],
    origin: DVec3,
) -> MeshData {
    let mut mesh = MeshData::default();
    // A unit's vertices share a few places along it.
    let mut places: Vec<f32> = unit.positions.iter().map(|at| at.x).collect();
    places.sort_by(f32::total_cmp);
    places.dedup();
    let count = ((to - from) / TRACK_UNIT).round().max(1.0);
    for index in 0..count as usize {
        let frames: Vec<(Vec3, Vec3, Vec3)> = places
            .iter()
            .map(|x| {
                let share = index as f64 + 0.5 + f64::from(*x) / TRACK_UNIT;
                let (at, direction) = rails(from + (to - from) * share / count);
                let ahead = direction.as_vec3();
                let right = ahead.cross(Vec3::Y).normalize();
                ((at - origin).as_vec3(), ahead, right)
            })
            .collect();
        let first = mesh.positions.len() as u32;
        for (at, normal) in unit.positions.iter().zip(&unit.normals) {
            let place = places.partition_point(|x| *x < at.x);
            let (middle, ahead, right) = frames[place];
            mesh.positions.push(middle + right * at.z + Vec3::Y * at.y);
            let up = right.cross(ahead);
            mesh.normals
                .push(ahead * normal.x + up * normal.y + right * normal.z);
        }
        mesh.uvs.extend(&unit.uvs);
        mesh.colors.extend(&unit.colors);
        mesh.indices
            .extend(unit.indices.iter().map(|index| first + index));
    }
    mesh
}

/// A flat band over a line of points, for what is planned or marked; every other piece of it if
/// it is `dashed`.
#[must_use]
pub fn band(points: &[(DVec3, DVec2)], half: f32, dashed: bool) -> MeshData {
    let mut m = Mold::default();
    let pairs = points.windows(2).step_by(if dashed { 2 } else { 1 });
    for pair in pairs {
        let [a, b] = [pair[0], pair[1]].map(|(at, direction)| {
            let right = Vec3::new(-direction.y as f32, 0.0, direction.x as f32) * half;
            (at.as_vec3() - right, at.as_vec3() + right)
        });
        m.face(&[a.0, a.1, b.1, b.0], 0xffffff);
    }
    m.mesh()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_faces_outwards() {
        let mut ball = Mold::default();
        ball.ball([3.0, 1.0, 2.0], [1.0; 3], 24, 0xffffff);
        let mesh = ball.mesh();
        // The signed volume of a closed mesh whose faces wind outwards is positive.
        let volume: f32 = mesh
            .indices
            .chunks(3)
            .map(|corner| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corner[i] as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        assert!(volume > 2.5);
    }

    #[test]
    fn track_follows_its_line_without_gaps() {
        // One rail's edge, the length of a unit.
        let unit = MeshData {
            positions: vec![Vec3::new(-5.0, 0.9, 1.0), Vec3::new(5.0, 0.9, 1.0)],
            normals: vec![Vec3::Y; 2],
            uvs: vec![Vec2::ZERO; 2],
            colors: vec![glam::Vec4::ONE; 2],
            indices: vec![0, 1, 1],
            ..MeshData::default()
        };
        // A circle of 200 m around the origin, clockwise seen from above.
        let rails = |along: f64| {
            let (sin, cos) = (along / 200.0).sin_cos();
            let at = DVec3::new(cos, 0.0, sin) * 200.0;
            (at, DVec3::new(-sin, 0.0, cos))
        };
        let mesh = track(&unit, rails, [0.0, 42.0], DVec3::ZERO);
        assert_eq!(mesh.positions.len(), 8);
        for pair in mesh.positions[1..7].chunks(2) {
            assert!(pair[0].distance(pair[1]) < 1e-3, "{pair:?}");
        }
        for at in &mesh.positions {
            // The right of the way round is towards the middle.
            assert!((at.with_y(0.0).length() - 199.0).abs() < 1e-3 && at.y == 0.9);
        }
        assert!(mesh.normals.iter().all(|normal| normal.y > 0.999));
    }

    #[test]
    fn a_band_faces_up() {
        let points = [(DVec3::ZERO, DVec2::X), (DVec3::X * 5.0, DVec2::X)];
        let mesh = band(&points, 1.0, false);
        assert!(mesh.normals.iter().all(|normal| normal.y > 0.9));
    }
}
