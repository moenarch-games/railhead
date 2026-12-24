//! Copies of the kit's models that stand on the map, each drawn at the level its distance from the
//! camera asks for.
use std::rc::Rc;

use glam::{Mat4, Vec3, Vec4Swizzles};
use render_engine::world::{
    Appearance, Instance, InstanceId, MaterialId, MeshId, ShadowCasting, World as Drawn,
};

use crate::kit::{Levels, Model};

/// One copy of `mesh` at `place`.
#[must_use]
pub fn copy(mesh: MeshId, material: MaterialId, place: Mat4) -> Instance {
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

/// One copy of `model` at `place`, seen from `eye`.
#[must_use]
pub fn seen(model: &Model, place: Mat4, eye: Vec3) -> Instance {
    let distance = place.w_axis.xyz().distance(eye);
    let mesh = model.mesh(distance, place.y_axis.length());
    copy(mesh, model.material, place)
}

pub struct Stand {
    model: Rc<Model>,
    place: Instance,
    shown: Option<InstanceId>,
}

impl Stand {
    /// `place` as [`seen`] gives it, not yet shown.
    #[must_use]
    pub fn new(model: Rc<Model>, place: Instance) -> Self {
        Self {
            model,
            place,
            shown: None,
        }
    }

    /// Shows or hides it.
    pub fn show(&mut self, world: &mut Drawn, wanted: bool) {
        match (wanted, self.shown) {
            (true, None) => self.shown = Some(world.add_instance(self.place)),
            (false, Some(id)) => {
                world.remove_instance(id);
                self.shown = None;
            }
            _ => {}
        }
    }

    #[cfg(test)]
    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// Draws it as it is seen from `eye`.
    pub fn focus(&mut self, world: &mut Drawn, eye: Vec3) {
        let mesh = seen(&self.model, self.place.world_from_local, eye).mesh;
        if mesh != self.place.mesh {
            self.place.mesh = mesh;
            if let Some(id) = self.shown {
                world.set_instance(id, self.place);
            }
        }
    }
}

/// A stretch of track: a mesh of its own at every level.
pub struct Strip {
    meshes: Vec<MeshId>,
    shown: InstanceId,
    /// From its middle to its ends.
    half: f32,
}

impl Strip {
    pub fn new(
        world: &mut Drawn,
        meshes: Vec<MeshId>,
        material: MaterialId,
        middle: Vec3,
        half: f32,
    ) -> Self {
        let place = Instance {
            shadow: ShadowCasting::NONE,
            ..copy(meshes[0], material, Mat4::from_translation(middle))
        };
        Self {
            meshes,
            shown: world.add_instance(place),
            half,
        }
    }

    /// Where its middle is.
    #[must_use]
    pub fn middle(&self, world: &Drawn) -> Vec3 {
        world.instance(self.shown).world_from_local.w_axis.xyz()
    }

    pub fn focus(&self, world: &mut Drawn, levels: &Levels, eye: Vec3) {
        let mut place = world.instance(self.shown);
        let distance = place.world_from_local.w_axis.xyz().distance(eye) - self.half;
        place.mesh = self.meshes[levels.at(distance.max(0.0), 1.0)];
        // Setting what is there already changes nothing.
        world.set_instance(self.shown, place);
    }

    pub fn remove(self, world: &mut Drawn) {
        world.remove_instance(self.shown);
        for mesh in self.meshes {
            world.remove_mesh(mesh);
        }
    }
}
