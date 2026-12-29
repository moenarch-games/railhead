//! The game drawn: keeps render-engine's world in step with the simulation's.
use std::collections::BTreeMap;

use glam::{DVec2, DVec3, Mat3, Mat4, Quat, Vec3, Vec4};
use railhead_sim::command::Plan;
use railhead_sim::double::SPACING;
use railhead_sim::geometry::perp;
use railhead_sim::places::SiteKind;
use railhead_sim::signal::{Post, SignalKind};
use railhead_sim::survey::Survey;
use railhead_sim::terrain::{MAP_SIZE, Terrain};
use railhead_sim::track::{Network, Segment, SegmentId, StationId, TrainId};
use railhead_sim::traffic::Aspect;
use railhead_sim::train::{Doing, ENGINE_LENGTH, Engine, TICKS_PER_SECOND, Train, WAGON_LENGTH};
use railhead_sim::world::{Platform, World};
use render_engine::material::{AlphaMode, Sampler, StandardMaterial, TextureData};
use render_engine::mesh::MeshData;
use render_engine::scene::{Ambient, Fog, FogFalloff, Scene, ShadowMapSizes, Sun, SunShadows};
use render_engine::wgpu;
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World as Drawn,
};

use crate::bridges::{self, Deck};
use crate::camera::Camera;
use crate::ground::{self, Bed, CHUNKS};
use crate::kit::{self, Kit};
use crate::models::{self, PLATFORM_ASIDE, PLATFORM_UNIT};
use crate::stand::{Stand, Strip, copy, seen};
use crate::tunnels;
use crate::ui::rgb;

/// Metres of track in one mesh, so that what is out of sight is not drawn.
const PIECE: f64 = 160.0;
/// What the green of the kit's engine is multiplied by for the other two kinds.
const GOODS_PAINT: Vec3 = Vec3::new(0.35, 0.22, 0.3);
const EXPRESS_PAINT: Vec3 = Vec3::new(4.0, 0.35, 0.45);
/// The part of an engine's length that is its tender.
const TENDER_LENGTH: f64 = 9.0;
/// What a station keeps free of its platform at each end, for the ramp and the water tower.
const RAMP: f64 = 5.0;
const TOWER: f64 = 9.0;
/// How far a water tower and a lever stand from the track they serve.
const TOWER_ASIDE: f64 = 7.5;
const LEVER_ASIDE: f64 = 4.5;
/// How far a signal stands from its track, on the left of the trains it is for.
const SIGNAL_ASIDE: f64 = 4.6;
/// How far from the middle of a station the footbridge between its platforms stands.
const FOOTBRIDGE_ALONG: f64 = 33.0;
/// The camera moves this far before the levels are chosen again.
const STEP: f32 = 2.0;
/// Between trees that stand in a wood.
const TREES_APART: f64 = 17.0;
/// Trees keep this far from the track.
const CLEARED: f64 = 13.0;
const SHAFT_CLEARED: f64 = 8.0;
/// Puffs of smoke in the air at once.
const PUFFS: usize = 160;
/// How long a puff lasts, in game seconds.
const PUFF_LIFE: f32 = 3.2;

/// What decides how a segment is drawn.
#[derive(PartialEq)]
struct Look {
    length: f64,
    /// The station whose platform it has, on which side the platform is, which of the station's
    /// platforms it is and how many there are.
    platform: Option<(StationId, bool, usize, usize)>,
    /// For each of its bridges the segment whose bridge stands on the same supports.
    twins: Vec<Option<SegmentId>>,
    /// For each mouth of its tunnels the segment whose tunnel ends in the same portal.
    bores: Vec<Option<SegmentId>>,
}

impl Look {
    fn of(sim: &World, id: SegmentId) -> Self {
        let segment = &sim.network.segments[&id];
        let platform = segment.station.and_then(|station| {
            let platforms = &sim.stations.get(&station)?.platforms;
            let index = platforms.iter().position(|p| p.segment == id)?;
            Some((station, platforms[index].left, index, platforms.len()))
        });
        let twin = |index| bridges::twin(&sim.network, id, index).map(|(other, _)| other);
        Self {
            length: segment.length(),
            platform,
            twins: (0..segment.bridges.len()).map(twin).collect(),
            bores: tunnels::twins(&sim.network, id)
                .into_iter()
                .map(|twin| twin.map(|(other, _)| other))
                .collect(),
        }
    }
}

/// A signal as drawn: its post, and the arm for each thing it can show.
struct Semaphore {
    post: Post,
    stands: Stand,
    danger: Stand,
    clear: Stand,
}

/// A segment as drawn: what it looked like and its pieces.
struct Laid {
    look: Look,
    /// The chunks of the ground it reshapes.
    chunks: Vec<(usize, usize)>,
    pieces: Vec<Strip>,
    /// The platform, the station's buildings and the parts of bridges.
    parts: Vec<Stand>,
}

struct Tree {
    at: DVec2,
    stand: Stand,
}

/// Something shown over the map for the tool in hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub points: Vec<(DVec3, DVec2)>,
    pub half: f32,
    pub color: u32,
    /// Whether every other piece is left out, as where the track is under the ground.
    pub dashed: bool,
}

#[derive(Clone, Copy)]
struct Puff {
    at: Vec3,
    age: f32,
    size: f32,
}

pub struct View {
    kit: Kit,
    /// Where the camera was when the levels were chosen.
    eye: Vec3,
    ground: MaterialId,
    chunks: Vec<(MeshId, InstanceId)>,
    /// What lies around the land.
    fixed: Vec<InstanceId>,
    /// The towns and the industries.
    buildings: Vec<Stand>,
    /// Meshes of this map alone.
    owned: Vec<MeshId>,
    trees: Vec<Tree>,
    laid: BTreeMap<SegmentId, Laid>,
    /// Buffer stops where a line ends and levers where it branches.
    fittings: Vec<Stand>,
    signals: Vec<Semaphore>,
    /// The network's shape when it was drawn.
    shape: Option<u64>,
    /// The rolling stock's instances, reused every frame.
    stock: Vec<InstanceId>,
    puffs: Vec<Puff>,
    drawn_puffs: Vec<InstanceId>,
    /// Game seconds until each engine's next puff.
    chuffs: BTreeMap<TrainId, f32>,
    travel: BTreeMap<TrainId, crate::running::Travel>,
    marks: Vec<(Mark, MeshId, InstanceId)>,
    /// The materials of the marks by their colour.
    inks: BTreeMap<u32, MaterialId>,
    /// What is planned and not built, in a colour one sees through.
    ghost: MaterialId,
    /// Trains under the ground.
    shade: MaterialId,
    ghosts: Vec<InstanceId>,
}

/// On the ground at `at`, its x looking to `facing`.
fn placed(at: DVec3, facing: DVec2) -> Mat4 {
    let turn = Quat::from_rotation_y(-facing.y.atan2(facing.x) as f32);
    Mat4::from_rotation_translation(turn, at.as_vec3())
}

impl View {
    /// Draws `sim`'s map into the empty `world` with the models of the `kit`'s archive.
    ///
    /// # Errors
    ///
    /// If that is not the railway kit.
    pub fn new(world: &mut Drawn, sim: &World, kit: &[u8]) -> Result<Self, String> {
        let kit = Kit::new(world, kit)?;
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
        let shade = world.add_material(&StandardMaterial {
            base_color: rgb(0xffe2a0).extend(0.6),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..StandardMaterial::default()
        });
        let mut view = Self {
            ghost,
            shade,
            ghosts: Vec::new(),
            kit,
            eye: Vec3::Y * 1_000.0,
            ground,
            chunks: Vec::new(),
            fixed: Vec::new(),
            buildings: Vec::new(),
            owned: Vec::new(),
            trees: Vec::new(),
            laid: BTreeMap::new(),
            fittings: Vec::new(),
            signals: Vec::new(),
            shape: None,
            stock: Vec::new(),
            puffs: Vec::new(),
            drawn_puffs: Vec::new(),
            chuffs: BTreeMap::new(),
            travel: BTreeMap::new(),
            marks: Vec::new(),
            inks: BTreeMap::new(),
        };
        view.settle(world, sim);
        Ok(view)
    }

    /// Shows another game's map instead.
    pub fn replace(&mut self, world: &mut Drawn, sim: &World) {
        for (mesh, instance) in self.chunks.drain(..) {
            world.remove_instance(instance);
            world.remove_mesh(mesh);
        }
        let instances = self.fixed.drain(..).chain(self.stock.drain(..));
        for instance in instances.chain(self.drawn_puffs.drain(..)) {
            world.remove_instance(instance);
        }
        let trees = self.trees.drain(..).map(|tree| tree.stand);
        let stands = trees.chain(self.buildings.drain(..));
        for mut stand in stands.chain(self.fittings.drain(..)) {
            stand.show(world, false);
        }
        self.take_signals(world);
        self.shape = None;
        for mesh in self.owned.drain(..) {
            world.remove_mesh(mesh);
        }
        for (_, laid) in std::mem::take(&mut self.laid) {
            lift(world, laid);
        }
        self.puffs.clear();
        self.chuffs.clear();
        self.travel.clear();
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
        let mut buildings = Vec::new();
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
                    // A house's front is its z.
                    let place = placed(on_ground(house.at), -perp(house.facing));
                    buildings.push(self.stand(name, place));
                }
            } else if let Some(name) = kit::site(site.kind) {
                buildings.push(self.stand(name, placed(on_ground(site.at), site.facing)));
            }
        }
        for building in &mut buildings {
            building.show(world, true);
        }
        self.buildings = buildings;
        let sorts = kit::TREES.map(|pair| pair.map(|name| self.kit.get(name)));
        self.trees = plant(sim)
            .map(|(at, luck)| {
                let leafy = ground::scatter((at / 210.0).round()) + luck * 0.5 > 0.8;
                let second = ground::scatter(at.round() + 13.0) > 0.5;
                let size = 0.75 + 0.55 * ground::scatter(at.round() + 7.0);
                let place = Mat4::from_scale_rotation_translation(
                    Vec3::splat(size),
                    Quat::from_rotation_y(luck * 6.0),
                    on_ground(at).as_vec3(),
                );
                let model = &sorts[usize::from(leafy)][usize::from(second)];
                let place = Instance {
                    shadow: ShadowCasting {
                        sun_cascades: 2,
                        ..ShadowCasting::ALL
                    },
                    appearance: Appearance {
                        tint: Vec3::splat(0.8 + 0.4 * luck),
                        ..Appearance::DEFAULT
                    },
                    ..seen(model, place, self.eye)
                };
                let stand = Stand::new(model.clone(), place);
                Tree { at, stand }
            })
            .collect();
        self.clear_trees(world, sim);
        self.lay(world, sim);
    }

    /// The model `name` at `place`, not yet shown.
    fn stand(&self, name: &str, place: Mat4) -> Stand {
        let model = self.kit.get(name);
        let place = seen(&model, place, self.eye);
        Stand::new(model, place)
    }

    /// Brings the track, the stations and the ground under them up to date.
    fn lay(&mut self, world: &mut Drawn, sim: &World) {
        if self.shape == Some(sim.network.shape) {
            return;
        }
        self.shape = Some(sim.network.shape);
        let segments = &sim.network.segments;
        let looks: BTreeMap<SegmentId, Look> = segments
            .keys()
            .map(|id| (*id, Look::of(sim, *id)))
            .collect();
        let mut changed: Vec<(usize, usize)> = Vec::new();
        let gone: Vec<SegmentId> = self
            .laid
            .iter()
            .filter(|(id, laid)| looks.get(id) != Some(&laid.look))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            let laid = self.laid.remove(&id).expect("it was just found");
            changed.extend(&laid.chunks);
            lift(world, laid);
        }
        for (id, look) in looks {
            if self.laid.contains_key(&id) {
                continue;
            }
            let laid = self.put(world, sim, id, look);
            changed.extend(&laid.chunks);
            self.laid.insert(id, laid);
        }
        changed.sort_unstable();
        changed.dedup();
        for (column, row) in changed {
            let near: Vec<Bed> = self
                .laid
                .iter()
                .filter(|(_, laid)| laid.chunks.contains(&(column, row)))
                .map(|(id, laid)| {
                    let side = laid.look.platform.map(|(_, left, ..)| left);
                    (&segments[id], side)
                })
                .collect();
            let (mesh, _) = self.chunks[row * CHUNKS + column];
            let ground = ground::chunk(&sim.land, &sim.sites, &near, (column, row));
            world.set_mesh(mesh, &ground);
        }
        self.clear_trees(world, sim);
        self.fit_out(world, sim);
    }

    fn put(&self, world: &mut Drawn, sim: &World, id: SegmentId, look: Look) -> Laid {
        let segment = &sim.network.segments[&id];
        let length = segment.length();
        let count = (length / PIECE).ceil().max(1.0) as usize;
        let pieces = (0..count)
            .map(|index| {
                let along = |index: usize| length * index as f64 / count as f64;
                let (from, to) = (along(index), along(index + 1));
                let origin = segment.rails((from + to) / 2.0).0;
                let rails = |along| segment.rails(along);
                let meshes = self
                    .kit
                    .track
                    .iter()
                    .map(|unit| world.add_mesh(&models::track(unit, rails, [from, to], origin)))
                    .collect();
                let half = (to - from) as f32 / 2.0;
                let material = self.kit.material;
                let strip = Strip::new(world, meshes, material, origin.as_vec3(), half);
                strip.focus(world, &self.kit.track_levels, self.eye);
                strip
            })
            .collect();
        let mut parts = Vec::new();
        for (index, bridge) in segment.bridges.iter().enumerate() {
            // Of two bridges on the same supports the older segment's has them.
            let twin = bridges::twin(&sim.network, id, index);
            let places = twin.as_ref().map(|(_, places)| places);
            let beside = |support: usize| places.expect("it has a twin")[support];
            let deck = match &twin {
                None => Deck::Alone,
                Some((other, _)) if id < *other => Deck::First(&beside),
                Some(_) => Deck::Second,
            };
            let rails = |along| segment.rails(along);
            for (name, place) in bridges::parts(rails, bridge, &sim.land, &deck) {
                parts.push(self.stand(name, place));
            }
        }
        let twins = tunnels::twins(&sim.network, id);
        let Segment {
            path,
            profile,
            tunnels,
            ..
        } = segment;
        for (name, place) in tunnels::parts(path, profile, tunnels, &sim.land, id, &twins) {
            parts.push(self.stand(name, place));
        }
        if let Some((station, left, index, _)) = look.platform {
            for (name, place) in platform(segment, left, index == 0) {
                parts.push(self.stand(name, place));
            }
            if let Some(place) = footbridge(&sim.network, &sim.stations[&station].platforms, id) {
                parts.push(self.stand(kit::FOOTBRIDGE, place));
            }
        }
        for part in &mut parts {
            part.show(world, true);
        }
        Laid {
            look,
            chunks: ground::touched(segment),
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
            // A tunnel leaves the wood over it; only its shafts and portals come up.
            let is_in_way = |segment: &Segment| {
                let (along, off) = segment.path.nearest(tree.at);
                let mut bores = segment.tunnels.iter();
                match bores.find(|t| along > t.from + 8.0 && along < t.to - 8.0) {
                    None => off < CLEARED,
                    Some(tunnel) => tunnel
                        .shafts
                        .iter()
                        .any(|shaft| segment.path.at(*shaft).0.distance(tree.at) < SHAFT_CLEARED),
                }
            };
            let free = !station && !sim.network.segments.values().any(is_in_way);
            tree.stand.show(world, free);
        }
    }

    /// Puts a buffer stop where a line ends and a lever where it branches.
    fn fit_out(&mut self, world: &mut Drawn, sim: &World) {
        for mut fitting in std::mem::take(&mut self.fittings) {
            fitting.show(world, false);
        }
        for node in sim.network.nodes.values() {
            let at = DVec3::new(node.at.x, node.height, node.at.y);
            for ahead in [false, true] {
                let out = if ahead {
                    node.direction
                } else {
                    -node.direction
                };
                let branches: Vec<_> = node.branches.iter().filter(|b| b.ahead == ahead).collect();
                let place = match branches.len() {
                    0 => (kit::BUFFER_STOP, placed(at, out)),
                    1 => continue,
                    _ => {
                        // On the side fewer tracks go to; the lever's z looks away from the track.
                        let aside: f64 = branches
                            .iter()
                            .map(|branch| {
                                let segment = &sim.network.segments[&branch.leg.segment];
                                let far = segment.length().min(40.0);
                                let along = if branch.leg.forward {
                                    far
                                } else {
                                    segment.length() - far
                                };
                                (segment.path.at(along).0 - node.at).dot(perp(out))
                            })
                            .sum();
                        let side = -perp(out) * if aside < 0.0 { -1.0 } else { 1.0 };
                        let beside = node.at + side * LEVER_ASIDE;
                        let at = DVec3::new(beside.x, node.height, beside.y);
                        (kit::LEVER, placed(at, -perp(side)))
                    }
                };
                self.fittings.push(self.stand(place.0, place.1));
            }
        }
        for diamond in &sim.network.diamonds {
            let [segment, _] = diamond.segments;
            let (at, _) = sim.network.segments[&segment].rails(diamond.along[0]);
            let (_, heading) = sim.network.segments[&segment].path.at(diamond.along[0]);
            self.fittings
                .push(self.stand(kit::DIAMOND, placed(at, heading)));
        }
        for fitting in &mut self.fittings {
            fitting.show(world, true);
        }
        self.take_signals(world);
        for (post, signal) in sim.network.signals() {
            let (place, arm) = self.semaphore(&sim.network, post, signal.kind);
            let mut stands = self.stand(kit::signal(signal.kind), place);
            stands.show(world, true);
            self.signals.push(Semaphore {
                post,
                stands,
                danger: self.stand(kit::ARM_DANGER, arm),
                clear: self.stand(kit::ARM_CLEAR, arm),
            });
        }
    }

    /// Where the signal at `post` stands and where its arm hangs.
    fn semaphore(&self, network: &Network, post: Post, kind: SignalKind) -> (Mat4, Mat4) {
        let place = signal_place(network, post);
        (place, place * Mat4::from_translation(self.kit.arm(kind)))
    }

    fn take_signals(&mut self, world: &mut Drawn) {
        for mut signal in self.signals.drain(..) {
            for stand in [&mut signal.stands, &mut signal.danger, &mut signal.clear] {
                stand.show(world, false);
            }
        }
    }

    /// Draws everything as far in detail as it is seen from `eye`.
    fn focus(&mut self, world: &mut Drawn, eye: Vec3) {
        if self.eye.distance(eye) < STEP {
            return;
        }
        self.eye = eye;
        let trees = self.trees.iter_mut().map(|tree| &mut tree.stand);
        let parts = self.laid.values_mut().flat_map(|laid| &mut laid.parts);
        let others = self.buildings.iter_mut().chain(&mut self.fittings);
        let signals = self.signals.iter_mut();
        let signals = signals.flat_map(|s| [&mut s.stands, &mut s.danger, &mut s.clear]);
        for stand in trees.chain(parts).chain(others).chain(signals) {
            stand.focus(world, eye);
        }
        for piece in self.laid.values().flat_map(|laid| &laid.pieces) {
            piece.focus(world, &self.kit.track_levels, eye);
        }
    }

    /// Brings everything up to date with `sim`, `ahead` of a tick past its last one, after
    /// `seconds` of game time, for a camera at `eye`.
    pub fn update(&mut self, world: &mut Drawn, sim: &World, ahead: f64, seconds: f32, eye: DVec3) {
        self.focus(world, eye.as_vec3());
        self.lay(world, sim);
        for signal in &mut self.signals {
            let is_clear = sim.aspect(signal.post) == Aspect::Clear;
            signal.clear.show(world, is_clear);
            signal.danger.show(world, !is_clear);
        }
        let mut shown = Vec::new();
        for (id, train) in &sim.trains {
            let first = shown.len();
            let front =
                (train.front - train.speed * (1.0 - ahead) / f64::from(TICKS_PER_SECOND)).max(0.);
            let travel = self
                .travel
                .entry(*id)
                .or_default()
                .sample(train, &sim.network, front);
            self.couple(sim, train, front, travel, &mut shown);
            let engine = shown[first].world_from_local;
            let outlet = outlet(sim, *id, train);
            self.chuff(*id, train, engine, outlet, seconds);
        }
        self.travel.retain(|id, _| sim.trains.contains_key(id));
        self.chuffs.retain(|id, _| sim.trains.contains_key(id));
        show(world, &mut self.stock, &shown);

        for puff in &mut self.puffs {
            puff.age += seconds;
            puff.at += Vec3::new(1.4, 4.2 - puff.age, 0.6) * seconds;
        }
        self.puffs.retain(|puff| puff.age < PUFF_LIFE);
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
                    ..copy(self.kit.puff, self.kit.plain, place)
                }
            })
            .collect();
        show(world, &mut self.drawn_puffs, &clouds);
    }

    /// The instances of `train`, its engine first.
    fn couple(
        &self,
        sim: &World,
        train: &Train,
        front: f64,
        travel: f64,
        shown: &mut Vec<Instance>,
    ) {
        let rail = |behind: f64| {
            let (leg, along) = train.locate(&sim.network, front - behind);
            let (at, dir) = sim.network.segments[&leg.segment].rails(along);
            (at, if leg.forward { dir } else { -dir })
        };
        let vehicle = |from_front: f64, length: f64| {
            let place = |behind: f64| rail(behind).0;
            let bogie = length * 0.3;
            let middle = from_front + length / 2.0;
            let (front, rear) = (place(middle - bogie), place(middle + bogie));
            let x = (front - rear).as_vec3().normalize_or(Vec3::X);
            let z = x.cross(Vec3::Y).normalize();
            let at = ((front + rear) / 2.0).as_vec3() + Vec3::Y * models::RAIL_TOP;
            let place = Mat4::from_mat3(Mat3::from_cols(x, z.cross(x), z));
            (middle, Mat4::from_translation(at) * place)
        };
        // Under the ground a train is shown on the land over it as well, as one sees through it.
        let buried = |from_front: f64| {
            let (leg, along) = train.locate(&sim.network, (front - from_front).max(0.0));
            sim.network.segments[&leg.segment].is_tunnel(along)
        };
        let mut show = |name: &str, (middle, mut place): (f64, Mat4), tint: Vec3| {
            let model = self.kit.get(name);
            if buried(middle) {
                let at = place.w_axis;
                let over = DVec2::new(f64::from(at.x), f64::from(at.z));
                place.w_axis.y = sim.land.surface(over) as f32 + models::RAIL_TOP;
                shown.push(Instance {
                    shadow: ShadowCasting::NONE,
                    material: self.shade,
                    ..seen(&model, place, self.eye)
                });
            } else {
                let mut instance = seen(&model, place, self.eye);
                instance.appearance.tint = tint;
                if let Some(gear) = model
                    .running
                    .as_ref()
                    .filter(|_| model.nearest(instance.mesh))
                {
                    instance.mesh = gear.body;
                    shown.push(instance);
                    gear.place(
                        place,
                        travel,
                        |x| {
                            let (at, dir) = rail(middle - x);
                            crate::running::frame(
                                at.as_vec3() + Vec3::Y * models::RAIL_TOP,
                                dir.as_vec3(),
                            )
                        },
                        |mesh, world_from_local| {
                            shown.push(Instance {
                                mesh,
                                world_from_local,
                                ..instance
                            });
                        },
                    );
                } else {
                    shown.push(instance);
                }
            }
        };
        let paint = match train.engine {
            Engine::Tank => Vec3::ONE,
            Engine::Goods => GOODS_PAINT,
            Engine::Express => EXPRESS_PAINT,
        };
        show(
            kit::ENGINE,
            vehicle(0.0, ENGINE_LENGTH - TENDER_LENGTH),
            paint,
        );
        show(
            kit::TENDER,
            vehicle(ENGINE_LENGTH - TENDER_LENGTH, TENDER_LENGTH),
            paint,
        );
        for (index, wagon) in train.wagons.iter().enumerate() {
            let place = vehicle(ENGINE_LENGTH + WAGON_LENGTH * index as f64, WAGON_LENGTH);
            show(kit::wagon(*wagon), place, Vec3::ONE);
            let load = train.loads[index].as_ref();
            if let Some(name) = load.and_then(|load| kit::load(load.cargo)) {
                show(name, place, Vec3::ONE);
            }
        }
    }

    /// Lets the engine of `train` smoke, faster the faster it goes.
    /// In a tunnel its smoke comes out at the `outlet` given.
    fn chuff(
        &mut self,
        id: TrainId,
        train: &Train,
        engine: Mat4,
        outlet: Option<Vec3>,
        seconds: f32,
    ) {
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
        if let Some(at) = outlet {
            // Some of it finds its way.
            *wait *= 2.0;
            self.puffs.push(Puff {
                at,
                age: 0.0,
                size: 1.0,
            });
            return;
        }
        self.puffs.push(Puff {
            at: engine.transform_point3(self.kit.chimney),
            age: 0.0,
            size: if standing { 0.8 } else { 1.5 },
        });
    }

    /// Shows the bridges and the signals of a plan where they would stand.
    pub fn plan(&mut self, world: &mut Drawn, plan: Option<&Plan>, land: &Terrain) {
        let mut wanted = Vec::new();
        for survey in plan.into_iter().flat_map(|plan| &plan.surveys) {
            for bridge in &survey.bridges {
                let rails = |along| survey.rails(along);
                wanted.extend(bridges::parts(rails, bridge, land, &Deck::Alone));
            }
            let Survey {
                path,
                profile,
                tunnels,
                ..
            } = survey;
            let id = SegmentId(0);
            wanted.extend(tunnels::parts(path, profile, tunnels, land, id, &[]));
        }
        if let Some(works) = plan.and_then(|plan| plan.works.as_ref()) {
            for post in &works.posts {
                let Some(signal) = works.network.signal(*post) else {
                    continue;
                };
                let (place, arm) = self.semaphore(&works.network, *post, signal.kind);
                wanted.push((kit::signal(signal.kind), place));
                wanted.push((kit::ARM_CLEAR, arm));
            }
        }
        let wanted: Vec<Instance> = wanted
            .into_iter()
            .map(|(name, place)| Instance {
                shadow: ShadowCasting::NONE,
                material: self.ghost,
                ..seen(&self.kit.get(name), place, self.eye)
            })
            .collect();
        show(world, &mut self.ghosts, &wanted);
    }

    /// Shows exactly `marks` over the map.
    pub fn mark(&mut self, world: &mut Drawn, marks: &[Mark]) {
        if self.marks.iter().map(|(mark, ..)| mark).eq(marks) {
            return;
        }
        let mut before = std::mem::take(&mut self.marks);
        for mark in marks.iter().filter(|mark| mark.points.len() > 1) {
            let inks = &mut self.inks;
            let ink = *inks.entry(mark.color).or_insert_with(|| {
                world.add_material(&StandardMaterial {
                    base_color: rgb(mark.color).extend(0.72),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    double_sided: true,
                    ..StandardMaterial::default()
                })
            });
            // What lies there already may only change its colour.
            let same = |(old, ..): &(Mark, MeshId, InstanceId)| {
                old.half == mark.half && old.dashed == mark.dashed && old.points == mark.points
            };
            let (mesh, instance) = match before.iter().position(same) {
                Some(index) => {
                    let (old, mesh, instance) = before.swap_remove(index);
                    if old.color != mark.color {
                        let mut place = world.instance(instance);
                        place.material = ink;
                        world.set_instance(instance, place);
                    }
                    (mesh, instance)
                }
                None => {
                    let mesh = world.add_mesh(&models::band(&mark.points, mark.half, mark.dashed));
                    let instance = world.add_instance(Instance {
                        shadow: ShadowCasting::NONE,
                        ..copy(mesh, ink, Mat4::IDENTITY)
                    });
                    (mesh, instance)
                }
            };
            self.marks.push((mark.clone(), mesh, instance));
        }
        for (_, mesh, instance) in before {
            world.remove_instance(instance);
            world.remove_mesh(mesh);
        }
    }
}

/// Where the signal at `post` stands, its x the way the trains it is for go.
#[must_use]
pub fn signal_place(network: &Network, post: Post) -> Mat4 {
    let node = &network.nodes[&post.node];
    let way = node.out(post.ahead);
    let at = node.at - perp(way) * SIGNAL_ASIDE;
    placed(DVec3::new(at.x, node.height, at.y), way)
}

/// The parts of the platform beside `segment`, on its left or its right; the station's `first`
/// has the house.
fn platform(segment: &Segment, left: bool, first: bool) -> Vec<(&'static str, Mat4)> {
    let length = segment.length();
    let mut parts = Vec::new();
    // Along the track seen so that the platform lies on its left.
    let mut beside = |name, along: f64, aside: f64, turned: bool, stretch: f64| {
        let (along, sign) = if left {
            (along, 1.0)
        } else {
            (length - along, -1.0)
        };
        let (at, _) = segment.rails(along);
        let heading = segment.path.at(along).1 * sign;
        let out = -perp(heading) * aside;
        let at = at + DVec3::new(out.x, 0.0, out.y);
        let facing = if turned { -heading } else { heading };
        let size = Mat4::from_scale(Vec3::new(stretch as f32, 1.0, 1.0));
        parts.push((name, placed(at, facing) * size));
    };
    let (from, to) = (RAMP, length - RAMP - TOWER);
    let count = ((to - from) / PLATFORM_UNIT).round().max(1.0);
    let unit = (to - from) / count;
    let middle = (count / 2.0).floor();
    // A shelter stands where two units meet, clear of their lamps.
    let (house, along) = if first {
        (kit::STATION, middle + 0.5)
    } else {
        (kit::SHELTER, middle)
    };
    beside(house, from + unit * along, PLATFORM_ASIDE, false, 1.0);
    for index in 0..count as usize {
        let along = from + unit * (index as f64 + 0.5);
        let stretch = unit / PLATFORM_UNIT;
        beside(kit::PLATFORM, along, PLATFORM_ASIDE, false, stretch);
    }
    beside(kit::PLATFORM_END, from, PLATFORM_ASIDE, true, 1.0);
    beside(kit::PLATFORM_END, to, PLATFORM_ASIDE, false, 1.0);
    beside(
        kit::WATER_TOWER,
        length - TOWER / 2.0,
        TOWER_ASIDE,
        false,
        1.0,
    );
    parts
}

/// Where the footbridge of a station with these `platforms` stands, if `last` is the second of two
/// whose tracks lie side by side between them.
fn footbridge(network: &Network, platforms: &[Platform], last: SegmentId) -> Option<Mat4> {
    let [first, second] = platforms else {
        return None;
    };
    if second.segment != last {
        return None;
    }
    let [one, other] = [first, second].map(|platform| &network.segments[&platform.segment]);
    let along = one.length() / 2.0 - FOOTBRIDGE_ALONG;
    let (at, _) = one.rails(along);
    let (_, heading) = one.path.at(along);
    let (across, _) = other.path.nearest(DVec2::new(at.x, at.z));
    let (opposite, _) = other.rails(across);
    let to_other = DVec2::new(opposite.x - at.x, opposite.z - at.z);
    // Each platform lies on the far side of its own track.
    let is_out = |segment: &Segment, along: f64, left: bool, to_other: DVec2| {
        let right = perp(segment.path.at(along).1);
        (right.dot(to_other) > 0.0) == left
    };
    let fits = (to_other.length() - SPACING).abs() < 0.5
        && is_out(one, along, first.left, to_other)
        && is_out(other, across, second.left, -to_other);
    fits.then(|| placed((at + opposite) / 2.0, heading))
}

/// Where the smoke of `train` comes out if its engine is in a tunnel: the nearest shaft or mouth.
fn outlet(sim: &World, id: TrainId, train: &Train) -> Option<Vec3> {
    let parts = sim.underground(id);
    let (bore, ..) = parts.iter().find(|(_, front, _)| *front < 3.0)?;
    let segment = &sim.network.segments[&bore.segment];
    let (_, along) = train.locate(&sim.network, train.front - 3.0);
    let outlets = tunnels::outlets(segment, sim.tunnel(*bore)?, &sim.land);
    let near = outlets.into_iter().min_by(|a, b| {
        let off = |outlet: &(f64, DVec3)| (outlet.0 - along).abs();
        off(a).total_cmp(&off(b))
    });
    near.map(|(_, at)| at.as_vec3())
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
    for piece in laid.pieces {
        piece.remove(world);
    }
    for mut part in laid.parts {
        part.show(world, false);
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
            brightness: 9_500.0,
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

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::scenario::Scenario;

    #[test]
    fn a_map_without_a_railway_has_its_trees() {
        let sim = World::new(4, Scenario::FIRST_PAYING_LINE);
        let mut world = Drawn::mirrored();
        let view = View::new(&mut world, &sim, &kit::read().unwrap()).unwrap();
        assert!(view.trees.len() > 1_000);
        assert!(view.trees.iter().all(|tree| tree.stand.is_shown()));
    }
}
