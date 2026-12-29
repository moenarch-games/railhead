//! The window: turns its events into what the game understands and draws every frame.
use std::sync::Arc;

use glam::Vec2;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

use crate::controls::Controls;
use crate::game::{Game, Pointer};
use crate::gpu::Gpu;
use crate::kit::Archives;
use crate::smoke::Smoke;
use crate::sound::Sound;
use crate::store::Options;
use crate::ui::Ui;
use crate::view::{self, View};
use crate::{hud, log};

/// The GPU and the archives of the kits arrive as an event: the browser hands them out asynchronously.
type Ready = Result<(Gpu, Archives), String>;

/// Pixels a pressed pointer may move and still click.
const SLACK: f32 = 5.0;

/// A pressed button: where, and whether it has become a drag.
#[derive(Clone, Copy)]
struct Press {
    button: MouseButton,
    at: Vec2,
    drags: bool,
}

/// The pointer between two frames.
#[derive(Default)]
struct Hand {
    pointer: Pointer,
    press: Option<Press>,
    /// The fingers on the screen.
    fingers: Vec<(u64, Vec2)>,
}

impl Hand {
    fn go(&mut self, to: Vec2) {
        let by = to - self.pointer.at;
        self.pointer.at = to;
        let Some(press) = &mut self.press else { return };
        press.drags |= to.distance(press.at) > SLACK;
        if press.drags {
            match press.button {
                MouseButton::Right => self.pointer.swing += by,
                _ => self.pointer.drag += by,
            }
        }
    }

    fn press(&mut self, button: MouseButton) {
        self.press = Some(Press {
            button,
            at: self.pointer.at,
            drags: false,
        });
    }

    fn release(&mut self, button: MouseButton) {
        if let Some(press) = self.press.take_if(|press| press.button == button)
            && !press.drags
        {
            match button {
                MouseButton::Left => self.pointer.click = true,
                MouseButton::Right => self.pointer.back = true,
                _ => {}
            }
        }
    }

    /// One finger is the left button; two pull the map nearer or push it away.
    fn touch(&mut self, touch: &Touch) {
        let at = Vec2::new(touch.location.x as f32, touch.location.y as f32);
        let spread = |fingers: &[(u64, Vec2)]| match fingers {
            [a, b] => Some(a.1.distance(b.1).max(1.0)),
            _ => None,
        };
        match touch.phase {
            TouchPhase::Started => {
                self.fingers.push((touch.id, at));
                if self.fingers.len() == 1 {
                    self.pointer.at = at;
                    self.press(MouseButton::Left);
                } else {
                    self.press = None;
                }
            }
            TouchPhase::Moved => {
                let before = spread(&self.fingers);
                for finger in &mut self.fingers {
                    if finger.0 == touch.id {
                        finger.1 = at;
                    }
                }
                if let (Some(before), Some(after)) = (before, spread(&self.fingers)) {
                    self.pointer.wheel += (after / before).ln() / 0.16;
                } else if self.fingers.len() == 1 {
                    self.go(at);
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.fingers.retain(|finger| finger.0 != touch.id);
                self.release(MouseButton::Left);
            }
        }
    }

    /// What happened since the last frame.
    fn take(&mut self) -> Pointer {
        let taken = self.pointer;
        self.pointer = Pointer {
            at: taken.at,
            ..Pointer::default()
        };
        taken
    }
}

struct App {
    proxy: EventLoopProxy<Ready>,
    window: Option<Arc<Window>>,
    gpu: Option<(Gpu, View, Smoke)>,
    game: Game,
    controls: Controls,
    options: Options,
    sound: Sound,
    hand: Hand,
    begun: Instant,
    last: Instant,
}

/// Opens the window and plays until it closes. `seed` is the first map shown.
///
/// # Errors
///
/// If there is no display.
pub fn run(seed: Option<u64>) -> Result<(), String> {
    let events = EventLoop::<Ready>::with_user_event()
        .build()
        .map_err(|error| error.to_string())?;
    let options = Options::load();
    let mut sound = Sound::new();
    sound.set_volume(options.volume());
    let now = Instant::now();
    let app = App {
        proxy: events.create_proxy(),
        window: None,
        gpu: None,
        game: Game::new(seed.unwrap_or(4)),
        controls: Controls::default(),
        options,
        sound,
        hand: Hand::default(),
        begun: now,
        last: now,
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = app;
        events.run_app(&mut app).map_err(|error| error.to_string())
    }
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        events.spawn_app(app);
        Ok(())
    }
}

/// Frame pixels per layout pixel: the display's, less where the window is small.
pub fn scale_of(size: Vec2, display: f32) -> f32 {
    display.min(size.x / 1_080.0).min(size.y / 600.0).max(0.4)
}

impl App {
    fn frame(&mut self) {
        let Some((gpu, view, smoke)) = &mut self.gpu else {
            return;
        };
        let now = Instant::now();
        // A hidden tab comes back after minutes; the game does not make up for them.
        let seconds = (now - self.last).as_secs_f64().min(0.1);
        self.last = now;
        let clock = (now - self.begun).as_secs_f64();

        let (width, height) = gpu.size();
        let size = Vec2::new(width as f32, height as f32);
        let display = self
            .window
            .as_ref()
            .map_or(1.0, |window| window.scale_factor());
        let pointer = self.hand.take();
        let scale = scale_of(size, display as f32);
        let mut ui = Ui::new(size, scale, pointer.at, pointer.click);
        self.game.keys(&self.controls, seconds);
        self.controls.next_frame();
        let volume = self.options.volume();
        hud::draw(&mut ui, &mut self.game, &self.controls, &mut self.options);
        if volume != self.options.volume() {
            self.sound.set_volume(self.options.volume());
        }
        let pointer = Pointer {
            click: ui.clicked,
            ..pointer
        };
        self.game.point(&pointer, size, ui.covered);
        let passed = self.game.pass(seconds);
        self.game
            .camera
            .settle(&self.game.session.world.land, seconds);
        for sound in self.game.sounds.drain(..) {
            self.sound.play(sound, clock);
        }
        self.sound.pump();

        let sim = &self.game.session.world;
        if std::mem::take(&mut self.game.replaced) {
            view.replace(&mut gpu.world, sim);
        }
        let (ahead, eye) = (self.game.ahead(), self.game.camera.eye());
        view.update(&mut gpu.world, sim, ahead, passed as f32, eye);
        smoke.blow(gpu, view.breaths(), passed as f32);
        view.mark(&mut gpu.world, &self.game.marks());
        let land = &self.game.session.world.land;
        view.plan(&mut gpu.world, self.game.planned(), land);
        let mut scene = view::scene(&self.game.camera, self.options.shadows());
        scene.time = clock as f32;
        if let Err(error) = gpu.render(&mut scene, &ui.items) {
            crate::fail(&error);
            self.gpu = None;
        }
    }
}

impl ApplicationHandler<Ready> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let attributes = Window::default_attributes()
            .with_title("Railhead")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 760.0));
        #[cfg(target_arch = "wasm32")]
        let attributes = {
            use winit::platform::web::WindowAttributesExtWebSys;
            // The page's style fits the canvas to the page.
            Window::default_attributes().with_append(true)
        };
        let window = match events.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                crate::fail(&format!("no window: {error}"));
                events.exit();
                return;
            }
        };
        self.window = Some(window.clone());
        let proxy = self.proxy.clone();
        let create = async move {
            let ready = async {
                #[cfg(target_arch = "wasm32")]
                let kits = crate::web::fetch_kits().await?;
                #[cfg(not(target_arch = "wasm32"))]
                let kits = Archives::read()?;
                Ok((Gpu::new(window).await?, kits))
            };
            // The loop is gone only when the game is.
            let _ = proxy.send_event(ready.await);
        };
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(create);
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(create);
    }

    fn user_event(&mut self, events: &ActiveEventLoop, ready: Ready) {
        let drawn = ready.and_then(|(mut gpu, kits)| {
            let view = View::new(
                &mut gpu.world,
                &self.game.session.world,
                &kits,
                gpu.is_plain,
            )?;
            let smoke = Smoke::new(&mut gpu);
            Ok((gpu, view, smoke))
        });
        match drawn {
            Ok((mut gpu, view, smoke)) => {
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    gpu.resize(size.width, size.height);
                }
                self.gpu = Some((gpu, view, smoke));
                self.last = Instant::now();
                #[cfg(target_arch = "wasm32")]
                crate::web::show_ready();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Err(error) => {
                crate::fail(&error);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(size) => {
                if let Some((gpu, ..)) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => {
                self.controls.release();
                self.hand.press = None;
                self.hand.fingers.clear();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.hand
                    .go(Vec2::new(position.x as f32, position.y as f32));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.sound.unlock();
                match state {
                    ElementState::Pressed => self.hand.press(button),
                    ElementState::Released => self.hand.release(button),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.hand.pointer.wheel += match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 100.0,
                };
            }
            WindowEvent::Touch(touch) => {
                self.sound.unlock();
                self.hand.touch(&touch);
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let clock = self.begun.elapsed().as_secs_f64();
                    let down = event.state == ElementState::Pressed;
                    self.controls.key(code, down, clock);
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                if self.gpu.is_some()
                    && let Some(window) = &self.window
                {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.game.save();
        log("the game is saved");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_a_click_or_a_drag() {
        let mut hand = Hand::default();
        hand.go(Vec2::new(100.0, 100.0));
        hand.press(MouseButton::Left);
        hand.go(Vec2::new(102.0, 101.0));
        hand.release(MouseButton::Left);
        let taken = hand.take();
        assert!(taken.click && taken.drag == Vec2::ZERO);

        hand.press(MouseButton::Left);
        hand.go(Vec2::new(140.0, 101.0));
        hand.release(MouseButton::Left);
        let taken = hand.take();
        assert!(!taken.click && taken.drag.x > 30.0);
        assert!(!hand.take().click);
    }
}
