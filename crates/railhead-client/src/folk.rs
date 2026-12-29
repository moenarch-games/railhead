//! People, animals and their things by the names of asset-tooling's railway-people kit, and how one of them moves: near the
//! camera a skeleton between two movements, farther away a still figure like many others.
use std::collections::BTreeMap;
use std::rc::Rc;

use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4};
use render_engine::mesh::MeshData;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, SkinId, World as Drawn,
};
use render_engine_animation::{BlendWorkspace, Clip, ClipSample, Skeleton, Transform};
use render_engine_kits::texture::Encoding;
use render_engine_kits::{Kit as Files, Loader};

use crate::stand::copy;

const PREFIX: &str = "railway-people.";
/// How much larger than life people and animals are, to go with the doors of the kit's coaches.
pub const LARGE: f32 = 1.32;
/// Within this one sees them move, and within that that they are there at all.
const NEAR: f32 = 270.0;
const FAR: f32 = 950.0;
/// Seconds from one movement to the next.
const FADE: f32 = 0.35;

/// A movement on its figure.
pub struct Motion {
    clip: Clip,
    /// How fast it goes, in metres a second, on a figure of the kit's own size.
    pub speed: f32,
}

/// Somebody, or a kind of animal.
pub struct Figure {
    mesh: MeshId,
    material: MaterialId,
    skeleton: Skeleton,
    rest: Vec<Transform>,
    /// Two still poses for those far away.
    still: [MeshId; 2],
    motions: Rc<BTreeMap<String, Motion>>,
}

/// The kit in the renderer's world.
pub struct Folk {
    figures: BTreeMap<String, Rc<Figure>>,
    things: BTreeMap<String, (MeshId, MaterialId)>,
}

/// `mesh` as `palette` bends it.
fn bent(mesh: &MeshData, palette: &[Mat4]) -> MeshData {
    let place = |index: usize| {
        let joints = mesh.joints[index].into_iter();
        let weights = mesh.weights[index].to_array();
        joints
            .zip(weights)
            .fold(Mat4::ZERO, |sum, (joint, weight)| {
                sum + palette[usize::from(joint)] * weight
            })
    };
    let mut still = mesh.clone();
    for index in 0..mesh.positions.len() {
        let place = place(index);
        still.positions[index] = place.transform_point3(mesh.positions[index]);
        still.normals[index] = place
            .transform_vector3(mesh.normals[index])
            .normalize_or(Vec3::Y);
    }
    (still.joints, still.weights) = (Vec::new(), Vec::new());
    still
}

impl Folk {
    /// Puts the kit in `tar` into `world`.
    ///
    /// # Errors
    ///
    /// If `tar` is not the railway-people kit.
    pub fn new(world: &mut Drawn, tar: &[u8]) -> Result<Self, String> {
        let kit = Files::open(crate::kit::unpack(tar)?).map_err(|error| error.to_string())?;
        let said = kit
            .descriptor()
            .ok_or("the people are not described")?
            .clone();
        let mut loader = Loader::new(Encoding::Rgba8);
        let mut figures = BTreeMap::new();
        let mut things = BTreeMap::new();
        let mut people: Option<Rc<BTreeMap<String, Motion>>> = None;
        // Everybody shares one plain material.
        let mut plain = None;
        let keys: Vec<String> = kit.keys().map(str::to_owned).collect();
        for key in keys {
            let name = key.strip_prefix(PREFIX).unwrap_or(&key).to_owned();
            let (kind, own) = name.split_once('.').unwrap_or((&name, ""));
            if kind == "motion" {
                continue;
            }
            let fail = |error: render_engine_kits::Error| error.to_string();
            let scene = kit.scene(&key, "default").map_err(fail)?;
            let part = scene
                .parts
                .first()
                .ok_or_else(|| format!("{key} is empty"))?;
            let made = match (kind, plain) {
                ("animal", _) | (_, None) => {
                    let mut standard =
                        loader.material(world, &kit, &part.material).map_err(fail)?;
                    standard.reflectance = 0.2;
                    world.add_material(&standard)
                }
                (_, Some(plain)) => plain,
            };
            if kind != "animal" {
                plain = Some(made);
            }
            let Some(skin) = part.skin.map(|skin| &scene.skins[skin]) else {
                things.insert(own.to_owned(), (world.add_mesh(&part.mesh), made));
                continue;
            };
            let read = |clips: Vec<Clip>, speed: &dyn Fn(&str) -> Option<f64>| {
                let motions = clips.into_iter().map(|clip| {
                    let speed = speed(clip.name()).unwrap_or(0.0) as f32;
                    (clip.name().to_owned(), Motion { clip, speed })
                });
                Rc::new(motions.collect::<BTreeMap<_, _>>())
            };
            let motions = if kind == "animal" {
                let speed = |name: &str| said["animals"][own][name]["metresPerSecond"].as_f64();
                read(skin.clips.clone(), &speed)
            } else if let Some(known) = &people {
                known.clone()
            } else {
                let clips = said["motions"]["clips"].as_array();
                let speed = |name: &str| {
                    let clip = clips?.iter().find(|clip| clip["name"] == name)?;
                    clip["metresPerSecond"].as_f64()
                };
                let from = format!("{PREFIX}motion.people");
                let clips = kit.clips(&from, "default", &skin.skeleton).map_err(fail)?;
                people.insert(read(clips, &speed)).clone()
            };
            let rest = skin.skeleton.rest_pose();
            let coarse = kit.scene(&key, "lod1").ok();
            let coarse = coarse.as_ref().and_then(|scene| scene.parts.first());
            let far = coarse.map_or(&part.mesh, |part| &part.mesh);
            let poses = if kind == "animal" {
                [("Eat", 0.3), ("Idle", 0.2)]
            } else {
                [("stand", 0.2), ("walk", 0.12)]
            };
            let still = poses.map(|(name, share)| {
                let mut pose = rest.clone();
                if let Some(motion) = motions.get(name) {
                    let time = motion.clip.duration() * share;
                    // A clip of the kit fits its own skeleton.
                    let _ = motion.clip.sample(time, &mut pose);
                }
                world.add_mesh(&bent(far, &skin.skeleton.palette(&pose)))
            });
            let figure = Figure {
                mesh: world.add_mesh(&part.mesh),
                material: made,
                skeleton: skin.skeleton.clone(),
                rest,
                still,
                motions,
            };
            figures.insert(own.to_owned(), Rc::new(figure));
        }
        Ok(Self { figures, things })
    }

    /// Somebody by name.
    ///
    /// # Panics
    ///
    /// If the kit has nobody of that name, which a test rules out for the names the game uses.
    #[must_use]
    pub fn figure(&self, name: &str) -> Rc<Figure> {
        let figure = self.figures.get(name);
        figure
            .unwrap_or_else(|| panic!("the kit has no {name}"))
            .clone()
    }

    /// A thing at `place`.
    ///
    /// # Panics
    ///
    /// As [`Self::figure`].
    #[must_use]
    pub fn thing(&self, name: &str, place: Mat4) -> Instance {
        let thing = self.things.get(name);
        let (mesh, material) = thing.unwrap_or_else(|| panic!("the kit has no {name}"));
        Instance {
            shadow: ShadowCasting {
                sun_cascades: 2,
                ..ShadowCasting::ALL
            },
            ..copy(*mesh, *material, place)
        }
    }
}

/// Upright at `at`, looking along `heading`, `size` times the kit's.
#[must_use]
pub fn upright(at: DVec3, heading: DVec2, size: f32) -> Mat4 {
    let turn = Quat::from_rotation_y(heading.x.atan2(heading.y) as f32);
    Mat4::from_scale_rotation_translation(Vec3::splat(size), turn, at.as_vec3())
}

/// What one of them is doing at the moment, and since when.
struct Act {
    motion: String,
    /// How far into its movement it is, in seconds.
    time: f32,
}

/// One of them on the map.
pub struct Actor {
    figure: Rc<Figure>,
    pub at: DVec3,
    /// Where it looks.
    pub heading: DVec2,
    pub size: f32,
    tint: Vec3,
    act: Act,
    /// What it did before, while that fades, and how much of that is over.
    before: Option<(Act, f32)>,
    /// How fast it goes, for a movement that goes somewhere.
    pace: f32,
    skin: Option<SkinId>,
    shown: Option<InstanceId>,
}

/// What posing needs over and over.
#[derive(Default)]
pub struct Poses {
    workspace: BlendWorkspace,
    pose: Vec<Transform>,
    palette: Vec<Mat4>,
}

impl Actor {
    /// `luck` from nothing to one tells it from others like it: its size, its clothes and where in its movement it
    /// begins.
    #[must_use]
    pub fn new(folk: &Folk, name: &str, at: DVec3, heading: DVec2, luck: f32) -> Self {
        let figure = folk.figure(name);
        let tone = 0.84 + 0.32 * (luck * 7.3).fract();
        let warm = 0.94 + 0.12 * (luck * 13.7).fract();
        let size = match name {
            "boy" | "girl" => 0.62 + 0.14 * (luck * 5.1).fract(),
            "lady" | "matron" | "maid" | "countrywoman" => 0.90 + 0.07 * (luck * 5.1).fract(),
            _ => 0.95 + 0.09 * (luck * 5.1).fract(),
        };
        let motion = if figure.motions.contains_key("stand") {
            "stand"
        } else {
            "Idle"
        };
        Self {
            figure,
            at,
            heading,
            size: size * LARGE,
            tint: Vec3::new(tone * warm, tone, tone / warm),
            act: Act {
                motion: motion.to_owned(),
                time: 40.0 * luck,
            },
            before: None,
            pace: 0.0,
            skin: None,
            shown: None,
        }
    }

    /// Begins to do `motion`, if it is not at it; `pace` is how fast it goes meanwhile.
    pub fn play(&mut self, motion: &str, pace: f32) {
        self.pace = pace;
        if self.act.motion == motion {
            return;
        }
        // Both feet of two gaits go on from where they are.
        let phase = |name: &str, time: f32| {
            let motion = &self.figure.motions[name];
            (motion.speed > 0.0).then(|| (time / motion.clip.duration()).fract())
        };
        let next = &self.figure.motions[motion];
        let time = match phase(&self.act.motion, self.act.time) {
            Some(phase) if next.speed > 0.0 => phase * next.clip.duration(),
            _ => (self.act.time * 1.7).rem_euclid(next.clip.duration()),
        };
        let act = Act {
            motion: motion.to_owned(),
            time,
        };
        let before = std::mem::replace(&mut self.act, act);
        self.before = Some((before, 0.0));
    }

    #[must_use]
    pub fn is_at(&self, motion: &str) -> bool {
        self.act.motion == motion
    }

    /// Goes `metres` towards `to` and looks there; whether it has arrived.
    pub fn go(&mut self, to: DVec3, metres: f64, seconds: f32) -> bool {
        let way = to - self.at;
        let flat = DVec2::new(way.x, way.z);
        let far = flat.length();
        if far > 1e-3 {
            self.turn(flat / far, seconds);
        }
        if far <= metres {
            self.at = to;
            return true;
        }
        self.at += way * (metres / far);
        false
    }

    /// Turns towards `wanted` as fast as somebody does.
    pub fn turn(&mut self, wanted: DVec2, seconds: f32) {
        let angle = self.heading.angle_to(wanted);
        let most = f64::from(seconds) * 5.0;
        self.heading = DVec2::from_angle(angle.clamp(-most, most)).rotate(self.heading);
    }

    /// Goes on for `seconds` and is drawn as it is seen from `eye`.
    pub fn show(&mut self, world: &mut Drawn, poses: &mut Poses, eye: Vec3, seconds: f32) {
        let far = self.at.as_vec3().distance(eye);
        for act in [
            Some(&mut self.act),
            self.before.as_mut().map(|(act, _)| act),
        ]
        .into_iter()
        .flatten()
        {
            let speed = self.figure.motions[&act.motion].speed * self.size;
            let rate = if speed > 0.0 { self.pace / speed } else { 1.0 };
            act.time += seconds * rate;
        }
        if let Some((_, over)) = &mut self.before {
            *over += seconds / FADE;
            if *over >= 1.0 {
                self.before = None;
            }
        }
        let place = upright(self.at, self.heading, self.size);
        if far > FAR {
            self.hide(world);
            return;
        }
        let shadow = |cascades| ShadowCasting {
            sun_cascades: cascades,
            ..ShadowCasting::ALL
        };
        let appearance = Appearance {
            tint: self.tint,
            ..Appearance::DEFAULT
        };
        let instance = if far > NEAR {
            self.drop_skin(world);
            let motion = &self.figure.motions[&self.act.motion];
            let walks = usize::from(motion.speed > 0.0 || self.act.motion == "LookAround");
            Instance {
                shadow: shadow(1),
                appearance,
                ..copy(self.figure.still[walks], self.figure.material, place)
            }
        } else {
            self.pose(poses);
            let skin = match self.skin {
                Some(skin) => {
                    world.set_skin(skin, &poses.palette);
                    skin
                }
                None => {
                    // A skinned and a still mesh are not one instance.
                    self.hide(world);
                    *self.skin.insert(world.add_skin(&poses.palette))
                }
            };
            Instance {
                skin: Some(skin),
                shadow: shadow(2),
                appearance,
                ..copy(self.figure.mesh, self.figure.material, place)
            }
        };
        match self.shown {
            Some(id) => world.set_instance(id, instance),
            None => self.shown = Some(world.add_instance(instance)),
        }
    }

    /// The pose of the moment, into `poses`.
    fn pose(&self, poses: &mut Poses) {
        let sample = |act: &Act, weight: f32| {
            let clip = &self.figure.motions[&act.motion].clip;
            ClipSample {
                clip,
                time: act.time.rem_euclid(clip.duration().max(1e-3)),
                weight,
            }
        };
        let rest = &self.figure.rest;
        poses.pose.clone_from(rest);
        let over = self
            .before
            .as_ref()
            .map_or(1.0, |(_, over)| over.clamp(0.0, 1.0));
        let over = over * over * (3.0 - 2.0 * over);
        let mut samples = vec![sample(&self.act, over.max(1e-3))];
        samples.extend(self.before.as_ref().map(|(act, _)| sample(act, 1.0 - over)));
        // The clips were read for this skeleton.
        let _ = poses.workspace.sample(&samples, rest, &mut poses.pose);
        self.figure
            .skeleton
            .palette_into(&poses.pose, &mut poses.palette);
    }

    fn drop_skin(&mut self, world: &mut Drawn) {
        if let Some(skin) = self.skin.take() {
            if let Some(id) = self.shown.take() {
                world.remove_instance(id);
            }
            world.remove_skin(skin);
        }
    }

    /// Takes it off the map.
    pub fn hide(&mut self, world: &mut Drawn) {
        self.drop_skin(world);
        if let Some(id) = self.shown.take() {
            world.remove_instance(id);
        }
    }
}

/// A thing that moves with somebody or stays where it was set down.
#[derive(Default)]
pub struct Prop(Option<InstanceId>);

impl Prop {
    /// Shows `thing`, or nothing; far from `eye` it is nothing either.
    pub fn show(&mut self, world: &mut Drawn, thing: Option<Instance>, eye: Vec3) {
        let is_near = |thing: &Instance| {
            let at: Vec4 = thing.world_from_local.w_axis;
            at.truncate().distance(eye) < FAR
        };
        match (thing.filter(is_near), self.0) {
            (Some(thing), Some(id)) => world.set_instance(id, thing),
            (Some(thing), None) => self.0 = Some(world.add_instance(thing)),
            (None, Some(id)) => {
                world.remove_instance(id);
                self.0 = None;
            }
            (None, None) => {}
        }
    }
}
