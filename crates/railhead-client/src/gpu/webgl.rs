//! The bridge to `web/webgl.js`, which draws the mirrored world with render-engine's Three.js
//! package and paints the UI items over it.
use render_engine::scene::Scene;
use render_engine::world::World;
use wasm_bindgen::prelude::*;

use crate::ui::Item;

#[wasm_bindgen(raw_module = "./webgl.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    pub async fn start(canvas: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    fn draw(
        commands: &str,
        data: &[u8],
        scene: &str,
        ui: &[f32],
        width: u32,
        height: u32,
    ) -> Result<(), JsValue>;
}

pub fn error(reason: JsValue) -> String {
    format!("WebGL 2: {}", js_sys::Error::from(reason).to_string())
}

/// Floats per item: the glyph's code point or 0 for a rectangle, then its place, extent, corner
/// radius and colour.
const PACKED: usize = 10;

pub(super) fn render(
    world: &mut World,
    scene: &Scene,
    ui: &[Item],
    size: (u32, u32),
) -> Result<(), String> {
    let changes = world.mirror_changes(&[]);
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
    draw(
        &changes.commands,
        &changes.data.contiguous(),
        &render_engine::mirror::scene_json(scene),
        &items,
        size.0,
        size.1,
    )
    .map_err(error)
}
