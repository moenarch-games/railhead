//! Window, offscreen and WebGL 2 rendering through render-engine.
use std::sync::Arc;

use glam::{Mat4, Vec2};
use render_engine::cloud_shadows::CloudShadows;
use render_engine::material::TextureData;
use render_engine::particles::{Emitter, ParticleTexture, TextureMapping};
use render_engine::renderer::{Msaa, Renderer, ViewSettings, Viewport};
use render_engine::scene::Scene;
use render_engine::wgpu;
use render_engine::wind::Wind;
use render_engine::world::{EmitterId, TextureId, World};
use winit::window::Window;

use crate::ui::{Atlas, Item};

#[cfg(target_arch = "wasm32")]
pub(crate) mod webgl;

/// Where frames go.
enum Target {
    /// A window's surface, presented each frame.
    Surface {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    /// A texture that [`Gpu::read_frame`] reads back.
    #[cfg(not(target_arch = "wasm32"))]
    Offscreen(wgpu::Texture),
}

struct Device {
    ui: Atlas,
    target: Target,
    /// The sRGB view of the target the renderer writes (WebGPU canvases are not sRGB).
    view_format: wgpu::TextureFormat,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    viewport: Viewport,
}

enum Output {
    Device(Box<Device>),
    /// The page draws a mirror of the world with Three.js.
    #[cfg(target_arch = "wasm32")]
    WebGl,
}

/// Where the wind blows to over the whole map, a unit long: the trees, the clouds and the smoke go with it.
pub const WIND: Vec2 = Vec2::new(0.92, 0.39);

pub struct Gpu {
    output: Output,
    pub world: World,
    /// Whether there is no graphics card, so that the land has to be drawn with less.
    pub is_plain: bool,
    emitters: Vec<EmitterId>,
    /// What every effect is cut out by.
    puff: Option<TextureId>,
    size: (u32, u32),
}

/// Wind in the trees and the shadows of a few clouds that go over the land.
fn settings() -> ViewSettings {
    ViewSettings {
        wind: Some(Wind {
            direction: WIND,
            strength: 0.4,
            gust_spacing: 60.0,
            ..Wind::default()
        }),
        grass: None,
        cloud_shadows: Some(CloudShadows {
            height: 1_500.0,
            scale: 900.0,
            coverage: 0.4,
            softness: 0.45,
            shade: 0.34,
            velocity: WIND * 11.0,
        }),
        deband_dither: true,
        ..ViewSettings::default()
    }
}

async fn device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), String> {
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("railhead"),
            // Unclipped sun-shadow depth where the adapter has it.
            required_features: adapter.features() & wgpu::Features::DEPTH_CLIP_CONTROL,
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        })
        .await
        .map_err(|error| format!("no GPU device: {error}"))
}

/// Whether the page has `navigator.gpu`.
#[cfg(target_arch = "wasm32")]
fn has_webgpu() -> bool {
    web_sys::window().is_some_and(|window| {
        js_sys::Reflect::get(&window.navigator(), &"gpu".into())
            .is_ok_and(|gpu| !gpu.is_undefined() && !gpu.is_null())
    })
}

impl Gpu {
    /// Draws into `window`.
    ///
    /// # Errors
    ///
    /// If neither WebGPU (or a native graphics API) nor WebGL 2 is there.
    pub async fn new(window: Arc<Window>) -> Result<Self, String> {
        #[cfg(target_arch = "wasm32")]
        if !has_webgpu() || crate::web::query("renderer").as_deref() == Some("webgl2") {
            return Self::webgl(&window).await;
        }
        #[cfg(target_arch = "wasm32")]
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        #[cfg(not(target_arch = "wasm32"))]
        let instance = wgpu::Instance::default();
        // A canvas cannot switch context types: ask for the device before creating a surface.
        let request = async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                })
                .await
                .map_err(|error| format!("no GPU adapter: {error}"))?;
            let (device, queue) = device(&adapter).await?;
            Ok::<_, String>((adapter, device, queue))
        }
        .await;
        #[cfg(target_arch = "wasm32")]
        if let Err(error) = &request {
            crate::log(&format!("WebGPU unavailable ({error}), trying WebGL 2"));
            return Self::webgl(&window).await;
        }
        let (adapter, device, queue) = request?;
        let surface = instance
            .create_surface(window.clone())
            .map_err(|error| format!("no GPU surface: {error}"))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the surface has no format the adapter supports")?;
        let formats = surface.get_capabilities(&adapter).formats;
        if let Some(srgb) = formats.into_iter().find(wgpu::TextureFormat::is_srgb) {
            config.format = srgb;
        }
        let view_format = config.format.add_srgb_suffix();
        if view_format != config.format {
            config.view_formats = vec![view_format];
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let size = (config.width, config.height);
        let target = Target::Surface { surface, config };
        Ok(Self::on(device, queue, target, view_format, size))
    }

    /// An image of `size` pixels. `WGPU_FORCE_FALLBACK_ADAPTER=1` picks the software renderer.
    ///
    /// # Errors
    ///
    /// If there is no adapter.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn offscreen(size: (u32, u32)) -> Result<Self, String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let force_fallback_adapter = std::env::var("WGPU_FORCE_FALLBACK_ADAPTER")
            .is_ok_and(|v| !(v.is_empty() || v == "0" || v == "false"));
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter,
            ..Default::default()
        }))
        .map_err(|error| format!("no GPU adapter: {error}"))?;
        let info = adapter.get_info();
        crate::log(&format!("drawing on {} ({:?})", info.name, info.backend));
        let (device, queue) = pollster::block_on(device(&adapter))?;
        let view_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen frame"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: view_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = Target::Offscreen(texture);
        Ok(Self::on(device, queue, target, view_format, size))
    }

    fn on(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target: Target,
        view_format: wgpu::TextureFormat,
        size: (u32, u32),
    ) -> Self {
        let renderer = Renderer::new(&device, &queue, view_format);
        let mut world = World::new(&renderer);
        let mut viewport = Viewport::new(&renderer, size.0, size.1);
        viewport.set_msaa(&renderer, Msaa::Sample4);
        viewport.set_view_settings(&settings());
        Self {
            output: Output::Device(Box::new(Device {
                ui: Atlas::new(&mut world),
                target,
                view_format,
                device,
                queue,
                renderer,
                viewport,
            })),
            world,
            is_plain: false,
            emitters: Vec::new(),
            puff: None,
            size,
        }
    }

    #[cfg(target_arch = "wasm32")]
    async fn webgl(window: &Window) -> Result<Self, String> {
        use winit::platform::web::WindowExtWebSys;
        let canvas = window.canvas().ok_or("the page has no canvas")?;
        let start = webgl::start(canvas.into());
        let is_plain = start.await.map_err(webgl::error)?.is_truthy();
        let size = window.inner_size();
        Ok(Self {
            output: Output::WebGl,
            is_plain,
            world: {
                let mut world = World::mirrored();
                // A whole map of trees is fewer draws in larger squares.
                world.set_mirror_cell(512.0);
                world
            },
            emitters: Vec::new(),
            puff: None,
            size: (size.width.max(1), size.height.max(1)),
        })
    }

    /// The frame's width and height in pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Fits the window's surface; an offscreen image keeps its size.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        match &mut self.output {
            Output::Device(gpu) => {
                #[cfg_attr(target_arch = "wasm32", allow(irrefutable_let_patterns))]
                let Target::Surface { surface, config } = &mut gpu.target else {
                    return;
                };
                let limit = gpu.device.limits().max_texture_dimension_2d;
                self.size = (width.min(limit), height.min(limit));
                (config.width, config.height) = self.size;
                surface.configure(&gpu.device, config);
                gpu.viewport.resize(&gpu.renderer, self.size.0, self.size.1);
            }
            #[cfg(target_arch = "wasm32")]
            Output::WebGl => self.size = (width, height),
        }
    }

    /// Adds an effect of particles that only [`Self::burst`] starts, cut out by `picture`, the same for
    /// all of them. Its number is for that.
    pub fn add_emitter(&mut self, emitter: &Emitter, picture: &TextureData) -> usize {
        #[cfg(target_arch = "wasm32")]
        if matches!(self.output, Output::WebGl) {
            return webgl::add(emitter, picture) as usize;
        }
        let texture = *self
            .puff
            .get_or_insert_with(|| self.world.add_texture(picture));
        self.emitters.push(self.world.add_emitter(&Emitter {
            texture: Some(ParticleTexture {
                texture,
                mapping: TextureMapping::Modulate,
                flipbook: None,
            }),
            ..emitter.clone()
        }));
        self.emitters.len() - 1
    }

    /// `count` particles of an effect at `place` in the next [`Self::step`].
    pub fn burst(&mut self, emitter: usize, count: u32, place: Mat4) {
        #[cfg(target_arch = "wasm32")]
        if matches!(self.output, Output::WebGl) {
            webgl::burst(emitter as u32, count, &place.to_cols_array());
            return;
        }
        self.world.burst(self.emitters[emitter], count, place);
    }

    /// Lets the particles move for `seconds`.
    pub fn step(&mut self, seconds: f32) {
        // A long step would let a puff of smoke jump past what it was meant to look like on its way.
        const LONGEST: f32 = 0.1;
        let steps = (seconds / LONGEST).ceil().min(8.0);
        for _ in 0..steps as u32 {
            match &mut self.output {
                Output::Device(gpu) => {
                    let mut encoder = gpu.device.create_command_encoder(&Default::default());
                    self.world
                        .step_particles(&mut encoder, seconds / steps, None);
                    gpu.queue.submit([encoder.finish()]);
                }
                #[cfg(target_arch = "wasm32")]
                Output::WebGl => webgl::step(seconds / steps),
            }
        }
    }

    /// Draws `scene` and `ui` over it.
    ///
    /// # Errors
    ///
    /// If the surface is lost or the page's renderer fails.
    pub fn render(&mut self, scene: &mut Scene, ui: &[Item]) -> Result<(), String> {
        match &mut self.output {
            Output::Device(gpu) => gpu.render(&mut self.world, scene, ui),
            #[cfg(target_arch = "wasm32")]
            Output::WebGl => {
                let settings = if self.is_plain {
                    ViewSettings::default()
                } else {
                    settings()
                };
                webgl::render(&mut self.world, &settings, scene, ui, self.size)
            }
        }
    }

    /// The last offscreen frame as tightly packed sRGB RGBA8 rows.
    ///
    /// # Errors
    ///
    /// If this draws into a window or the read-back fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_frame(&self) -> Result<Vec<u8>, String> {
        let Output::Device(gpu) = &self.output;
        let Target::Offscreen(texture) = &gpu.target else {
            return Err("only an offscreen frame can be read back".into());
        };
        let (width, height) = (texture.width(), texture.height());
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame read-back"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| format!("frame read-back failed: {error}"))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| format!("frame read-back failed: {error:?}"))?;
        let rows = mapped.chunks(row as usize);
        Ok(rows
            .flat_map(|line| line[..(width * 4) as usize].iter().copied())
            .collect())
    }
}

impl Device {
    fn render(&mut self, world: &mut World, scene: &mut Scene, ui: &[Item]) -> Result<(), String> {
        scene.overlay = self.ui.quads(world, ui);
        let view_of = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.view_format),
                ..Default::default()
            })
        };
        let (view, frame) = match &self.target {
            Target::Surface { surface, config } => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    (view_of(&frame.texture), Some(frame))
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    surface.configure(&self.device, config);
                    return Ok(());
                }
                wgpu::CurrentSurfaceTexture::Lost => return Err("GPU surface lost".into()),
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err("GPU surface validation failed".into());
                }
            },
            #[cfg(not(target_arch = "wasm32"))]
            Target::Offscreen(texture) => (view_of(texture), None),
        };
        self.renderer.prepare(&mut self.viewport, world, scene, &[]);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.renderer
            .encode(&mut encoder, &self.viewport, world, &view, None);
        self.queue.submit([encoder.finish()]);
        match frame {
            Some(frame) => self.queue.present(frame),
            // Nothing presents an offscreen frame, so wait for it as presenting would.
            None => {
                self.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .map_err(|error| format!("GPU frame failed: {error}"))?;
            }
        }
        Ok(())
    }
}
