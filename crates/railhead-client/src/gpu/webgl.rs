//! The bridge to `web/webgl.js`, which draws the mirrored world with render-engine's Three.js
//! package, moves the particles and paints the UI items over it.
use render_engine::material::TextureData;
use render_engine::mirror::MirrorChanges;
use render_engine::particles::{
    ColorBlend, Emitter, InitModifier, Orient, ParticleBlend, ShapeDimension, Value,
};
use render_engine::renderer::ViewSettings;
use render_engine::scene::Scene;
use render_engine::world::World;
use serde_json::{Value as Json, json};
use wasm_bindgen::prelude::*;

use crate::ui::Item;

#[wasm_bindgen(raw_module = "./webgl.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub async fn start(canvas: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name = addEmitter)]
    fn add_emitter(description: &str, side: u32, picture: &[u8]) -> u32;
    pub fn burst(emitter: u32, count: u32, place: &[f32]);
    pub fn step(seconds: f32);
    #[wasm_bindgen(catch)]
    fn draw(
        commands: &str,
        data: &[u8],
        ui: &[f32],
        width: u32,
        height: u32,
    ) -> Result<(), JsValue>;
}

pub fn error(reason: JsValue) -> String {
    format!("WebGL 2: {}", js_sys::Error::from(reason).to_string())
}

fn value<T>(value: Value<T>, encode: impl Fn(T) -> Json) -> Json {
    match value {
        Value::Const(v) => encode(v),
        Value::Uniform { min, max } => json!({ "min": encode(min), "max": encode(max) }),
    }
}

fn modifier(modifier: InitModifier) -> Json {
    let scalar = |v| value(v, |v: f32| json!(v));
    let vector = |v| value(v, |v: glam::Vec3| json!(v.to_array()));
    match modifier {
        InitModifier::PositionSphere {
            center,
            radius,
            dimension,
        } => json!({
            "kind": "positionSphere", "center": center.to_array(), "radius": radius,
            "dimension": if dimension == ShapeDimension::Volume { "volume" } else { "surface" },
        }),
        InitModifier::VelocitySphere { center, speed } => json!({
            "kind": "velocitySphere", "center": center.to_array(), "speed": scalar(speed),
        }),
        InitModifier::VelocityCone {
            direction,
            spread,
            speed,
        } => json!({
            "kind": "velocityCone", "direction": direction.to_array(), "spread": spread,
            "speed": scalar(speed),
        }),
        InitModifier::Velocity(v) => json!({ "kind": "velocity", "value": vector(v) }),
        InitModifier::Position(v) => json!({ "kind": "position", "value": vector(v) }),
        InitModifier::Color(v) => {
            json!({ "kind": "color", "value": value(v, |v| json!(v.to_array())) })
        }
        InitModifier::Lifetime(v) => json!({ "kind": "lifetime", "value": scalar(v) }),
        InitModifier::Size(v) => json!({ "kind": "size", "value": scalar(v) }),
        InitModifier::Age(v) => json!({ "kind": "age", "value": scalar(v) }),
    }
}

/// Describes an effect as three-lighting's `ParticleEmitter` takes it.
pub(super) fn add(e: &Emitter, picture: &TextureData) -> u32 {
    let sizes = e.size_over_life.as_ref().map(|over| {
        let keys = over.keys.iter().map(|(t, v)| (*t, v.to_array()));
        keys.collect::<Vec<_>>()
    });
    let colors = e.color_over_life.as_ref().map(|over| {
        let keys = over.gradient.keys.iter().map(|(t, v)| (*t, v.to_array()));
        let blend = match over.blend {
            ColorBlend::Overwrite => "overwrite",
            ColorBlend::Multiply => "multiply",
            ColorBlend::Add => "add",
        };
        json!({ "gradient": keys.collect::<Vec<_>>(), "blend": blend })
    });
    let init: Vec<Json> = e.init.iter().copied().map(modifier).collect();
    let spawner = json!({
        "count": e.spawner.count, "spawnDuration": e.spawner.spawn_duration,
        "period": e.spawner.period, "cycles": e.spawner.cycles,
    });
    let description = json!({
        "capacity": e.capacity, "seed": e.seed, "init": init, "active": e.active,
        "spawner": spawner, "accel": e.accel.to_array(), "roundness": e.roundness,
        "depthFade": e.depth_fade, "sizeOverLife": sizes, "colorOverLife": colors,
        "orient": if e.orient == Orient::AlongVelocity { "alongVelocity" } else { "cameraPlane" },
        "blend": if e.blend == ParticleBlend::Alpha { "alpha" } else { "add" },
    });
    add_emitter(&description.to_string(), picture.width, &picture.levels[0])
}

/// Floats per item: the glyph's code point or 0 for a rectangle, then its place, extent, corner
/// radius and colour.
const PACKED: usize = 10;

pub(super) fn render(
    world: &mut World,
    view: &ViewSettings,
    scene: &Scene,
    ui: &[Item],
    size: (u32, u32),
) -> Result<(), String> {
    let MirrorChanges { commands, data, .. } = world.mirror_frame(scene, view, &[]);
    let mut items = Vec::with_capacity(ui.len() * PACKED);
    for item in ui {
        let (tag, at, extent, radius, color) = match *item {
            Item::Glyph {
                pen,
                character,
                size,
                color,
            } => (
                character as u32 as f32,
                pen,
                glam::Vec2::splat(size),
                0.0,
                color,
            ),
            Item::Rect {
                position,
                size,
                radius,
                color,
            } => (0.0, position, size, radius, color),
        };
        items.extend([
            tag, at.x, at.y, extent.x, extent.y, radius, color.x, color.y, color.z, color.w,
        ]);
    }
    draw(&commands, &data.contiguous(), &items, size.0, size.1).map_err(error)
}
