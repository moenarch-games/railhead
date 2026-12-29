//! What grows and stands on the land: woods, hedges, bushes and reeds, ricks, stooks and gates, by the names of
//! asset-tooling's railway-country kit, each drawn at the level its distance asks for. The railway fells what is in its
//! way.
use std::collections::BTreeMap;
use std::rc::Rc;

use glam::{DVec2, DVec3, Mat4, Quat, Vec3, Vec4Swizzles};
use railhead_sim::geometry::perp;
use railhead_sim::places::SiteKind;
use railhead_sim::terrain::{MAP_SIZE, Terrain};
use railhead_sim::track::Segment;
use railhead_sim::world::World;
use render_engine::layered::{
    Cover, LayerChannel, LayerLibrary, LayerProjection, LayeredSurface, Overlay, SurfaceLayer,
};
use render_engine::material::{AlphaMode, HexTiling, StandardMaterial, Stochastic, TextureData};
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World as Drawn,
};
use render_engine_kits::presets::{Plant as Leaves, foliage};
use render_engine_kits::texture::Encoding;
use render_engine_kits::{Kit as Files, Loader};

use crate::farmland::{Crop, Farmland, Field};
use crate::ground::{LAYERS, Shades, noise, scatter};
use crate::kit::Levels;
use crate::stand::copy;

const PREFIX: &str = "railway-country.";
/// Trees that stand in a wood, and how much larger than life the railway's gauge has them.
const TREES_APART: f64 = 14.5;
const LARGE: f32 = 1.36;
/// The length of the kit's hedges and rails.
const HEDGE: f64 = 8.0;
/// Hedges and all else keep this far from the track, and trees so far that they do not hide it.
const CLEARED: f64 = 13.0;
const FELLED: f64 = 20.0;
const SHAFT_CLEARED: f64 = 8.0;
const STATION_CLEARED: (f64, f64) = (92.0, 27.0);

/// The meshes and materials of one level.
type Parts = Vec<(MeshId, MaterialId)>;

/// Something of the kit, at its levels from the finest.
struct Growth {
    levels: Vec<Parts>,
    ends: Levels,
    /// The finest level that is drawn.
    least: usize,
    /// How far away it is too small to be drawn at all, in metres.
    far: f32,
    /// How many of the sun's cascades it casts a shadow in.
    shade: u8,
}

/// The kit in the renderer's world.
pub struct Country {
    /// Whether it is drawn with less, for a machine without a graphics card.
    pub is_plain: bool,
    growths: BTreeMap<String, Rc<Growth>>,
    /// The ground's material, and how bright its pictures are.
    pub ground: MaterialId,
    pub shades: Shades,
    pub crops: BTreeMap<Crop, MaterialId>,
}

/// The mean colour of a picture, which its smallest level holds.
fn mean(picture: &TextureData) -> Vec3 {
    let last = picture.levels.last().expect("a picture has a level");
    let texels = last.chunks(4);
    let count = texels.len() as f32;
    let light = |byte: u8| {
        let value = f32::from(byte) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let sum: Vec3 = texels
        .map(|texel| Vec3::new(light(texel[0]), light(texel[1]), light(texel[2])))
        .sum();
    sum / count
}

impl Country {
    /// Puts the kit in `tar` into `world`. Where it `is_plain` the ground has its colours alone and fewer plants stand on
    /// it, for a machine without a graphics card.
    ///
    /// # Errors
    ///
    /// If `tar` is not the railway-country kit.
    pub fn new(world: &mut Drawn, tar: &[u8], is_plain: bool) -> Result<Self, String> {
        let kit = Files::open(crate::kit::unpack(tar)?).map_err(|error| error.to_string())?;
        let mut loader = Loader::new(Encoding::Rgba8);
        let mut growths = BTreeMap::new();
        let keys: Vec<String> = kit.keys().map(str::to_owned).collect();
        for key in &keys {
            let name = key.strip_prefix(PREFIX).unwrap_or(key);
            let kind = name.split('.').next().unwrap_or_default();
            if matches!(kind, "ground" | "crop") {
                continue;
            }
            let chain = kit
                .lod_chain(key)
                .ok_or_else(|| format!("{key} has no levels"))?;
            let read = loader
                .lods(world, &kit, key, false)
                .map_err(|error| error.to_string())?;
            let whole = &read.levels[0];
            for level in &read.levels {
                let leaves = Leaves::of(whole, level).with_crown(&kit, key, whole);
                for part in &level.parts {
                    let standard = StandardMaterial {
                        reflectance: 0.2,
                        ..part.standard
                    };
                    let is_cut = matches!(standard.alpha_mode, AlphaMode::Mask(_));
                    let mut drawn = if is_cut {
                        foliage(&standard, &leaves, None)
                    } else {
                        standard
                    };
                    if name == REEDS {
                        // Thin as they stand, they are as light within as without.
                        drawn.foliage_volume = None;
                    }
                    world.set_material(part.material, &drawn);
                }
            }
            let levels = read.levels.iter().map(|level| {
                let parts = level.parts.iter();
                parts.map(|part| (part.mesh, part.material)).collect()
            });
            let growth = Growth {
                levels: levels.collect(),
                least: if is_plain { 4 } else { 0 },
                ends: Levels::new(chain),
                far: match name {
                    REEDS => 520.0,
                    GATE | RAILS | COCKS | STOOKS => 1_100.0,
                    RICK => 2_400.0,
                    _ if kind == "bush" => 1_300.0,
                    _ if kind == "hedge" => 3_000.0,
                    _ => f32::INFINITY,
                },
                shade: match kind {
                    "tree" => 3,
                    "water" => 0,
                    _ => 2,
                },
            };
            growths.insert(name.to_owned(), Rc::new(growth));
        }
        let picture = |world: &mut Drawn, name: &str| -> Result<MaterialId, String> {
            let key = format!("{PREFIX}crop.{name}");
            let model = loader
                .model(world, &kit, &key, "default")
                .map_err(|error| error.to_string())?;
            let part = model.parts.first().ok_or("a crop without a picture")?;
            let standard = StandardMaterial {
                perceptual_roughness: 0.95,
                reflectance: 0.2,
                ..part.standard
            };
            world.set_material(part.material, &standard);
            Ok(part.material)
        };
        let mut picture = picture;
        let mut crops = BTreeMap::new();
        for crop in Crop::SOWN {
            crops.insert(crop, picture(world, crop.name())?);
        }
        let (ground, shades) = if is_plain {
            let bare = world.add_material(&StandardMaterial {
                perceptual_roughness: 0.95,
                reflectance: 0.2,
                ..StandardMaterial::color(Vec3::ONE)
            });
            (bare, [Vec3::ONE; LAYERS.len()])
        } else {
            ground(world, &kit)?
        };
        if let Some(missing) = names().find(|name| !growths.contains_key(*name)) {
            return Err(format!("the country has no {missing}"));
        }
        Ok(Self {
            is_plain,
            growths,
            ground,
            shades,
            crops,
        })
    }
}

/// The material of the ground, its layers laid over each other as the corners of its meshes say.
fn ground<F: render_engine_kits::Files>(
    world: &mut Drawn,
    kit: &Files<F>,
) -> Result<(MaterialId, Shades), String> {
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut sizes = Vec::new();
    for name in LAYERS {
        let key = format!("{PREFIX}ground.{name}");
        let scene = kit
            .scene(&key, "default")
            .map_err(|error| error.to_string())?;
        let worn = &scene.parts.first().ok_or("an empty layer")?.material;
        for (texture, into) in [
            (&worn.base_color_texture, &mut colors),
            (&worn.normal_map_texture, &mut normals),
        ] {
            let texture = texture.as_ref().ok_or("a layer without its pictures")?;
            let mut data = kit
                .texture_data(texture, Encoding::Rgba8)
                .map_err(|error| error.to_string())?;
            data.sampler.anisotropy_clamp = Some(8);
            into.push(data);
        }
        let metres = kit
            .piece(&key)
            .and_then(|p| p.json["metresPerTile"].as_f64());
        sizes.push(metres.ok_or("a layer without a size")? as f32);
    }
    let shades = std::array::from_fn(|index| mean(&colors[index]));
    let library = LayerLibrary {
        colors: world.add_texture_array(&colors),
        normals: Some(world.add_texture_array(&normals)),
    };
    let layer = |index: usize| SurfaceLayer {
        normal: Some(index as u32),
        normal_strength: 1.6,
        // What lies wide enough to show that it repeats.
        stochastic: if index < 3 {
            Stochastic::Hex(HexTiling::default())
        } else {
            Stochastic::None
        },
        ..SurfaceLayer::new(index as u32, sizes[index])
    };
    let mut surface = LayeredSurface {
        projection: LayerProjection::World,
        sharpness: 8.0,
        skip_below: 0.12,
        ..LayeredSurface::new(library, layer(0))
    };
    let channels = [
        LayerChannel::R,
        LayerChannel::G,
        LayerChannel::B,
        LayerChannel::A,
    ];
    for (index, channel) in channels.into_iter().enumerate() {
        surface = surface.with(Overlay {
            layer: layer(index + 1),
            cover: Cover::mask(channel),
        });
    }
    let material = world.add_material(&StandardMaterial {
        layered: Some(surface),
        perceptual_roughness: 1.0,
        reflectance: 0.2,
        ..StandardMaterial::color(Vec3::ONE)
    });
    Ok((material, shades))
}

const LEAFY: [&str; 4] = ["tree.oak-1", "tree.oak-2", "tree.beech", "tree.birch"];
const NEEDLES: [&str; 3] = ["tree.spruce-1", "tree.spruce-2", "tree.fir"];
const BUSHES: [&str; 3] = ["bush.hazel", "bush.hawthorn", "bush.bramble"];
const HEDGES: [&str; 2] = ["hedge.1", "hedge.2"];
const ALDER: &str = "tree.alder";
const YOUNG: &str = "tree.young";
const REEDS: &str = "water.reeds";
const RAILS: &str = "farm.rails";
const GATE: &str = "farm.gate";
const RICK: &str = "farm.rick";
const STOOKS: &str = "farm.stooks";
const COCKS: &str = "farm.cocks";

/// Everything the game plants.
fn names() -> impl Iterator<Item = &'static str> {
    let single = [ALDER, YOUNG, REEDS, RAILS, GATE, RICK, STOOKS, COCKS];
    let many = LEAFY.into_iter().chain(NEEDLES).chain(BUSHES).chain(HEDGES);
    many.chain(single)
}

/// Where something grows.
struct Spot {
    name: &'static str,
    at: DVec2,
    /// How it is turned, and its size.
    turn: f64,
    size: f32,
    tint: Vec3,
}

/// One of them, as it is drawn.
struct Plant {
    at: DVec2,
    growth: Rc<Growth>,
    place: Mat4,
    tint: Vec3,
    /// Which of its levels is drawn; the one after the last is none.
    level: usize,
    /// Whether the railway has left it standing.
    stands: bool,
    shown: Vec<InstanceId>,
}

impl Plant {
    fn draw(&mut self, world: &mut Drawn) {
        let parts = self.growth.levels.get(self.level).into_iter().flatten();
        // The small shadows of what is far away are not seen.
        let shade = self.growth.shade.saturating_sub(u8::from(self.level > 2));
        for (mesh, material) in parts {
            let instance = Instance {
                shadow: ShadowCasting {
                    casts: shade > 0,
                    sun_cascades: shade,
                    ..ShadowCasting::ALL
                },
                appearance: Appearance {
                    tint: self.tint,
                    ..Appearance::DEFAULT
                },
                ..copy(*mesh, *material, self.place)
            };
            self.shown.push(world.add_instance(instance));
        }
    }

    fn hide(&mut self, world: &mut Drawn) {
        for id in self.shown.drain(..) {
            world.remove_instance(id);
        }
    }

    fn level_from(&self, eye: Vec3) -> usize {
        let distance = self.place.w_axis.xyz().distance(eye);
        if distance > self.growth.far {
            return self.growth.levels.len();
        }
        self.growth
            .ends
            .at(distance, self.place.y_axis.length())
            .max(self.growth.least)
            .min(self.growth.levels.len() - 1)
    }
}

/// All that grows on a map.
#[derive(Default)]
pub struct Plants {
    all: Vec<Plant>,
    /// Where the camera was, and how many have been looked at since it is there.
    eye: Vec3,
    seen: usize,
}

/// The most that change how they are drawn in one frame.
const CHANGES: usize = 3_000;

impl Plants {
    /// Plants the map of `sim`; [`Self::clear`] shows it.
    #[must_use]
    pub fn new(country: &Country, sim: &World, farmland: &Farmland, eye: Vec3) -> Self {
        let mut spots = Vec::new();
        woods(sim, farmland, &mut spots);
        for field in &farmland.fields {
            enclose(sim, farmland, field, &mut spots);
        }
        gardens(sim, &mut spots);
        reeds(&sim.land, &mut spots);
        if country.is_plain {
            spots.retain(|spot| spot.name != REEDS && scatter(spot.at.round() + 91.0) < 0.65);
        }
        let plants = spots.into_iter().map(|spot| {
            let foot = match spot.name {
                REEDS => sim.land.height(spot.at).max(sim.land.water_level() - 0.5),
                _ => sim.land.height(spot.at),
            };
            let place = Mat4::from_scale_rotation_translation(
                Vec3::splat(spot.size),
                Quat::from_rotation_y(spot.turn as f32),
                DVec3::new(spot.at.x, foot, spot.at.y).as_vec3(),
            );
            let mut plant = Plant {
                at: spot.at,
                growth: country.growths[spot.name].clone(),
                place,
                tint: spot.tint,
                level: 0,
                stands: false,
                shown: Vec::new(),
            };
            plant.level = plant.level_from(eye);
            plant
        });
        let all: Vec<Plant> = plants.collect();
        Self {
            eye,
            seen: all.len(),
            all,
        }
    }

    /// Fells what is in the way of the railway; where that is taken up it stands again.
    pub fn clear(&mut self, world: &mut Drawn, sim: &World) {
        let segments: Vec<(&Segment, DVec2, DVec2)> = sim
            .network
            .segments
            .values()
            .map(|segment| {
                let length = segment.length();
                let count = (length / 40.0).ceil();
                let along = (0..=count as usize).map(|i| length * i as f64 / count);
                let places = along.map(|along| segment.path.at(along).0);
                let (low, high) = places
                    .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(low, high), at| {
                        (low.min(at), high.max(at))
                    });
                (segment, low - FELLED - 5.0, high + FELLED + 5.0)
            })
            .collect();
        for plant in &mut self.all {
            let at = plant.at;
            let station = sim.stations.values().any(|station| {
                let from = at - station.at;
                let (long, wide) = STATION_CLEARED;
                from.length() < long && from.dot(perp(station.heading)).abs() < wide
            });
            // A tunnel leaves the wood over it; only its shafts and portals come up.
            let is_in_way = |(segment, low, high): &(&Segment, DVec2, DVec2)| {
                if at.cmplt(*low).any() || at.cmpgt(*high).any() {
                    return false;
                }
                let (along, off) = segment.path.nearest(at);
                let mut bores = segment.tunnels.iter();
                match bores.find(|t| along > t.from + 8.0 && along < t.to - 8.0) {
                    None => {
                        off < if plant.growth.shade == 3 {
                            FELLED
                        } else {
                            CLEARED
                        }
                    }
                    Some(tunnel) => tunnel
                        .shafts
                        .iter()
                        .any(|shaft| segment.path.at(*shaft).0.distance(at) < SHAFT_CLEARED),
                }
            };
            let stands = !station && !segments.iter().any(is_in_way);
            if stands != plant.stands {
                plant.stands = stands;
                if stands {
                    plant.draw(world);
                } else {
                    plant.hide(world);
                }
            }
        }
    }

    /// The camera is at `eye` now; [`Self::refine`] draws everything as far in detail as it is seen from there.
    pub fn focus(&mut self, eye: Vec3) {
        (self.eye, self.seen) = (eye, 0);
    }

    /// Goes on with that, some of it every frame, so that none takes long.
    pub fn refine(&mut self, world: &mut Drawn) {
        let mut changes = 0;
        while changes < CHANGES
            && let Some(plant) = self.all.get_mut(self.seen)
        {
            self.seen += 1;
            let level = plant.level_from(self.eye);
            if level == plant.level {
                continue;
            }
            plant.level = level;
            if plant.stands {
                plant.hide(world);
                plant.draw(world);
                changes += 1;
            }
        }
    }

    /// Takes everything away.
    pub fn remove(&mut self, world: &mut Drawn) {
        for mut plant in self.all.drain(..) {
            plant.hide(world);
        }
    }

    #[cfg(test)]
    pub fn standing(&self) -> usize {
        self.all.iter().filter(|p| p.stands).count()
    }
}

/// Whether somebody has built or tilled at `at`.
fn is_taken(sim: &World, farmland: &Farmland, at: DVec2) -> bool {
    let site = sim.sites.iter().any(|site| {
        let yard = site.houses.is_empty() && site.at.distance(at) < 44.0;
        yard || site.houses.iter().any(|house| house.at.distance(at) < 13.0)
    });
    site || farmland.fields.iter().any(|field| field.holds(at, -2.5))
        || farmland
            .lanes
            .iter()
            .any(|lane| lane.distance(at) < lane.half + 2.0)
}

/// The leaves of a tree: more or less yellow, darker or lighter.
fn leaf(luck: f32, more: f32) -> Vec3 {
    let warm = Vec3::new(1.12, 1.02, 0.80);
    let cold = Vec3::new(0.86, 0.98, 0.92);
    // The kit paints its leaves for the shade of a deep wood.
    warm.lerp(cold, luck) * (1.35 + 0.55 * more)
}

/// The woods, on dry ground that is not too steep: leaf trees below, needles on the heights, birches at the edge and
/// alders by the water; bushes under the outermost; and single trees in the open.
fn woods(sim: &World, farmland: &Farmland, spots: &mut Vec<Spot>) {
    let land: &Terrain = &sim.land;
    let side = (MAP_SIZE / TREES_APART) as i32;
    for index in 0..side * side {
        let cell = DVec2::new(f64::from(index % side), f64::from(index / side));
        let luck = |salt: f64| scatter(cell + salt);
        let shift = DVec2::new(luck(1000.0).into(), luck(2000.0).into());
        let at = (cell + shift) * TREES_APART - MAP_SIZE / 2.0 + 4.0;
        if !Terrain::contains(at, 6.0) {
            continue;
        }
        let dense = land.woods(at) as f32 + 0.16 * (noise(at / 31.0) - 0.5);
        let wood = ((dense - 0.44) / 0.14).clamp(0.0, 0.94);
        let edge = (1.0 - (dense - 0.44).abs() / 0.10).max(0.0);
        let is_tree = luck(3000.0) < wood.max(0.012);
        let is_bush = !is_tree && luck(5000.0) < 0.5 * edge + 0.035;
        if !is_tree && !is_bush {
            continue;
        }
        let height = land.height(at) - land.water_level();
        if height < 1.2 || land.slope(at, 8.0) > 0.6 || is_taken(sim, farmland, at) {
            continue;
        }
        let of = |names: &[&'static str], luck: f32| names[(luck * names.len() as f32) as usize];
        let name = if is_bush {
            of(&BUSHES, luck(6000.0))
        } else {
            // Stands of one sort, and stragglers of another.
            let stand = 0.72 * noise(at / 230.0 + 40.0) + 0.28 * luck(7000.0);
            let high = ((height - 24.0) / 60.0).clamp(-0.12, 0.34) as f32;
            if height < 4.5 && luck(8000.0) < 0.6 {
                ALDER
            } else if stand + high > 0.60 && wood > 0.0 {
                of(&NEEDLES, luck(9000.0))
            } else if edge > 0.6 && luck(8000.0) < 0.35 {
                LEAFY[3]
            } else if wood > 0.0 && luck(8000.0) > 0.86 {
                YOUNG
            } else {
                of(&LEAFY[..3], luck(9000.0))
            }
        };
        // A tree that stands alone grows wide.
        let alone = if is_tree && wood < 0.02 { 1.15 } else { 1.0 };
        spots.push(Spot {
            name,
            at,
            turn: f64::from(luck(4000.0)) * 6.3,
            size: LARGE * alone * (0.78 + 0.46 * luck(10_000.0)),
            tint: leaf(luck(11_000.0), luck(12_000.0)),
        });
    }
}

/// Behind the houses: a fruit tree, a bush, now and then a great tree.
fn gardens(sim: &World, spots: &mut Vec<Spot>) {
    for house in sim.sites.iter().flat_map(|site| &site.houses) {
        let own = house.at.round();
        for (index, aside) in [-7.0, 0.5, 7.5].into_iter().enumerate() {
            let luck = |salt: f64| scatter(own + salt + 10.0 * index as f64);
            let back = 10.5 + 5.0 * f64::from(luck(101.0));
            let at = house.at - house.facing * back + perp(house.facing) * aside;
            let mut others = sim.sites.iter().flat_map(|site| &site.houses);
            if luck(102.0) > 0.62
                || others.any(|other| other.at.distance(at) < 9.5)
                || sim.land.height(at) < sim.land.water_level() + 1.0
            {
                continue;
            }
            let (name, size) = match luck(103.0) {
                luck if luck < 0.5 => (YOUNG, 0.75),
                luck if luck < 0.93 => (BUSHES[usize::from(luck > 0.72)], 1.2),
                _ => (LEAFY[0], 1.0),
            };
            spots.push(Spot {
                name,
                at,
                turn: f64::from(luck(104.0)) * 6.3,
                size: size * (0.85 + 0.35 * luck(105.0)),
                tint: leaf(luck(106.0), luck(107.0)),
            });
        }
    }
}

/// The hedges round a field with a gate in them, the trees that were let grow there, and what stands on it.
fn enclose(sim: &World, farmland: &Farmland, field: &Field, spots: &mut Vec<Spot>) {
    let land = &sim.land;
    let own = field.middle.round();
    let is_railed = field.crop == Crop::Pasture && scatter(own + 61.0) < 0.3;
    // The gate is in the long side that looks to the town.
    let towns = sim.sites.iter().filter(|site| site.kind == SiteKind::Town);
    let town = towns.min_by(|a, b| {
        let far = |at: DVec2| at.distance_squared(field.middle);
        far(a.at).total_cmp(&far(b.at))
    });
    let nearer = town.map_or(1.0, |town| {
        if field.local(town.at).y < 0.0 {
            -1.0
        } else {
            1.0
        }
    });
    let turn_of = |way: DVec2| -way.y.atan2(way.x);
    for (axis, sign) in [(0, -1.0), (0, 1.0), (1, -1.0), (1, 1.0)] {
        let (length, off) = (field.half[1 - axis], field.half[axis]);
        let place = |along: f64, out: f64| {
            let mut local = DVec2::splat(along);
            local[axis] = sign * (off + out);
            field.place(local)
        };
        let way = if axis == 0 {
            perp(field.along)
        } else {
            field.along
        };
        let count = (2.0 * length / HEDGE).floor().max(1.0);
        let step = 2.0 * length / count;
        let gate = (axis == 1 && sign == nearer).then_some((count / 2.0) as usize);
        for index in 0..count as usize {
            let along = -length + step * (index as f64 + 0.5);
            let at = place(along, 0.0);
            // Between two fields the one that lies lower on the axis plants the hedge.
            let beyond = place(along, 3.0);
            let shared = farmland.fields.iter().any(|other| other.holds(beyond, 0.0));
            if (sign > 0.0 && shared && gate != Some(index))
                || land.height(at) < land.water_level() + 1.0
                || sim.sites.iter().any(|site| site.blocks(at))
            {
                continue;
            }
            let luck = |salt: f64| scatter(at.round() + salt);
            let mut put = |name, size, turn, tint| {
                spots.push(Spot {
                    name,
                    at,
                    turn,
                    size,
                    tint,
                });
            };
            if gate == Some(index) {
                put(GATE, LARGE, turn_of(way), Vec3::ONE);
                continue;
            }
            if is_railed {
                put(RAILS, step as f32 / HEDGE as f32, turn_of(way), Vec3::ONE);
            } else if luck(1.0) < 0.94 {
                let name = HEDGES[usize::from(luck(2.0) > 0.5)];
                let half_turn = if luck(3.0) > 0.5 {
                    std::f64::consts::PI
                } else {
                    0.0
                };
                let tint = leaf(luck(5.0), 0.55 * luck(6.0));
                put(
                    name,
                    1.06 + 0.16 * luck(4.0),
                    turn_of(way) + half_turn,
                    tint,
                );
            }
            if luck(7.0) < 0.13 {
                let name = LEAFY[(luck(8.0) * 3.0) as usize];
                let tint = leaf(luck(9.0), luck(10.0));
                put(
                    name,
                    LARGE * (0.75 + 0.4 * luck(11.0)),
                    luck(12.0).into(),
                    tint,
                );
            }
        }
    }
    furnish(land, field, spots);
}

/// What the season leaves on a field: stooks in rows, hay in cocks, a rick by the hedge.
fn furnish(land: &Terrain, field: &Field, spots: &mut Vec<Spot>) {
    let own = field.middle.round();
    let mut put = |name, local: DVec2, turn: f64| {
        let at = field.place(local);
        if land.slope(at, 8.0) < 0.16 {
            spots.push(Spot {
                name,
                at,
                turn,
                size: LARGE,
                tint: Vec3::ONE,
            });
        }
    };
    let bearing = -field.along.y.atan2(field.along.x);
    let is_hay = field.crop == Crop::Pasture && scatter(own + 71.0) < 0.3;
    let (name, apart) = match field.crop {
        Crop::Stubble => (STOOKS, DVec2::new(17.0, 14.0)),
        Crop::Pasture if is_hay => (COCKS, DVec2::new(19.0, 16.0)),
        _ => (RICK, DVec2::ZERO),
    };
    if apart.x > 0.0 {
        let count = ((field.half - 9.0) / apart).floor();
        for y in -(count.y as i32)..=count.y as i32 {
            for x in -(count.x as i32)..=count.x as i32 {
                let cell = DVec2::new(x.into(), y.into());
                let luck = f64::from(scatter(own + cell * 7.0));
                if luck < 0.85 {
                    let turn = bearing + 0.3 * (luck - 0.4);
                    put(name, cell * apart + 2.5 * luck, turn);
                }
            }
        }
    }
    if matches!(field.crop, Crop::Stubble | Crop::Pasture) && scatter(own + 81.0) < 0.45 {
        let corner = field.half - DVec2::new(13.0, 8.0);
        put(RICK, corner, bearing);
        if scatter(own + 83.0) < 0.5 {
            put(RICK, corner - DVec2::X * 12.0, bearing);
        }
    }
}

/// Reeds in the shallows, in beds with open shore between them.
fn reeds(land: &Terrain, spots: &mut Vec<Spot>) {
    const APART: f64 = 4.2;
    let side = (MAP_SIZE / APART) as i32;
    let level = land.water_level();
    for index in 0..side * side {
        let cell = DVec2::new(f64::from(index % side), f64::from(index / side));
        let luck = |salt: f64| scatter(cell + salt);
        let shift = DVec2::new(luck(21_000.0).into(), luck(22_000.0).into());
        let at = (cell + shift) * APART - MAP_SIZE / 2.0;
        let deep = level - land.height(at);
        let bed = noise(at / 55.0 + 300.0);
        if !(-0.25..0.75).contains(&deep) || luck(23_000.0) > smooth_bed(bed) {
            continue;
        }
        spots.push(Spot {
            name: REEDS,
            at,
            turn: f64::from(luck(24_000.0)) * 6.3,
            size: 0.95 + 0.5 * luck(25_000.0),
            // Lighter than the kit's, which are for a dark marsh.
            tint: Vec3::new(1.9, 1.75, 1.35) * (0.8 + 0.4 * luck(26_000.0)),
        });
    }
}

/// How dense a reed bed is where the noise is so high.
fn smooth_bed(bed: f32) -> f32 {
    ((bed - 0.5) / 0.16).clamp(0.0, 0.8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use railhead_sim::scenario::Scenario;

    #[test]
    fn a_map_has_its_woods_hedges_and_reeds() {
        let sim = World::new(4, Scenario::FIRST_PAYING_LINE);
        let mut world = Drawn::mirrored();
        let country = Country::new(
            &mut world,
            &crate::kit::read(crate::kit::COUNTRY).unwrap(),
            false,
        );
        let farmland = Farmland::new(&sim.land, &sim.sites);
        let mut plants = Plants::new(&country.unwrap(), &sim, &farmland, Vec3::Y * 900.0);
        plants.clear(&mut world, &sim);
        assert!(plants.standing() > 4_000, "{}", plants.standing());
        let trees = plants.all.iter().filter(|plant| plant.growth.shade == 3);
        assert!(trees.clone().count() > 2_000);
        // None of them grows in a crop or in the water.
        for tree in trees {
            assert!(!sim.land.is_water(tree.at));
            let mut fields = farmland.fields.iter();
            assert!(fields.all(|field| !field.holds(tree.at, 2.0)));
        }
        plants.remove(&mut world);
        assert_eq!(plants.standing(), 0);
    }
}
