//! Close rolling stock reuses the kit's wheel faces, tyres and connecting rods.
//! All other levels stay rigid. Positive local X is the front of a vehicle.

use glam::{Mat3, Mat4, Quat, Vec3};
use railhead_sim::track::{Leg, Network};
use railhead_sim::train::Train;
use render_engine::mesh::MeshData;
use render_engine::world::{MeshId, World};

#[derive(Default)]
pub struct Travel {
    anchor: Option<(Leg, f64)>,
    metres: f64,
}

impl Travel {
    // The front counter resets when the tail releases a leg. Measure from the
    // previous front in the new trail instead. A reversal starts a new trail.
    pub fn sample(&mut self, train: &Train, network: &Network, front: f64) -> f64 {
        let (leg, s) = train.locate(network, front);
        self.advance(
            (leg, s),
            train
                .trail
                .iter()
                .map(|&leg| (leg, network.segments[&leg.segment].length())),
        )
    }

    fn advance(&mut self, now: (Leg, f64), trail: impl Iterator<Item = (Leg, f64)>) -> f64 {
        if let Some((old, at)) = self.anchor {
            let mut last = None;
            let mut current = None;
            let mut origin = 0.;
            for (leg, length) in trail {
                let position = |s: f64| origin + if leg.forward { s } else { length - s };
                if leg == old {
                    last = Some(position(at));
                }
                if leg == now.0 {
                    current = Some(position(now.1));
                }
                if let (Some(a), Some(b)) = (last, current) {
                    self.metres += b - a;
                    break;
                }
                origin += length;
            }
        }
        self.anchor = Some(now);
        self.metres
    }
}

#[derive(Clone, Copy)]
struct Axle {
    x: f32,
    radius: f32,
}

impl Axle {
    fn center(self) -> Vec3 {
        Vec3::new(self.x, self.radius, 0.)
    }
    fn spin(self, travel: f64) -> f32 {
        (-travel / f64::from(self.radius) % std::f64::consts::TAU) as f32
    }
    fn contains(self, v: Vec3, gauge: f32) -> bool {
        let depth = v.z.abs() - gauge / 2.;
        let radius = (v - self.center()).truncate().length();
        ((depth + 0.12).abs() < 0.001 || (depth - 0.2).abs() < 0.001)
            && ((radius - self.radius).abs() < 0.001 || radius < 0.001)
    }
}

pub struct Gear {
    pub body: MeshId,
    wheels: Vec<(Axle, MeshId)>,
    rod: Option<MeshId>,
}

// The outside rod on this kit's single-driver engine runs from the eccentric to the cylinder.
const PIN: Vec3 = Vec3::new(-0.1, 1.15, 0.);
const END: Vec3 = Vec3::new(2.7, 1.55, 0.);
fn rod(v: Vec3) -> bool {
    let point = v.truncate();
    ((v.z.abs() - 2.05).abs() - 0.05).abs() < 0.001
        && [PIN, END]
            .iter()
            .any(|p| ((point - p.truncate()).length() - 0.1).abs() < 0.001)
}

fn subset(source: &MeshData, indices: &[u32]) -> MeshData {
    let mut mesh = MeshData::default();
    let mut map = vec![u32::MAX; source.positions.len()];
    for &index in indices {
        let i = index as usize;
        if map[i] == u32::MAX {
            map[i] = mesh.positions.len() as u32;
            mesh.positions.push(source.positions[i]);
            mesh.normals.push(source.normals[i]);
            mesh.uvs.push(source.uvs[i]);
            mesh.colors.push(source.colors[i]);
            if let Some(&v) = source.tangents.get(i) {
                mesh.tangents.push(v);
            }
        }
        mesh.indices.push(map[i]);
    }
    mesh
}

pub fn split(
    world: &mut World,
    mesh: &MeshData,
    piece: &serde_json::Value,
    gauge: f32,
    engine: bool,
) -> Option<Gear> {
    let offsets = piece["axles"].as_array()?;
    let radii = piece["wheelRadii"].as_array()?;
    if offsets.is_empty()
        || offsets.len() != radii.len()
        || mesh.colors.len() != mesh.positions.len()
        || mesh.uvs.len() != mesh.positions.len()
    {
        return None;
    }
    let axles = offsets
        .iter()
        .zip(radii)
        .map(|(x, r)| {
            Some(Axle {
                x: x.as_f64()? as f32,
                radius: r.as_f64()? as f32,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let mut body = Vec::new();
    let mut wheels = vec![Vec::new(); axles.len()];
    let mut link = Vec::new();
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let vertices = |i: &u32| mesh.positions[*i as usize];
        if let Some(index) = axles
            .iter()
            .position(|a| triangle.iter().all(|i| a.contains(vertices(i), gauge)))
        {
            wheels[index].extend_from_slice(triangle);
        } else if engine && triangle.iter().all(|i| rod(vertices(i))) {
            link.extend_from_slice(triangle);
        } else {
            body.extend_from_slice(triangle);
        }
    }
    // Each 16-sided tyre has two triangles per edge and a 14-triangle
    // face. Each outside rod is a closed beam with twelve triangles.
    // A changed source profile should keep its intact rigid mesh.
    if (engine && axles.iter().filter(|a| a.radius > 1.5).count() != 1)
        || wheels
            .iter()
            .any(|indices| indices.len() != 2 * (16 * 2 + 14) * 3)
        || (engine && link.len() != 72)
    {
        return None;
    }
    let upload = |indices: &[u32]| subset(mesh, indices);
    Some(Gear {
        body: world.add_mesh(&upload(&body)),
        wheels: axles
            .into_iter()
            .zip(wheels)
            .map(|(a, indices)| (a, world.add_mesh(&upload(&indices))))
            .collect(),
        rod: engine.then(|| world.add_mesh(&upload(&link))),
    })
}

pub fn frame(at: Vec3, forward: Vec3) -> Mat4 {
    let x = forward.normalize_or(Vec3::X);
    let z = x.cross(Vec3::Y).normalize_or(Vec3::Z);
    Mat4::from_translation(at) * Mat4::from_mat3(Mat3::from_cols(x, z.cross(x), z))
}

impl Gear {
    pub fn place(
        &self,
        body: Mat4,
        travel: f64,
        rail: impl Fn(f64) -> Mat4,
        mut show: impl FnMut(MeshId, Mat4),
    ) {
        let mut driver = None;
        for &(axle, mesh) in &self.wheels {
            let spin = Mat4::from_rotation_z(axle.spin(travel));
            let origin = rail(f64::from(axle.x)) * Mat4::from_translation(Vec3::Y * axle.radius);
            let place = origin * spin * Mat4::from_translation(-axle.center());
            show(mesh, place);
            if axle.radius > 1.5 {
                driver = Some(place);
            }
        }
        if let (Some(link), Some(driver)) = (self.rod, driver) {
            let start = body
                .inverse()
                .transform_point3(driver.transform_point3(PIN));
            // The kit stops the rod at the cylinder mouth. Extend it once
            // inside the bore so the end slides as the crank goes round.
            let length = 3.84_f32;
            let up = END.y - start.y;
            let vector = Vec3::new(
                (length * length - up * up - start.z * start.z)
                    .max(0.)
                    .sqrt(),
                up,
                -start.z,
            );
            let rest = (END - PIN).truncate();
            let align = Mat4::from_quat(Quat::from_rotation_arc(Vec3::X, vector.normalize()))
                * Mat4::from_scale(Vec3::new(length / rest.length(), 1., 1.))
                * Mat4::from_rotation_z(-rest.y.atan2(rest.x));
            show(
                link,
                body * Mat4::from_translation(start) * align * Mat4::from_translation(-PIN),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::{self, Kit};
    use railhead_sim::track::SegmentId;

    #[test]
    fn released_track_and_a_turn_back_never_spin_the_wheels_in_place() {
        let a = Leg {
            segment: SegmentId(1),
            forward: true,
        };
        let b = Leg {
            segment: SegmentId(2),
            forward: false,
        };
        let mut traveled = Travel::default();
        let legs = [(a, 50.), (b, 60.)];
        assert_eq!(traveled.advance((a, 48.), legs.into_iter()), 0.);
        assert_eq!(traveled.advance((b, 58.), legs.into_iter()), 4.);
        assert_eq!(traveled.advance((b, 55.), [(b, 60.)].into_iter()), 7.);
        assert_eq!(traveled.advance((b, 55.), [(b, 60.)].into_iter()), 7.);
        assert_eq!(traveled.advance((b, 56.), [(b, 60.)].into_iter()), 6.);
        let back = b.reversed();
        assert_eq!(traveled.advance((back, 2.), [(back, 60.)].into_iter()), 6.);
        assert_eq!(traveled.advance((back, 4.), [(back, 60.)].into_iter()), 8.);
    }

    #[test]
    fn loaded_axles_follow_a_tight_curve_independently_of_their_chassis() {
        let mut world = World::mirrored();
        let kit = Kit::new(&mut world, &kit::read(kit::RAILWAY).unwrap()).unwrap();
        let mut worst = 0_f32;
        let mut rigid = 0_f32;
        let mut count = 0;
        for direction in [-1., 1.] {
            for i in 0..120 {
                let travel = i as f64 / 4.;
                for (key, behind) in [
                    (kit::ENGINE, 6.5),
                    (kit::TENDER, 17.5),
                    ("railway.wagon.coach", 29.0),
                ] {
                    let gear = kit.get(key);
                    let gear = gear.running.as_ref().unwrap();
                    let rail = |x: f64| {
                        let a = (direction * (travel - behind + x) / 60.) as f32;
                        let at = Vec3::new(a.sin() * 60., 0., (1. - a.cos()) * 60.);
                        frame(at, Vec3::new(a.cos(), 0., a.sin()) * direction as f32)
                    };
                    let body = rail(0.);
                    let mut pin = None;
                    gear.place(body, travel, rail, |id, pose| {
                        if let Some((axle, _)) = gear.wheels.iter().find(|(_, mesh)| id == *mesh) {
                            let center = axle.center();
                            let rail = rail(axle.x.into());
                            let expected = rail.transform_point3(Vec3::Y * axle.radius);
                            worst = worst.max(pose.transform_point3(center).distance(expected));
                            rigid = rigid.max(body.transform_point3(center).distance(expected));
                            let spin = -(travel / axle.radius as f64) as f32;
                            let rim =
                                rail.transform_vector3(Vec3::new(-spin.sin(), spin.cos(), 0.));
                            assert!(pose.transform_vector3(Vec3::Y).distance(rim) < 0.00001);
                            if axle.radius > 1.5 {
                                pin = Some(pose.transform_point3(PIN));
                            }
                            count += 1;
                        } else {
                            let end = body.inverse().transform_point3(pose.transform_point3(END));
                            assert!((2.7..4.2).contains(&end.x));
                            assert!((end.y - END.y).abs() < 0.0001 && end.z.abs() < 0.0001);
                            assert!(pose.transform_point3(PIN).distance(pin.unwrap()) < 0.0001);
                        }
                    });
                }
            }
        }
        println!("{count} axle poses. Rigid mounting error {rigid} m, fitted error {worst} m");
        assert!(rigid > 0.1 && worst < 0.0001);
    }
}
