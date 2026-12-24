//! The game drawn: keeps render-engine's world in step with the simulation's.
use std::collections::BTreeMap;

use glam::{DVec2, DVec3, Mat3, Mat4, Quat, Vec3, Vec4};
use railhead_sim::geometry::perp;
use railhead_sim::places::SiteKind;
use railhead_sim::survey::Survey;
use railhead_sim::terrain::{MAP_SIZE, Terrain};
use railhead_sim::track::{Segment, SegmentId, TrainId};
use railhead_sim::train::{Doing, ENGINE_LENGTH, TICKS_PER_SECOND, Train, WAGON_LENGTH};
use railhead_sim::world::World;
use render_engine::material::{AlphaMode, Sampler, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::scene::{Ambient, Fog, FogFalloff, Scene, ShadowMapSizes, Sun, SunShadows};
use render_engine::wgpu;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World as Drawn,
};

use crate::bridges;
use crate::camera::Camera;
use crate::ground::{self, CHUNKS};
use crate::kit::{self, Kit};
use crate::models;
use crate::ui::rgb;

/// Metres of track in one mesh, so that what is out of sight is not drawn.
const PIECE: f64 = 160.0;
/// The part of an engine's length that is its tender.
const TENDER_LENGTH: f64 = 9.0;
/// Between trees that stand in a wood.
const TREES_APART: f64 = 17.0;
/// Trees keep this far from the track.
const CLEARED: f64 = 13.0;
/// Puffs of smoke in the air at once.
const PUFFS: usize = 160;
/// How long a puff lasts, in game seconds.
const PUFF_LIFE: f32 = 3.2;

/// A segment as drawn: what it looked like and its pieces.
struct Laid {
    length: f64,
    station: bool,
    pieces: Vec<(MeshId, InstanceId)>,
    /// The platform, the station's house and the parts of bridges.
    parts: Vec<InstanceId>,
}

struct Tree {
    at: DVec2,
    place: Instance,
    standing: Option<InstanceId>,
}

/// Something shown over the map for the tool in hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub points: Vec<(DVec3, DVec2)>,
    pub half: f32,
    pub color: u32,
}

#[derive(Clone, Copy)]
struct Puff {
    at: Vec3,
    age: f32,
    size: f32,
}

pub struct View {
    kit: Kit,
    ground: MaterialId,
    chunks: Vec<(MeshId, InstanceId)>,
    /// Everything that never changes on this map.
    fixed: Vec<InstanceId>,
    /// Meshes of this map alone.
    owned: Vec<MeshId>,
    trees: Vec<Tree>,
    laid: BTreeMap<SegmentId, Laid>,
    /// The rolling stock's instances, reused every frame.
    stock: Vec<InstanceId>,
    puffs: Vec<Puff>,
    drawn_puffs: Vec<InstanceId>,
    /// Game seconds until each engine's next puff.
    chuffs: BTreeMap<TrainId, f32>,
    marks: Vec<(Mark, MeshId, MaterialId, InstanceId)>,
    /// What is planned and not built, in a colour one sees through.
    ghost: MaterialId,
    ghosts: Vec<InstanceId>,
}

/// One copy of `mesh` at `place`.
fn copy(mesh: MeshId, material: MaterialId, place: Mat4) -> Instance {
    Instance {
        mesh,
        material,
        world_from_local: place,
        skin: None,
        shadow: ShadowCasting::ALL,
        appearance: Appearance::DEFAULT,
        previous_world_from_local: None,
    }
}

/// One copy of `model` on the ground at `at`.
fn placed(model: kit::Model, at: DVec3, facing: DVec2) -> Instance {
    let turn = Quat::from_rotation_y(-facing.y.atan2(facing.x) as f32);
    let place = Mat4::from_rotation_translation(turn, at.as_vec3());
    copy(model.mesh, model.material, place)
}

impl View {
    /// Draws `sim`'s map into the empty `world`.
    pub fn new(world: &mut Drawn, sim: &World) -> Self {
        let kit = Kit::new(world);
        let (side, levels) = ground::grain();
        let grain = world.add_texture(&TextureData {
            width: side,
            height: side,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            levels,
            sampler: Sampler {
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: Some(8),
            },
        });
        let ground = world.add_material(&StandardMaterial {
            base_color_texture: Some(grain),
            perceptual_roughness: 0.95,
            reflectance: 0.2,
            ..StandardMaterial::color(Vec3::ONE)
        });
        let ghost = world.add_material(&StandardMaterial {
            base_color: rgb(0xb9f0a0).extend(0.55),
            alpha_mode: AlphaMode::Blend,
            ..StandardMaterial::default()
        });
        let mut view = Self {
            ghost,
            ghosts: Vec::new(),
            kit,
            ground,
            chunks: Vec::new(),
            fixed: Vec::new(),
            owned: Vec::new(),
            trees: Vec::new(),
            laid: BTreeMap::new(),
            stock: Vec::new(),
            puffs: Vec::new(),
            drawn_puffs: Vec::new(),
            chuffs: BTreeMap::new(),
            marks: Vec::new(),
        };
        view.settle(world, sim);
        view
    }

    /// Shows another game's map instead.
    pub fn replace(&mut self, world: &mut Drawn, sim: &World) {
        for (mesh, instance) in self.chunks.drain(..) {
            world.remove_instance(instance);
            world.remove_mesh(mesh);
        }
        let trees = self.trees.drain(..).filter_map(|tree| tree.standing);
        let instances = self.fixed.drain(..).chain(self.stock.drain(..));
        for instance in instances.chain(trees).chain(self.drawn_puffs.drain(..)) {
            world.remove_instance(instance);
        }
        for mesh in self.owned.drain(..) {
            world.remove_mesh(mesh);
        }
        for (_, laid) in std::mem::take(&mut self.laid) {
            lift(world, laid);
        }
        self.puffs.clear();
        self.chuffs.clear();
        self.mark(world, &[]);
        show(world, &mut self.ghosts, &[]);
        self.settle(world, sim);
    }

    /// Puts the land, the water, the places and the trees of `sim` into `world`.
    fn settle(&mut self, world: &mut Drawn, sim: &World) {
        let land = &sim.land;
        for row in 0..CHUNKS {
            for column in 0..CHUNKS {
                let mesh = world.add_mesh(&ground::chunk(land, &sim.sites, &[], (column, row)));
                let instance = world.add_instance(Instance {
                    shadow: ShadowCasting::NONE,
                    ..copy(mesh, self.ground, Mat4::IDENTITY)
                });
                self.chunks.push((mesh, instance));
            }
        }
        let edge = world.add_mesh(&ground::edge(land));
        self.owned.push(edge);
        self.fixed.push(world.add_instance(Instance {
            shadow: ShadowCasting::NONE,
            ..copy(edge, self.ground, Mat4::IDENTITY)
        }));
        let water = world.add_mesh(&MeshData::shape(render_engine::mesh::Shape::Plane(
            glam::Vec2::splat(MAP_SIZE as f32),
        )));
        self.owned.push(water);
        let sheen = world.add_material(&StandardMaterial {
            perceptual_roughness: 0.18,
            reflectance: 0.6,
            alpha_mode: AlphaMode::Blend,
            base_color: rgb(0x3f6c78).extend(0.8),
            ..StandardMaterial::default()
        });
        let level = Vec3::Y * land.water_level() as f32;
        self.fixed.push(world.add_instance(Instance {
            shadow: ShadowCasting::NONE,
            ..copy(water, sheen, Mat4::from_translation(level))
        }));

        let on_ground = |at: DVec2| DVec3::new(at.x, land.height(at), at.y);
        for site in &sim.sites {
            if site.kind == SiteKind::Town {
                let middle = site.houses.iter().enumerate().min_by(|a, b| {
                    let far = |house: &(usize, &railhead_sim::places::Building)| {
                        house.1.at.distance_squared(site.at)
                    };
                    far(a).total_cmp(&far(b))
                });
                let church = middle.map(|(index, _)| index);
                for (index, house) in site.houses.iter().enumerate() {
                    let name = if church == Some(index) {
                        kit::CHURCH
                    } else {
                        let sorts = kit::HOUSES.len() as f32 - 0.01;
                        kit::HOUSES[(ground::scatter(house.at.round()) * sorts) as usize]
                    };
                    let place = placed(self.kit.get(name), on_ground(house.at), house.facing);
                    self.fixed.push(world.add_instance(place));
                }
            } else if let Some(name) = kit::site(site.kind) {
                let place = placed(self.kit.get(name), on_ground(site.at), site.facing);
                self.fixed.push(world.add_instance(place));
            }
        }
        let trees = kit::TREES.map(|name| self.kit.get(name));
        self.trees = plant(sim)
            .map(|(at, luck)| {
                let leafy = ground::scatter((at / 210.0).round()) + luck * 0.5 > 0.8;
                let size = 0.75 + 0.55 * ground::scatter(at.round() + 7.0);
                let turn = Quat::from_rotation_y(luck * 6.0);
                let place = Mat4::from_scale_rotation_translation(
                    Vec3::splat(size),
                    turn,
                    on_ground(at).as_vec3(),
                );
                let place = Instance {
                    shadow: ShadowCasting {
                        sun_cascades: 2,
                        ..ShadowCasting::ALL
                    },
                    appearance: Appearance {
                        tint: Vec3::splat(0.8 + 0.4 * luck),
                        ..Appearance::DEFAULT
                    },
                    ..copy(
                        trees[usize::from(leafy)].mesh,
                        trees[usize::from(leafy)].material,
                        place,
                    )
                };
                Tree {
                    at,
                    standing: Some(world.add_instance(place)),
                    place,
                }
            })
            .collect();
        self.lay(world, sim);
    }

    /// Brings the track, the stations and the ground under them up to date.
    fn lay(&mut self, world: &mut Drawn, sim: &World) {
        let segments = &sim.network.segments;
        let mut changed: Vec<(usize, usize)> = Vec::new();
        let same = |laid: &Laid, segment: &Segment| {
            laid.length == segment.length() && laid.station == segment.station.is_some()
        };
        let gone: Vec<SegmentId> = self
            .laid
            .iter()
            .filter(|(id, laid)| segments.get(id).is_none_or(|segment| !same(laid, segment)))
            .map(|(id, _)| *id)
            .collect();
        if gone.is_empty() && self.laid.len() == segments.len() {
            return;
        }
        for id in gone {
            let laid = self.laid.remove(&id).expect("it was just found");
            for (_, instance) in &laid.pieces {
                let at = world.instance(*instance).world_from_local.w_axis;
                let chunk =
                    |v: f32| ((f64::from(v) + MAP_SIZE / 2.0) / MAP_SIZE * CHUNKS as f64) as usize;
                // A piece's origin is its middle: the chunks around it hold all of it.
                let (column, row) = (chunk(at.x), chunk(at.z));
                for row in row.saturating_sub(1)..=(row + 1).min(CHUNKS - 1) {
                    for column in column.saturating_sub(1)..=(column + 1).min(CHUNKS - 1) {
                        changed.push((column, row));
                    }
                }
            }
            lift(world, laid);
        }
        for (id, segment) in segments {
            if self.laid.contains_key(id) {
                continue;
            }
            changed.extend(ground::touched(segment));
            let laid = self.put(world, sim, segment);
            self.laid.insert(*id, laid);
        }
        changed.sort_unstable();
        changed.dedup();
        for (column, row) in changed {
            let near: Vec<&Segment> = segments
                .values()
                .filter(|segment| ground::touched(segment).contains(&(column, row)))
                .collect();
            let (mesh, _) = self.chunks[row * CHUNKS + column];
            let ground = ground::chunk(&sim.land, &sim.sites, &near, (column, row));
            world.set_mesh(mesh, &ground);
        }
        self.clear_trees(world, sim);
    }

    fn put(&self, world: &mut Drawn, sim: &World, segment: &Segment) -> Laid {
        let length = segment.length();
        let count = (length / PIECE).ceil().max(1.0) as usize;
        let pieces = (0..count)
            .map(|index| {
                let along = |index: usize| length * index as f64 / count as f64;
                let (from, to) = (along(index), along(index + 1));
                let origin = segment.rails((from + to) / 2.0).0;
                let mesh = world.add_mesh(&models::track(segment, from, to, origin));
                let instance = world.add_instance(Instance {
                    shadow: ShadowCasting::NONE,
                    ..copy(
                        mesh,
                        self.kit.plain,
                        Mat4::from_translation(origin.as_vec3()),
                    )
                });
                (mesh, instance)
            })
            .collect();
        let mut parts = Vec::new();
        for bridge in &segment.bridges {
            for (name, place) in bridges::parts(|along| segment.rails(along), bridge, &sim.land) {
                let model = self.kit.get(name);
                parts.push(world.add_instance(copy(model.mesh, model.material, place)));
            }
        }
        if segment.station.is_some() {
            let mut beside = |name: &str, along: f64| {
                let (at, _) = segment.rails(along);
                let (_, heading) = segment.path.at(along);
                let left = -perp(heading) * f64::from(models::PLATFORM_ASIDE);
                let at = at + DVec3::new(left.x, 0.0, left.y);
                parts.push(world.add_instance(placed(self.kit.get(name), at, heading)));
            };
            beside(kit::STATION, length / 2.0);
            let count = (length / models::PLATFORM_PIECE).round().max(1.0) as usize;
            for index in 0..count {
                beside(kit::PLATFORM, length * (index as f64 + 0.5) / count as f64);
            }
        }
        Laid {
            length,
            station: segment.station.is_some(),
            pieces,
            parts,
        }
    }

    /// Fells the trees in the way of the railway; where it is taken up they stand again.
    fn clear_trees(&mut self, world: &mut Drawn, sim: &World) {
        for tree in &mut self.trees {
            let station = sim.stations.values().any(|station| {
                station.at.distance(tree.at) < 90.0 && {
                    let from = tree.at - station.at;
                    from.dot(perp(station.heading)).abs() < 26.0
                }
            });
            let free = !station && sim.network.nearest(tree.at, CLEARED).is_none();
            match (free, tree.standing) {
                (true, None) => tree.standing = Some(world.add_instance(tree.place)),
                (false, Some(id)) => {
                    world.remove_instance(id);
                    tree.standing = None;
                }
                _ => {}
            }
        }
    }

    /// Brings everything up to date with `sim`, `ahead` of a tick past its last one, after
    /// `seconds` of game time.
    pub fn update(&mut self, world: &mut Drawn, sim: &World, ahead: f64, seconds: f32) {
        self.lay(world, sim);
        let mut shown = Vec::new();
        for (id, train) in &sim.trains {
            let first = shown.len();
            self.couple(sim, train, ahead, &mut shown);
            self.chuff(*id, train, shown[first].world_from_local, seconds);
        }
        self.chuffs.retain(|id, _| sim.trains.contains_key(id));
        show(world, &mut self.stock, &shown);

        for puff in &mut self.puffs {
            puff.age += seconds;
            puff.at += Vec3::new(1.4, 4.2 - puff.age, 0.6) * seconds;
        }
        self.puffs.retain(|puff| puff.age < PUFF_LIFE);
        let puff_model = self.kit.get(kit::PUFF);
        let clouds: Vec<Instance> = self
            .puffs
            .iter()
            .map(|puff| {
                let life = puff.age / PUFF_LIFE;
                let size = puff.size * (0.5 + 2.2 * life.sqrt()) * (1.0 - life * life);
                let place = Mat4::from_scale_rotation_translation(
                    Vec3::splat(size.max(0.01)),
                    Quat::IDENTITY,
                    puff.at,
                );
                Instance {
                    shadow: ShadowCasting::NONE,
                    ..copy(puff_model.mesh, puff_model.material, place)
                }
            })
            .collect();
        show(world, &mut self.drawn_puffs, &clouds);
    }

    /// The instances of `train`, its engine first.
    fn couple(&self, sim: &World, train: &Train, ahead: f64, shown: &mut Vec<Instance>) {
        // Between two ticks a train is where it was going at its speed.
        let back = train.speed * (1.0 - ahead) / f64::from(TICKS_PER_SECOND);
        let vehicle = |from_front: f64, length: f64| {
            let place = |behind: f64| {
                let along = (train.front - back - behind).max(0.0);
                let (leg, along) = train.locate(&sim.network, along);
                sim.network.segments[&leg.segment].rails(along).0
            };
            let bogie = length * 0.3;
            let middle = from_front + length / 2.0;
            let (front, rear) = (place(middle - bogie), place(middle + bogie));
            let x = (front - rear).as_vec3().normalize_or(Vec3::X);
            let z = x.cross(Vec3::Y).normalize();
            let at = ((front + rear) / 2.0).as_vec3() + Vec3::Y * models::RAIL_TOP;
            Mat4::from_translation(at) * Mat4::from_mat3(Mat3::from_cols(x, z.cross(x), z))
        };
        let mut show = |name: &str, place: Mat4| {
            let model = self.kit.get(name);
            shown.push(copy(model.mesh, model.material, place));
        };
        show(kit::ENGINE, vehicle(0.0, ENGINE_LENGTH - TENDER_LENGTH));
        show(
            kit::TENDER,
            vehicle(ENGINE_LENGTH - TENDER_LENGTH, TENDER_LENGTH),
        );
        for (index, wagon) in train.wagons.iter().enumerate() {
            let place = vehicle(ENGINE_LENGTH + WAGON_LENGTH * index as f64, WAGON_LENGTH);
            show(kit::wagon(*wagon), place);
            let load = train.loads[index].as_ref();
            if let Some(name) = load.and_then(|load| kit::load(load.cargo)) {
                show(name, place);
            }
        }
    }

    /// Lets the engine of `train` smoke, faster the faster it goes.
    fn chuff(&mut self, id: TrainId, train: &Train, engine: Mat4, seconds: f32) {
        let wait = self.chuffs.entry(id).or_insert(0.0);
        *wait -= seconds;
        let standing = matches!(train.doing, Doing::Standing { .. }) || train.speed < 0.2;
        if *wait > 0.0 || self.puffs.len() >= PUFFS || seconds <= 0.0 {
            return;
        }
        *wait = if standing {
            1.3
        } else {
            (3.2 / train.speed as f32).clamp(0.16, 0.7)
        };
        self.puffs.push(Puff {
            at: engine.transform_point3(models::CHIMNEY),
            age: 0.0,
            size: if standing { 0.8 } else { 1.5 },
        });
    }

    /// Shows the bridges of a plan where they would stand.
    pub fn plan(&mut self, world: &mut Drawn, survey: Option<&Survey>, land: &Terrain) {
        let bridges = survey.into_iter().flat_map(|survey| {
            survey
                .bridges
                .iter()
                .flat_map(|bridge| bridges::parts(|along| survey.rails(along), bridge, land))
        });
        let wanted: Vec<Instance> = bridges
            .map(|(name, place)| Instance {
                shadow: ShadowCasting::NONE,
                ..copy(self.kit.get(name).mesh, self.ghost, place)
            })
            .collect();
        show(world, &mut self.ghosts, &wanted);
    }

    /// Shows exactly `marks` over the map.
    pub fn mark(&mut self, world: &mut Drawn, marks: &[Mark]) {
        if self.marks.iter().map(|(mark, ..)| mark).eq(marks) {
            return;
        }
        for (_, mesh, material, instance) in self.marks.drain(..) {
            world.remove_instance(instance);
            world.remove_mesh(mesh);
            world.remove_material(material);
        }
        for mark in marks.iter().filter(|mark| mark.points.len() > 1) {
            let mesh = world.add_mesh(&models::band(&mark.points, mark.half));
            let material = world.add_material(&StandardMaterial {
                base_color: rgb(mark.color).extend(0.72),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                double_sided: true,
                ..StandardMaterial::default()
            });
            let instance = world.add_instance(Instance {
                shadow: ShadowCasting::NONE,
                ..copy(mesh, material, Mat4::IDENTITY)
            });
            self.marks.push((mark.clone(), mesh, material, instance));
        }
    }
}

/// Makes `instances` show exactly `wanted`.
fn show(world: &mut Drawn, instances: &mut Vec<InstanceId>, wanted: &[Instance]) {
    for extra in instances.drain(wanted.len().min(instances.len())..) {
        world.remove_instance(extra);
    }
    for (index, instance) in wanted.iter().enumerate() {
        match instances.get(index) {
            Some(id) => world.set_instance(*id, *instance),
            None => instances.push(world.add_instance(*instance)),
        }
    }
}

fn lift(world: &mut Drawn, laid: Laid) {
    for (mesh, instance) in laid.pieces {
        world.remove_instance(instance);
        world.remove_mesh(mesh);
    }
    for part in laid.parts {
        world.remove_instance(part);
    }
}

/// Where trees stand: in the woods, on dry ground that is not too steep, clear of the places.
fn plant(sim: &World) -> impl Iterator<Item = (DVec2, f32)> + '_ {
    let side = (MAP_SIZE / TREES_APART) as i32;
    let land: &Terrain = &sim.land;
    (0..side * side).filter_map(move |index| {
        let cell = DVec2::new(f64::from(index % side), f64::from(index / side));
        let luck = |salt: f64| f64::from(ground::scatter(cell + salt));
        let at =
            (cell + DVec2::new(luck(1000.0), luck(2000.0))) * TREES_APART - MAP_SIZE / 2.0 + 4.0;
        let wood = ((land.woods(at) - 0.42) / 0.3).clamp(0.02, 0.85);
        let free = luck(3000.0) < wood
            && Terrain::contains(at, 6.0)
            && land.height(at) > land.water_level() + 1.5
            && land.slope(at, 8.0) < 0.55
            && !sim.sites.iter().any(|site| {
                site.blocks(at) || site.houses.iter().any(|house| house.at.distance(at) < 14.0)
            });
        free.then(|| (at, luck(4000.0) as f32))
    })
}

/// The light and the air over the map, seen from `camera`.
#[must_use]
pub fn scene(camera: &Camera, shadows: bool) -> Scene {
    let far = camera.distance as f32;
    let haze = Vec4::new(0.52, 0.64, 0.74, 1.0);
    Scene {
        camera: camera.scene(),
        clear_color: haze.truncate(),
        sun: Some(Sun {
            direction: Vec3::new(0.55, -0.95, 0.45).normalize(),
            color: Vec3::new(1.0, 0.93, 0.82),
            illuminance: 75_000.0,
            shadows: shadows.then(|| SunShadows {
                num_cascades: 3,
                first_cascade_far_bound: far * 0.9,
                max_distance: far * 2.4,
                min_caster_texels: 1.5,
                ..SunShadows::default()
            }),
        }),
        moon: None,
        sky: None,
        point_lights: Vec::new(),
        spot_lights: Vec::new(),
        shadow_maps: ShadowMapSizes {
            directional: 2048,
            ..ShadowMapSizes::default()
        },
        ambient: Ambient {
            color: Vec3::new(0.72, 0.84, 1.0),
            brightness: 13_000.0,
        },
        environment: None,
        fog: Some(Fog {
            color: haze.truncate().extend(0.75),
            falloff: FogFalloff::Linear {
                start: 1_800.0 + far,
                end: 7_500.0 + far,
            },
            ..Fog::default()
        }),
        overlay: Vec::new(),
        time: 0.0,
    }
}
