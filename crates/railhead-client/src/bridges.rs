//! Where the parts of a bridge go: spans from support to support, and piers down to the ground.
use glam::{DVec3, Mat3, Mat4, Vec3};
use railhead_sim::bridge::{Bridge, SpanKind};
use railhead_sim::terrain::Terrain;

use crate::kit;

/// The lengths the parts are modelled at, in metres; a part is stretched a little to fit. A truss
/// is made of as many bays as it needs.
pub const ARCH: f64 = 16.0;
pub const GIRDER: f64 = 30.0;
pub const TRUSS_BAY: f64 = 10.0;
/// The height of one course of a pier.
pub const PIER: f64 = 4.0;
/// How far below the rails' bed a pier's top is under each kind of span.
pub const ARCH_SEAT: f64 = 8.0;
pub const GIRDER_SEAT: f64 = 2.6;
/// How deep a pier stands in the ground.
const FOOTING: f64 = 2.0;

fn seat(kind: SpanKind) -> f64 {
    match kind {
        SpanKind::Arch => ARCH_SEAT,
        SpanKind::Girder | SpanKind::Truss => GIRDER_SEAT,
    }
}

/// `x` along a bridge, `y` up, stretched by `size`, with the origin at `at`.
fn placed(at: DVec3, along: Vec3, size: Vec3) -> Mat4 {
    let x = along.normalize_or(Vec3::X);
    let z = x.cross(Vec3::Y).normalize_or(Vec3::Z);
    Mat4::from_translation(at.as_vec3())
        * Mat4::from_mat3(Mat3::from_cols(x, z.cross(x), z))
        * Mat4::from_scale(size)
}

/// The parts of `bridge` on the track whose `rails` give the place and direction at a distance
/// along it: a model's name and its place.
#[must_use]
pub fn parts(
    rails: impl Fn(f64) -> (DVec3, DVec3),
    bridge: &Bridge,
    land: &Terrain,
) -> Vec<(&'static str, Mat4)> {
    let mut parts = Vec::new();
    for span in &bridge.spans {
        let (from, to) = (rails(span.from).0, rails(span.to).0);
        let (name, unit) = match span.kind {
            SpanKind::Arch => (kit::ARCH, ARCH),
            SpanKind::Girder => (kit::GIRDER, GIRDER),
            SpanKind::Truss => (kit::TRUSS, TRUSS_BAY),
        };
        let length = from.distance(to);
        let bays = match span.kind {
            SpanKind::Truss => (length / unit).round().max(1.0) as usize,
            SpanKind::Arch | SpanKind::Girder => 1,
        };
        let stretch = Vec3::new((length / bays as f64 / unit) as f32, 1.0, 1.0);
        for bay in 0..bays {
            let at = from.lerp(to, (bay as f64 + 0.5) / bays as f64);
            parts.push((name, placed(at, (to - from).as_vec3(), stretch)));
        }
    }
    let count = bridge.spans.len();
    for index in 0..=count {
        let before = index.checked_sub(1).map(|index| bridge.spans[index]);
        let after = bridge.spans.get(index);
        let along = after.map_or(bridge.to, |span| span.from);
        let (at, ahead) = rails(along);
        let level = DVec3::new(ahead.x, 0.0, ahead.z).as_vec3();
        let (Some(before), Some(after)) = (before, after) else {
            // At a bank the abutment looks away from the bridge.
            let out = if index == 0 { -level } else { level };
            parts.push((kit::ABUTMENT, placed(at, out, Vec3::ONE)));
            continue;
        };
        let seat = seat(before.kind).max(seat(after.kind));
        let ground = land.height(glam::DVec2::new(at.x, at.z)) - FOOTING;
        let height = at.y - seat - ground;
        if height <= 0.0 {
            continue;
        }
        let courses = (height / PIER).ceil();
        let stretch = Vec3::new(1.0, (height / courses / PIER) as f32, 1.0);
        for course in 0..courses as usize {
            let foot = ground + height * course as f64 / courses;
            let at = DVec3::new(at.x, foot, at.z);
            parts.push((kit::PIER, placed(at, level, stretch)));
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec2, Vec4Swizzles};
    use railhead_sim::command::{Anchor, Command};
    use railhead_sim::scenario::Scenario;
    use railhead_sim::world::World;

    #[test]
    fn spans_meet_and_piers_stand_in_the_ground() {
        let land = Terrain::from_fn(0.0, |at| if at.x.abs() < 70.0 { -5.0 } else { 6.0 });
        let mut world = World::with(1, Scenario::FIRST_PAYING_LINE, land, Vec::new());
        let lay = Command::LayTrack {
            from: Anchor::Ground(DVec2::new(-250.0, 20.0)),
            to: Anchor::Ground(DVec2::new(250.0, 20.0)),
            gradient: 0.03,
        };
        world.apply(&lay).expect("the bridge is built");
        let segment = world.network.segments.values().next().expect("track");
        let bridge = &segment.bridges[0];
        let parts = parts(|along| segment.rails(along), bridge, &world.land);
        let count = |name| parts.iter().filter(|part| part.0 == name).count();
        assert_eq!(count(kit::GIRDER), bridge.spans.len());
        assert_eq!(count(kit::ABUTMENT), 2);
        assert!(count(kit::PIER) >= bridge.spans.len() - 1);
        let lowest = parts
            .iter()
            .filter(|part| part.0 == kit::PIER)
            .map(|part| part.1.w_axis.y)
            .fold(f32::MAX, f32::min);
        assert!((lowest + 7.0).abs() < 0.1, "{lowest}");
        let ends: Vec<(Vec3, Vec3)> = parts
            .iter()
            .filter(|part| part.0 == kit::GIRDER)
            .map(|(_, place)| {
                let half = place.x_axis.xyz() * (GIRDER / 2.0) as f32;
                (place.w_axis.xyz() - half, place.w_axis.xyz() + half)
            })
            .collect();
        for pair in ends.windows(2) {
            assert!(pair[0].1.distance(pair[1].0) < 0.05, "{pair:?}");
        }
    }
}
