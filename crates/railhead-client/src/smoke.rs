//! What engines, chimneys and works breathe out, as particles that rise, go with the wind and thin
//! out. The view tells where; what each kind looks like is here.
use glam::{DVec2, Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::material::{Sampler, TextureData};
use render_engine::particles::{
    ColorBlend, ColorOverLife, Emitter, Gradient, InitModifier, Orient, ParticleBlend,
    ShapeDimension, Spawner, Value,
};
use render_engine::wgpu::{AddressMode, TextureFormat};

use crate::gpu::{Gpu, WIND};
use crate::ground::scatter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The beat of an engine that has it easy, white.
    Steam,
    /// The beat of one that works hard, grey.
    Smoke,
    /// From the cylinders of an engine that starts, sideways.
    Jet,
    /// What rises from an engine that stands.
    Wisp,
    /// From the tall chimney of a works.
    Stack,
    /// From a house's fire.
    Hearth,
    /// Off a furnace's mouth.
    Blaze,
}

/// A puff of smoke: what kind and where. It leaves along the place's y.
#[derive(Clone, Copy, Debug)]
pub struct Breath {
    pub kind: Kind,
    pub at: Vec3,
    pub way: Vec3,
}

impl Breath {
    /// One that goes up.
    #[must_use]
    pub fn up(kind: Kind, at: Vec3) -> Self {
        let way = Vec3::Y;
        Self { kind, at, way }
    }
}

/// How a kind of smoke looks and moves.
struct Look {
    kind: Kind,
    capacity: u32,
    /// Metres a second when it leaves, slowest and fastest, and how far off its way, in radians.
    speed: [f32; 2],
    spread: f32,
    /// What pulls it up or down (metres a second squared), and how much of the wind it feels.
    lift: f32,
    wind: f32,
    life: [f32; 2],
    /// Metres across when it leaves, soon after, and at its end.
    size: [f32; 3],
    color: Vec3,
    /// How thick it is when it leaves and when it has grown; at its end it is gone.
    thick: [f32; 2],
}

const LOOKS: [Look; 7] = [
    Look {
        kind: Kind::Steam,
        capacity: 1_536,
        speed: [4.2, 6.2],
        spread: 0.16,
        lift: -0.9,
        wind: 0.9,
        life: [2.0, 3.6],
        size: [1.9, 4.6, 8.0],
        color: Vec3::new(0.80, 0.82, 0.84),
        thick: [0.85, 0.50],
    },
    Look {
        kind: Kind::Smoke,
        capacity: 1_536,
        speed: [5.5, 7.8],
        spread: 0.17,
        lift: -1.0,
        wind: 0.9,
        life: [3.0, 5.4],
        size: [2.1, 5.6, 10.5],
        color: Vec3::new(0.25, 0.25, 0.26),
        thick: [0.85, 0.46],
    },
    Look {
        kind: Kind::Jet,
        capacity: 512,
        speed: [2.6, 4.4],
        spread: 0.30,
        lift: 0.5,
        wind: 0.4,
        life: [0.6, 1.2],
        size: [0.8, 2.6, 4.4],
        color: Vec3::new(0.84, 0.86, 0.88),
        thick: [0.55, 0.26],
    },
    Look {
        kind: Kind::Wisp,
        capacity: 512,
        speed: [1.5, 2.3],
        spread: 0.14,
        lift: -0.1,
        wind: 0.35,
        life: [1.6, 3.0],
        size: [1.0, 2.4, 4.6],
        color: Vec3::new(0.62, 0.64, 0.66),
        thick: [0.42, 0.22],
    },
    Look {
        kind: Kind::Stack,
        capacity: 1_024,
        speed: [2.6, 3.8],
        spread: 0.12,
        lift: -0.05,
        wind: 0.42,
        life: [7.0, 12.0],
        size: [3.4, 9.5, 20.0],
        color: Vec3::new(0.17, 0.165, 0.16),
        thick: [0.50, 0.24],
    },
    Look {
        kind: Kind::Hearth,
        capacity: 512,
        speed: [0.9, 1.5],
        spread: 0.18,
        lift: 0.0,
        wind: 0.22,
        life: [4.0, 7.0],
        size: [1.0, 2.7, 5.4],
        color: Vec3::new(0.42, 0.43, 0.45),
        thick: [0.26, 0.13],
    },
    Look {
        kind: Kind::Blaze,
        capacity: 256,
        speed: [2.0, 3.4],
        spread: 0.24,
        lift: 0.6,
        wind: 0.3,
        life: [0.5, 1.1],
        size: [2.6, 2.4, 0.8],
        color: Vec3::new(1.6, 0.55, 0.10),
        thick: [0.50, 0.28],
    },
];

impl Look {
    fn emitter(&self, seed: u32) -> Emitter {
        let range = |[min, max]: [f32; 2]| Value::Uniform { min, max };
        let size = |at, metres| (at, Vec2::splat(metres));
        let color = |at, thick: f32| -> (f32, Vec4) { (at, self.color.extend(thick)) };
        let [first, grown, last] = self.size;
        Emitter {
            capacity: self.capacity,
            spawner: Spawner::once(0.0),
            seed,
            init: vec![
                InitModifier::PositionSphere {
                    center: Vec3::ZERO,
                    radius: first * 0.22,
                    dimension: ShapeDimension::Volume,
                },
                InitModifier::VelocityCone {
                    direction: Vec3::Y,
                    spread: self.spread,
                    speed: range(self.speed),
                },
                InitModifier::Lifetime(range(self.life)),
            ],
            accel: Vec3::new(WIND.x * self.wind, self.lift, WIND.y * self.wind),
            size_over_life: Some(Gradient::new(vec![
                size(0.0, first),
                size(0.3, grown),
                size(1.0, last),
            ])),
            color_over_life: Some(ColorOverLife {
                gradient: Gradient::new(vec![
                    color(0.0, self.thick[0]),
                    color(0.35, self.thick[1]),
                    color(1.0, 0.0),
                ]),
                blend: ColorBlend::Overwrite,
            }),
            orient: Orient::CameraPlane,
            texture: None,
            roundness: 0.0,
            depth_fade: 0.8,
            lighting: None,
            fog: false,
            blend: ParticleBlend::Alpha,
            active: false,
            cosmetic: true,
        }
    }
}

/// The picture's texels along a side.
const SIDE: usize = 64;

/// A soft, ragged cloud, white, thinner outwards.
fn picture() -> TextureData {
    let luck = |index: usize, salt: f64| scatter(DVec2::new(index as f64, salt));
    let lobes: Vec<(Vec2, f32)> = (0..19)
        .map(|index| {
            let way = Vec2::from_angle(luck(index, 1.0) * std::f32::consts::TAU);
            let size = 0.26 + 0.26 * luck(index, 3.0);
            (way * 0.62 * luck(index, 2.0).sqrt(), size)
        })
        .collect();
    let mut level: Vec<f32> = (0..SIDE * SIDE)
        .map(|index| {
            let at = Vec2::new((index % SIDE) as f32, (index / SIDE) as f32) + 0.5;
            let at = at / SIDE as f32 * 2.0 - 1.0;
            let thick = lobes.iter().map(|(middle, size)| {
                let off = at.distance(*middle) / size;
                0.55 * (1.0 - off * off).max(0.0)
            });
            let edge = ((1.0 - 1.0 / SIDE as f32 - at.length()) * 2.4).clamp(0.0, 1.0);
            (1.0 - (-1.7 * thick.sum::<f32>()).exp()) * edge
        })
        .collect();
    let mut levels = Vec::new();
    let mut side = SIDE;
    loop {
        let texel = |thick: &f32| [255, 255, 255, (thick * 255.0) as u8];
        levels.push(level.iter().flat_map(texel).collect());
        if side == 1 {
            break;
        }
        let half = side / 2;
        level = (0..half * half)
            .map(|index| {
                let at = index / half * 2 * side + index % half * 2;
                (level[at] + level[at + 1] + level[at + side] + level[at + side + 1]) / 4.0
            })
            .collect();
        side = half;
    }
    TextureData {
        width: SIDE as u32,
        height: SIDE as u32,
        format: TextureFormat::Rgba8UnormSrgb,
        levels,
        sampler: Sampler {
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..Sampler::default()
        },
    }
}

/// The smoke in the air.
pub struct Smoke {
    /// The effect of each of [`LOOKS`].
    effects: [usize; LOOKS.len()],
}

impl Smoke {
    pub fn new(gpu: &mut Gpu) -> Self {
        let picture = picture();
        let effects = std::array::from_fn(|index| {
            gpu.add_emitter(&LOOKS[index].emitter(index as u32 + 1), &picture)
        });
        Self { effects }
    }

    /// Lets `breaths` out and all that is in the air go on for `seconds`.
    pub fn blow(&self, gpu: &mut Gpu, breaths: impl Iterator<Item = Breath>, seconds: f32) {
        for Breath { kind, at, way } in breaths {
            let turn = Quat::from_rotation_arc(Vec3::Y, way);
            let place = Mat4::from_rotation_translation(turn, at);
            let look = LOOKS.iter().position(|look| look.kind == kind);
            gpu.burst(self.effects[look.expect("every kind has a look")], 1, place);
        }
        if seconds > 0.0 {
            gpu.step(seconds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_puff_is_thick_in_the_middle_and_nothing_at_its_edge() {
        let picture = picture();
        let alpha = |x: usize, y: usize| picture.levels[0][(y * SIDE + x) * 4 + 3];
        assert!(alpha(SIDE / 2, SIDE / 2) > 90);
        for index in 0..SIDE {
            let last = SIDE - 1;
            for (x, y) in [(index, 0), (index, last), (0, index), (last, index)] {
                assert_eq!(alpha(x, y), 0);
            }
        }
        assert_eq!(picture.levels.len(), 7);
    }
}
