//! The drawn UI: rounded rectangles and text as items in frame pixels, and the panels and buttons
//! made of them. render-engine draws the items as overlay quads, their glyphs from an atlas
//! texture; the WebGL 2 page paints them itself.
//!
//! The font is Barlow Semi Condensed SemiBold (SIL Open Font License, `assets/fonts/OFL.txt`).

use std::collections::HashMap;
use std::sync::LazyLock;

use glam::{Vec2, Vec4};
use render_engine::material::{Sampler, TextureData};
use render_engine::scene::{OverlayImage, OverlayQuad};
use render_engine::wgpu;
use render_engine::world::{TextureId, World};

static FONT: LazyLock<fontdue::Font> = LazyLock::new(|| {
    fontdue::Font::from_bytes(
        &include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf")[..],
        fontdue::FontSettings::default(),
    )
    .expect("the bundled UI font parses")
});

/// The font's cap height as a share of its size (Barlow: 700 of 1000 units).
const CAP_HEIGHT: f32 = 0.7;
/// Extra space after every letter, as a share of the font size.
const TRACKING: f32 = 0.02;

/// One thing the UI draws, in frame pixels (top left the origin, y down). Colours are linear RGB
/// with straight alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Rect {
        position: Vec2,
        size: Vec2,
        radius: f32,
        color: Vec4,
    },
    /// A glyph of the font at `size` pixels, its pen at `pen` (x, baseline).
    Glyph {
        pen: Vec2,
        character: char,
        size: f32,
        color: Vec4,
    },
}

/// The linear colour of sRGB `hex` (0xRRGGBB).
#[must_use]
pub fn rgb(hex: u32) -> glam::Vec3 {
    let channel = |shift: u32| {
        let value = ((hex >> shift) & 0xff) as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    glam::Vec3::new(channel(16), channel(8), channel(0))
}

/// The width of `text` at `size` pixels.
#[must_use]
pub fn advance(text: &str, size: f32) -> f32 {
    let mut end = 0.0;
    lay(text, size, |_, x, width| end = x + width);
    end
}

/// Calls `place` with every character, its pen and its advance.
fn lay(text: &str, size: f32, mut place: impl FnMut(char, f32, f32)) {
    let mut x = 0.0;
    let mut previous = None;
    for character in text.chars() {
        if let Some(left) = previous {
            x += FONT.horizontal_kern(left, character, size).unwrap_or(0.0) + TRACKING * size;
        }
        let width = FONT.metrics(character, size).advance_width;
        place(character, x, width);
        x += width;
        previous = Some(character);
    }
}

/// The glyph atlas' side in texels.
const ATLAS: u32 = 1024;

/// A glyph's bitmap in the atlas and its offset from the pen.
#[derive(Clone, Copy, Debug)]
struct Placed {
    at: Vec2,
    size: Vec2,
    left: f32,
    bottom: f32,
}

/// The glyphs drawn so far, white with their coverage in the alpha, shelf-packed as they are first
/// needed. A full atlas starts over (glyphs placed earlier in that frame may show wrongly for it).
pub struct Atlas {
    texture: TextureId,
    glyphs: HashMap<(char, u32), Placed>,
    /// The shelf being filled: its next free column, its top and its height.
    shelf: (u32, u32, u32),
}

impl Atlas {
    pub fn new(world: &mut World) -> Self {
        let texture = world.add_texture(&TextureData {
            width: ATLAS,
            height: ATLAS,
            format: wgpu::TextureFormat::Rgba8Unorm,
            levels: vec![[255, 255, 255, 0].repeat((ATLAS * ATLAS) as usize)],
            // Glyphs are drawn texel for pixel.
            sampler: Sampler {
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Nearest,
                min_filter: wgpu::FilterMode::Nearest,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                anisotropy_clamp: None,
            },
        });
        Self {
            texture,
            glyphs: HashMap::new(),
            shelf: (0, 0, 0),
        }
    }

    fn place(&mut self, world: &mut World, character: char, size: u32) -> Placed {
        if let Some(placed) = self.glyphs.get(&(character, size)) {
            return *placed;
        }
        let (metrics, coverage) = FONT.rasterize(character, size as f32);
        let (width, height) = (metrics.width as u32, metrics.height as u32);
        let (mut x, mut y, mut row) = self.shelf;
        if x + width > ATLAS {
            (x, y, row) = (0, y + row + 1, 0);
        }
        if y + height > ATLAS {
            self.glyphs.clear();
            (x, y, row) = (0, 0, 0);
        }
        if width > 0 && height > 0 {
            let pixels: Vec<u8> = coverage.iter().flat_map(|&a| [255, 255, 255, a]).collect();
            world.write_texture(self.texture, (x, y), (width, height), &pixels);
        }
        self.shelf = (x + width + 1, y, row.max(height));
        let placed = Placed {
            at: Vec2::new(x as f32, y as f32),
            size: Vec2::new(width as f32, height as f32),
            left: metrics.xmin as f32,
            bottom: metrics.ymin as f32,
        };
        self.glyphs.insert((character, size), placed);
        placed
    }

    /// `items` as overlay quads.
    pub fn quads(&mut self, world: &mut World, items: &[Item]) -> Vec<OverlayQuad> {
        let mut quads = Vec::with_capacity(items.len());
        for item in items {
            match *item {
                Item::Rect {
                    position,
                    size,
                    radius,
                    color,
                } => quads.push(OverlayQuad::new(position, size, color).rounded(radius)),
                Item::Glyph {
                    pen,
                    character,
                    size,
                    color,
                } => {
                    let placed = self.place(world, character, size.round().max(1.0) as u32);
                    if placed.size.min_element() <= 0.0 {
                        continue;
                    }
                    let corner =
                        pen.round() + Vec2::new(placed.left, -placed.bottom - placed.size.y);
                    let image = OverlayImage {
                        texture: self.texture,
                        uv_min: placed.at / ATLAS as f32,
                        uv_max: (placed.at + placed.size) / ATLAS as f32,
                    };
                    quads.push(OverlayQuad::new(corner, placed.size, color).with_image(image));
                }
            }
        }
        quads
    }
}

/// A rectangle in layout pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub at: Vec2,
    pub size: Vec2,
}

impl Area {
    #[must_use]
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            at: Vec2::new(x, y),
            size: Vec2::new(width, height),
        }
    }

    #[must_use]
    pub fn contains(&self, point: Vec2) -> bool {
        point.cmpge(self.at).all() && point.cmplt(self.at + self.size).all()
    }

    /// Cuts `height` off the top.
    pub fn row(&mut self, height: f32) -> Self {
        let row = Self {
            at: self.at,
            size: Vec2::new(self.size.x, height),
        };
        self.at.y += height;
        self.size.y -= height;
        row
    }

    /// Cuts `width` off the left.
    pub fn column(&mut self, width: f32) -> Self {
        let column = Self {
            at: self.at,
            size: Vec2::new(width, self.size.y),
        };
        self.at.x += width;
        self.size.x -= width;
        column
    }

    /// Cuts `width` off the right.
    pub fn right(&mut self, width: f32) -> Self {
        self.size.x -= width;
        Self {
            at: self.at + Vec2::new(self.size.x, 0.0),
            size: Vec2::new(width, self.size.y),
        }
    }

    #[must_use]
    pub fn inset(self, by: f32) -> Self {
        Self {
            at: self.at + by,
            size: self.size - 2.0 * by,
        }
    }
}

pub const INK: u32 = 0x1d2428;
pub const PAPER: u32 = 0xf1e9d8;
pub const FADED: u32 = 0xb5ad9b;
pub const BRASS: u32 = 0xe2b04a;
pub const GREEN: u32 = 0x86c06c;
pub const RED: u32 = 0xe9765b;

/// Where text sits in its area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One frame's UI: what is drawn and what the pointer does to it. Laid out in layout pixels of
/// which `scale` frame pixels make one.
pub struct Ui {
    pub items: Vec<Item>,
    pub size: Vec2,
    pub scale: f32,
    pub pointer: Vec2,
    /// The pointer was clicked this frame and nothing has taken the click.
    pub clicked: bool,
    /// The pointer is over a panel, so not over the map.
    pub covered: bool,
}

impl Ui {
    /// A frame of `size` frame pixels.
    #[must_use]
    pub fn new(size: Vec2, scale: f32, pointer: Vec2, clicked: bool) -> Self {
        Self {
            items: Vec::new(),
            size: size / scale,
            scale,
            pointer: pointer / scale,
            clicked,
            covered: false,
        }
    }

    pub fn fill(&mut self, area: Area, radius: f32, color: u32, alpha: f32) {
        self.items.push(Item::Rect {
            position: (area.at * self.scale).round(),
            size: (area.size * self.scale).round(),
            radius: radius * self.scale,
            color: rgb(color).extend(alpha),
        });
    }

    /// A panel that takes the pointer from the map.
    pub fn panel(&mut self, area: Area) {
        self.fill(area, 7.0, INK, 0.97);
        self.covered |= area.contains(self.pointer);
    }

    pub fn text(&mut self, area: Area, text: &str, size: f32, color: u32, align: Align) {
        let pixels = (size * self.scale).round().max(1.0);
        let width = advance(text, pixels);
        let left = area.at.x * self.scale;
        let slack = area.size.x * self.scale - width;
        let x = match align {
            Align::Left => left,
            Align::Center => left + slack / 2.0,
            Align::Right => left + slack,
        };
        let middle = (area.at.y + area.size.y / 2.0) * self.scale;
        let pen = Vec2::new(x, middle + CAP_HEIGHT * pixels / 2.0).round();
        let color = rgb(color).extend(1.0);
        lay(text, pixels, |character, x, _| {
            self.items.push(Item::Glyph {
                pen: pen + Vec2::new(x, 0.0),
                character,
                size: pixels,
                color,
            });
        });
    }

    /// The width of `text` in layout pixels.
    #[must_use]
    pub fn width(&self, text: &str, size: f32) -> f32 {
        advance(text, (size * self.scale).round().max(1.0)) / self.scale
    }

    /// Whether `area` is clicked; it takes the click.
    pub fn take(&mut self, area: Area) -> bool {
        let inside = area.contains(self.pointer);
        self.covered |= inside;
        let taken = inside && self.clicked;
        self.clicked &= !taken;
        taken
    }

    /// A button; `on` marks the chosen one of several. True when clicked.
    pub fn button(&mut self, area: Area, label: &str, on: bool) -> bool {
        let hot = area.contains(self.pointer);
        let (back, ink) = match (on, hot) {
            (true, _) => (BRASS, INK),
            (false, true) => (0x55636a, PAPER),
            (false, false) => (0x3a464c, PAPER),
        };
        self.fill(area, 5.0, back, 1.0);
        self.text(area, label, 15.0, ink, Align::Center);
        self.take(area)
    }

    /// A button that cannot be used now.
    pub fn disabled(&mut self, area: Area, label: &str) {
        self.fill(area, 5.0, 0x2b3439, 1.0);
        self.text(area, label, 15.0, 0x7d7a70, Align::Center);
        self.covered |= area.contains(self.pointer);
    }

    /// A bar filled to `share`.
    pub fn bar(&mut self, area: Area, share: f32, color: u32) {
        let radius = area.size.y / 2.0;
        self.fill(area, radius, 0x0f1416, 1.0);
        let mut filled = area;
        filled.size.x *= share.clamp(0.0, 1.0);
        if filled.size.x > area.size.y {
            self.fill(filled, radius, color, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_reaches_one_button() {
        let area = Area::new(10.0, 10.0, 100.0, 30.0);
        let mut ui = Ui::new(Vec2::splat(400.0), 2.0, Vec2::new(60.0, 40.0), true);
        assert!(ui.button(area, "Go", false));
        assert!(!ui.button(area, "Under", false));
        assert!(ui.covered);
    }

    #[test]
    fn text_is_as_wide_as_its_glyphs() {
        let width = advance("STATION", 20.0);
        assert!((3.0 * 20.0..7.0 * 20.0).contains(&width), "{width}");
        assert!((advance("STATION", 40.0) - 2.0 * width).abs() < 0.5);
    }
}
