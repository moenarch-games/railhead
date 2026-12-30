//! The models, by the names the railway kit (`kits/railway.md`) gives them, each with the coarser levels it
//! is drawn with from afar. `scripts/pack-kits.sh` packs them for the game.
use std::collections::BTreeMap;
use std::rc::Rc;

use glam::{DVec3, Vec3};
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::places::SiteKind;
use railhead_sim::signal::SignalKind;
use render_engine::material::StandardMaterial;
use render_engine::mesh::MeshData;
use render_engine::world::{MaterialId, MeshId, World as Drawn};
use render_engine_kits::Loader;
use render_engine_kits::lod::{LodChain, LodView, Tier};
use render_engine_kits::texture::Encoding;

use crate::camera;

pub const ENGINE: &str = "railway.engine";
pub const TENDER: &str = "railway.tender";
/// The engine and its tender in the colours of every kind of engine: the kit's green, black and crimson.
pub const STEAMERS: [[&str; 2]; 3] = [
    [ENGINE, TENDER],
    ["railway.engine.goods", "railway.tender.goods"],
    ["railway.engine.express", "railway.tender.express"],
];
/// What the green of the kit's livery is multiplied by for them.
const PAINTS: [Vec3; 3] = [
    Vec3::ONE,
    Vec3::new(1.1, 0.27, 0.80),
    Vec3::new(11.0, 0.24, 0.46),
];
/// Where the kit's atlas has the two greens: from their left and upper edges to the others.
const LIVERY: [f32; 4] = [0.75, 0.875, 0.781_25, 0.890_625];
const TRACK: &str = "railway.track.straight";
pub const BUFFER_STOP: &str = "railway.track.buffer-stop";
pub const LEVER: &str = "railway.track.lever";
/// Where lines cross on the level.
pub const DIAMOND: &str = "railway.track.diamond";
/// A signal's arm hangs at the post's `arm`, which the kit describes.
pub const ARM_DANGER: &str = "railway.signal.arm-danger";
pub const ARM_CLEAR: &str = "railway.signal.arm-clear";
pub const PLATFORM: &str = "railway.station.platform";
pub const PLATFORM_END: &str = "railway.station.platform-end";
pub const WATER_TOWER: &str = "railway.station.water-tower";
pub const STATION: &str = "railway.station.house";
pub const SHELTER: &str = "railway.station.shelter";
pub const FOOTBRIDGE: &str = "railway.station.footbridge";
pub const CHURCH: &str = "railway.town.church";
pub const ARCH: &str = "railway.bridge.arch";
pub const GIRDER: &str = "railway.bridge.girder";
pub const TRUSS: &str = "railway.bridge.truss";
pub const PIER: &str = "railway.bridge.pier";
pub const ABUTMENT: &str = "railway.bridge.abutment";
/// A span over other track, shallow enough for trains below it.
pub const OVER: &str = "railway.bridge.over";
/// Under two tracks.
pub const ARCH_WIDE: &str = "railway.bridge.arch-wide";
pub const PIER_WIDE: &str = "railway.bridge.pier-wide";
pub const ABUTMENT_WIDE: &str = "railway.bridge.abutment-wide";

/// A tunnel's portals for one bore and for two side by side, of stone and of brick; a bore behind
/// them, which ends in the dark; the wall of the cutting before them, its top at the origin and its back to its
/// z; and the tower of a shaft.
pub const PORTAL_STONE: &str = "railway.tunnel.portal-stone";
pub const PORTAL_BRICK: &str = "railway.tunnel.portal-brick";
pub const PORTAL_WIDE_STONE: &str = "railway.tunnel.portal-wide-stone";
pub const PORTAL_WIDE_BRICK: &str = "railway.tunnel.portal-wide-brick";
pub const LINING: &str = "railway.tunnel.lining";
pub const WALL_STONE: &str = "railway.tunnel.wall-stone";
pub const WALL_BRICK: &str = "railway.tunnel.wall-brick";
pub const SHAFT: &str = "railway.tunnel.shaft";
const TUNNEL: [&str; 8] = [
    PORTAL_STONE,
    PORTAL_BRICK,
    PORTAL_WIDE_STONE,
    PORTAL_WIDE_BRICK,
    LINING,
    WALL_STONE,
    WALL_BRICK,
    SHAFT,
];

/// A town's houses.
pub const HOUSES: [&str; 6] = [
    "railway.town.house-1",
    "railway.town.house-2",
    "railway.town.house-3",
    "railway.town.house-4",
    "railway.town.house-5",
    "railway.town.house-6",
];

/// The post of a signal.
#[must_use]
pub fn signal(kind: SignalKind) -> &'static str {
    match kind {
        SignalKind::Block => "railway.signal.block",
        SignalKind::Junction => "railway.signal.junction",
    }
}

#[must_use]
pub fn wagon(kind: Wagon) -> &'static str {
    match kind {
        Wagon::Coach => "railway.wagon.coach",
        Wagon::Flat => "railway.wagon.timber",
        Wagon::Hopper => "railway.wagon.ore",
        Wagon::Van => "railway.wagon.van",
        Wagon::Tub => "railway.wagon.coal",
    }
}

/// What a wagon of `cargo` shows of its load; closed wagons show none.
#[must_use]
pub fn load(cargo: Cargo) -> Option<&'static str> {
    match cargo {
        Cargo::Logs => Some("railway.load.logs"),
        Cargo::Ore => Some("railway.load.ore"),
        Cargo::Coal => Some("railway.load.coal"),
        Cargo::Lumber | Cargo::Iron | Cargo::Passengers => None,
    }
}

/// The buildings of an industry; a town has houses instead.
#[must_use]
pub fn site(kind: SiteKind) -> Option<&'static str> {
    match kind {
        SiteKind::Town => None,
        SiteKind::Forest => Some("railway.site.forest"),
        SiteKind::Sawmill => Some("railway.site.sawmill"),
        SiteKind::Mine => Some("railway.site.iron-mine"),
        SiteKind::Works => Some("railway.site.ironworks"),
        SiteKind::Colliery => Some("railway.site.colliery"),
    }
}

/// A model in the renderer's world.
pub struct Model {
    /// From the finest to the coarsest.
    meshes: Vec<MeshId>,
    pub running: Option<crate::running::Gear>,
    levels: Levels,
    pub material: MaterialId,
}

impl Model {
    pub fn nearest(&self, mesh: MeshId) -> bool {
        self.meshes[0] == mesh
    }

    /// The mesh to draw a copy `scale` times as large `distance` metres away with.
    #[must_use]
    pub fn mesh(&self, distance: f32, scale: f32) -> MeshId {
        self.meshes[self.levels.at(distance, scale)]
    }
}

/// Which level of a model a distance asks for.
#[derive(Clone)]
pub struct Levels(LodChain);

impl Levels {
    #[must_use]
    pub fn new(chain: LodChain) -> Self {
        Self(chain)
    }

    #[must_use]
    pub fn at(&self, distance: f32, scale: f32) -> usize {
        let view = LodView {
            tier: Tier::High,
            fov_y: camera::FIELD,
            scale,
        };
        self.0.select(distance, view).unwrap_or(0)
    }
}

/// `mesh` with its livery in another colour.
fn painted(mesh: &MeshData, paint: Vec3) -> MeshData {
    let mut mesh = mesh.clone();
    let [left, top, right, bottom] = LIVERY;
    for (color, uv) in mesh.colors.iter_mut().zip(&mesh.uvs) {
        if (left..right).contains(&uv.x) && (top..bottom).contains(&uv.y) {
            *color *= paint.extend(1.0);
        }
    }
    mesh
}

pub struct Kit {
    models: BTreeMap<String, Rc<Model>>,
    /// A straight unit of track at each of its levels, to be bent along a line.
    pub track: Vec<MeshData>,
    pub track_levels: Levels,
    /// The kit's one material.
    pub material: MaterialId,
    /// Coloured by its vertices alone, for what is made in code.
    pub plain: MaterialId,
    /// Where an engine's smoke leaves it.
    pub chimney: Vec3,
    /// Where the arm hangs on each kind of signal's post.
    arms: BTreeMap<SignalKind, Vec3>,
}

impl Kit {
    /// Puts every model of the kit in `tar` into `world`.
    ///
    /// # Errors
    ///
    /// If `tar` is not the railway kit.
    pub fn new(world: &mut Drawn, tar: &[u8]) -> Result<Self, String> {
        let kit = render_engine_kits::Kit::open(unpack(tar)?).map_err(|error| error.to_string())?;
        let mut loader = Loader::new(Encoding::Rgba8);
        let mut material = None;
        let mut models = BTreeMap::new();
        let mut track = None;
        let keys: Vec<String> = kit.keys().map(str::to_owned).collect();
        for key in keys {
            let chain = kit
                .lod_chain(&key)
                .ok_or_else(|| format!("{key} has no levels"))?;
            let mut meshes = Vec::new();
            for level in &chain.levels {
                let scene = kit
                    .scene(&key, &level.variant)
                    .map_err(|error| error.to_string())?;
                let [part] = <[_; 1]>::try_from(scene.parts)
                    .map_err(|parts| format!("{key} has {} parts, not one", parts.len()))?;
                if material.is_none() {
                    let standard = loader
                        .material(world, &kit, &part.material)
                        .map_err(|error| error.to_string())?;
                    material = Some(world.add_material(&StandardMaterial {
                        // Stone, brick and leaves: under the open sky a gloss would veil them.
                        reflectance: 0.2,
                        ..standard
                    }));
                }
                meshes.push(part.mesh);
            }
            if key == TRACK {
                track = Some((meshes, Levels(chain)));
                continue;
            }
            // An engine and a tender once in every colour, all else as the kit has it.
            let half = STEAMERS[0].iter().position(|name| *name == key);
            let coats: Vec<(String, Vec3)> = match half {
                Some(half) => {
                    let names = STEAMERS.map(|names| names[half].to_owned());
                    names.into_iter().zip(PAINTS).collect()
                }
                None => vec![(key.clone(), Vec3::ONE)],
            };
            for (name, paint) in coats {
                let meshes: Vec<MeshData> =
                    meshes.iter().map(|mesh| painted(mesh, paint)).collect();
                let running = kit.piece(&key).and_then(|piece| {
                    let gauge = kit.descriptor()?["measures"]["gauge"].as_f64()?;
                    crate::running::split(
                        world,
                        &meshes[0],
                        piece.json,
                        gauge as f32,
                        key == ENGINE,
                    )
                });
                let model = Model {
                    running,
                    meshes: meshes.iter().map(|mesh| world.add_mesh(mesh)).collect(),
                    levels: Levels(chain.clone()),
                    material: material.expect("a piece has a level"),
                };
                models.insert(name, Rc::new(model));
            }
        }
        let plain = world.add_material(&StandardMaterial {
            perceptual_roughness: 0.85,
            reflectance: 0.25,
            ..StandardMaterial::color(Vec3::ONE)
        });
        if let Some(missing) = names().find(|name| !models.contains_key(*name)) {
            return Err(format!("the kit has no {missing}"));
        }
        let (track, track_levels) = track.ok_or("the kit has no track")?;
        let engine = kit.piece(ENGINE).ok_or("the kit describes no engine")?;
        let place = |of: &serde_json::Value| {
            DVec3::from([0, 1, 2].map(|axis| of[axis].as_f64().unwrap_or(0.0))).as_vec3()
        };
        let chimney = place(&engine.json["chimney"]);
        let arms = SignalKind::ALL.map(|kind| {
            let post = kit.piece(signal(kind));
            (
                kind,
                post.map_or(Vec3::ZERO, |post| place(&post.json["arm"])),
            )
        });
        Ok(Self {
            models,
            track,
            track_levels,
            material: material.ok_or("the kit is empty")?,
            plain,
            chimney,
            arms: BTreeMap::from(arms),
        })
    }

    /// Where the arm hangs on a post.
    #[must_use]
    pub fn arm(&self, kind: SignalKind) -> Vec3 {
        self.arms[&kind]
    }

    /// # Panics
    ///
    /// If no model has the name, which `new` rules out for the names here.
    #[must_use]
    pub fn get(&self, name: &str) -> Rc<Model> {
        self.models[name].clone()
    }
}

/// Every name the game draws.
fn names() -> impl Iterator<Item = &'static str> {
    let single = [
        ENGINE,
        TENDER,
        BUFFER_STOP,
        LEVER,
        PLATFORM,
        PLATFORM_END,
        STATION,
        WATER_TOWER,
        CHURCH,
        ARCH,
        GIRDER,
        TRUSS,
        PIER,
        ABUTMENT,
        DIAMOND,
        ARM_DANGER,
        ARM_CLEAR,
        SHELTER,
        FOOTBRIDGE,
        OVER,
        ARCH_WIDE,
        PIER_WIDE,
        ABUTMENT_WIDE,
    ];
    single
        .into_iter()
        .chain(STEAMERS.into_iter().flatten())
        .chain(SignalKind::ALL.map(signal))
        .chain(HOUSES)
        .chain(TUNNEL)
        .chain(Wagon::ALL.map(wagon))
        .chain(Cargo::ALL.into_iter().filter_map(load))
        .chain(SiteKind::ALL.into_iter().filter_map(site))
}

/// The files of a tar archive as `scripts/pack-kits.sh` packs them (ustar, short names).
pub fn unpack(tar: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    const BLOCK: usize = 512;
    let text = |field: &[u8]| {
        let end = field.iter().position(|byte| *byte == 0);
        String::from_utf8_lossy(&field[..end.unwrap_or(field.len())]).into_owned()
    };
    let mut files = BTreeMap::new();
    let mut at = 0;
    while let Some(header) = tar.get(at..at + BLOCK).filter(|header| header[0] != 0) {
        let name = text(&header[..100]);
        let size = usize::from_str_radix(text(&header[124..136]).trim(), 8)
            .map_err(|_| format!("the kit's archive is damaged at {name:?}"))?;
        at += BLOCK;
        let file = tar
            .get(at..at + size)
            .ok_or_else(|| format!("the kit's archive ends within {name:?}"))?;
        if matches!(header[156], 0 | b'0') {
            let folder = text(&header[345..500]);
            let path = if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            };
            files.insert(path.trim_start_matches("./").to_owned(), file.to_vec());
        }
        at += size.next_multiple_of(BLOCK);
    }
    Ok(files)
}

/// The archives of the kits the game draws with.
pub const RAILWAY: &str = "railway.kit.tar";
pub const COUNTRY: &str = "railway-country.kit.tar";
pub const PEOPLE: &str = "railway-people.kit.tar";

/// What is in them.
pub struct Archives {
    pub railway: Vec<u8>,
    pub country: Vec<u8>,
    pub people: Vec<u8>,
}

/// An archive: beside the program, or where the script puts it.
///
/// # Errors
///
/// If it is in neither place.
#[cfg(not(target_arch = "wasm32"))]
pub fn read(name: &str) -> Result<Vec<u8>, String> {
    const FETCHED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target");
    let beside = std::env::current_exe()
        .ok()
        .map(|program| program.with_file_name(name));
    beside
        .into_iter()
        .chain([std::path::Path::new(FETCHED).join(name)])
        .find_map(|path| std::fs::read(path).ok())
        .ok_or_else(|| "the models are missing: run scripts/pack-kits.sh".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
impl Archives {
    /// All of them.
    ///
    /// # Errors
    ///
    /// If one is missing.
    pub fn read() -> Result<Self, String> {
        Ok(Self {
            railway: read(RAILWAY)?,
            country: read(COUNTRY)?,
            people: read(PEOPLE)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models;

    #[test]
    fn the_kit_has_every_model_and_fits_the_simulation() {
        let tar = read(RAILWAY).expect("the kit is packed");
        let mut world = Drawn::mirrored();
        let kit = Kit::new(&mut world, &tar).unwrap();
        for name in names() {
            let model = kit.get(name);
            let levels: Vec<usize> = [10.0, 300.0, 1_000.0, 4_000.0]
                .map(|distance| model.levels.at(distance, 1.0))
                .into();
            assert!(levels.is_sorted() && levels[0] == 0, "{name}: {levels:?}");
        }
        for key in [ENGINE, TENDER].into_iter().chain(Wagon::ALL.map(wagon)) {
            assert!(
                kit.get(key).running.is_some(),
                "missing running gear for {key}"
            );
        }
        // An express is not green.
        let livery = |mesh: &MeshData| {
            let color = |v: usize| (mesh.uvs[v], mesh.colors[v]);
            (0..mesh.uvs.len()).map(color).collect::<Vec<_>>()
        };
        let green = MeshData {
            uvs: vec![glam::Vec2::new(0.76, 0.88), glam::Vec2::new(0.2, 0.2)],
            colors: vec![glam::Vec4::ONE; 2],
            ..MeshData::default()
        };
        let crimson = livery(&painted(&green, PAINTS[2]));
        assert!(crimson[0].1.x > 5.0 && crimson[1].1 == glam::Vec4::ONE);
        assert!(kit.chimney.y > 4.0);
        assert!(SignalKind::ALL.iter().all(|kind| kit.arm(*kind).y > 6.0));

        // What `models` and `bridges` say of the parts' sizes is what the kit says.
        let kit = render_engine_kits::Kit::open(unpack(&tar).unwrap()).unwrap();
        let measures = &kit.descriptor().unwrap()["measures"];
        let is = |value: &serde_json::Value, wanted: f64| {
            let value = value.as_f64().unwrap();
            assert!((value - wanted).abs() < 1e-6, "{value}, not {wanted}");
        };
        is(&measures["railTop"], f64::from(models::RAIL_TOP));
        is(&measures["track"], models::TRACK_UNIT);
        is(&measures["platform"]["unit"], models::PLATFORM_UNIT);
        is(&measures["platform"]["trackMiddle"], models::PLATFORM_ASIDE);
        is(
            &measures["lengths"]["wagon"],
            railhead_sim::train::WAGON_LENGTH,
        );
        let engine = &measures["lengths"];
        let long = engine["engine"].as_f64().unwrap() + engine["tender"].as_f64().unwrap();
        assert!((long - railhead_sim::train::ENGINE_LENGTH).abs() < 1e-6);
        let bridge = &measures["bridge"];
        is(&bridge["arch"], crate::bridges::ARCH);
        is(&bridge["girder"], crate::bridges::GIRDER);
        is(&bridge["truss"], crate::bridges::TRUSS_BAY);
        is(&bridge["over"], crate::bridges::OVER);
        is(&measures["spacing"], railhead_sim::double::SPACING);
        let tunnel = &measures["tunnel"];
        is(&tunnel["top"], crate::tunnels::TOP);
        is(&tunnel["half"], crate::tunnels::HALF);
        is(&tunnel["depth"], crate::tunnels::DEPTH);
        is(&tunnel["wall"], crate::tunnels::WALL);
        is(&bridge["pier"], crate::bridges::PIER);
        is(&bridge["archSeat"], crate::bridges::ARCH_SEAT);
        is(&bridge["girderSeat"], crate::bridges::GIRDER_SEAT);
    }

    #[test]
    fn a_damaged_archive_is_refused() {
        assert!(unpack(&[b'x'; 700]).is_err());
        assert!(unpack(&[]).unwrap().is_empty());
        assert!(Kit::new(&mut Drawn::mirrored(), &[]).is_err());
    }
}
