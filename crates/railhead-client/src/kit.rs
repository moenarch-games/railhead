//! The models by name. The names are those of asset-tooling's railway kit; a model the kit does
//! not have is drawn as the plain solid of the same name in `models`.
use std::collections::BTreeMap;

use glam::Vec3;
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::places::SiteKind;
use render_engine::material::StandardMaterial;
use render_engine::world::{MaterialId, MeshId, World as Drawn};

use crate::models;

pub const ENGINE: &str = "railway.engine";
pub const TENDER: &str = "railway.tender";
pub const PLATFORM: &str = "railway.station.platform";
pub const STATION: &str = "railway.station.house";
pub const CHURCH: &str = "railway.town.church";
pub const ARCH: &str = "railway.bridge.arch";
pub const GIRDER: &str = "railway.bridge.girder";
pub const TRUSS: &str = "railway.bridge.truss";
pub const PIER: &str = "railway.bridge.pier";
pub const ABUTMENT: &str = "railway.bridge.abutment";
pub const PUFF: &str = "smoke";

/// A town's houses.
pub const HOUSES: [&str; 3] = [
    "railway.town.house-1",
    "railway.town.house-2",
    "railway.town.house-3",
];
/// Conifers, then leafy trees.
pub const TREES: [&str; 2] = ["railway.tree.conifer-1", "railway.tree.broadleaf-1"];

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
#[derive(Clone, Copy)]
pub struct Model {
    pub mesh: MeshId,
    pub material: MaterialId,
}

pub struct Kit {
    models: BTreeMap<&'static str, Model>,
    /// Coloured by its vertices alone, for what is made in code.
    pub plain: MaterialId,
}

impl Kit {
    /// Puts every model into `world`.
    pub fn new(world: &mut Drawn) -> Self {
        let plain = world.add_material(&StandardMaterial {
            perceptual_roughness: 0.85,
            reflectance: 0.25,
            ..StandardMaterial::color(Vec3::ONE)
        });
        let mut kit = Self {
            models: BTreeMap::new(),
            plain,
        };
        for (name, mesh) in models::all() {
            let model = Model {
                mesh: world.add_mesh(&mesh),
                material: plain,
            };
            kit.models.insert(name, model);
        }
        kit
    }

    /// # Panics
    ///
    /// If no model has the name, which `models::all` rules out for the names here.
    #[must_use]
    pub fn get(&self, name: &str) -> Model {
        self.models[name]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_has_a_model() {
        let known: Vec<&str> = models::all().into_iter().map(|(name, _)| name).collect();
        let wanted = [ENGINE, TENDER, PLATFORM, STATION, CHURCH, PUFF]
            .into_iter()
            .chain([ARCH, GIRDER, TRUSS, PIER, ABUTMENT])
            .chain(HOUSES)
            .chain(TREES)
            .chain(Wagon::ALL.map(wagon))
            .chain(Cargo::ALL.into_iter().filter_map(load))
            .chain(SiteKind::ALL.into_iter().filter_map(site));
        for name in wanted {
            assert!(known.contains(&name), "{name}");
        }
    }
}
