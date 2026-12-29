//! Railhead's client, native and in the browser.
//!
//! `game` is the game as the player holds it, `hud` its panels, `view` its picture; `app` joins
//! them to a window and `stage` to image files.
mod bridges;
mod camera;
mod charter;
mod controls;
mod country;
mod farmland;
mod fires;
mod folk;
mod game;
mod gpu;
mod ground;
mod hud;
mod kit;
mod life;
mod models;
mod quay;
mod running;
mod smoke;
mod sound;
mod stand;
mod store;
mod surveyor;
mod traffic;
mod tunnels;
mod ui;
mod view;

mod app;
#[cfg(not(target_arch = "wasm32"))]
mod stage;

/// A seed nobody chose.
fn any_seed() -> u64 {
    let now = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH);
    now.map_or(1, |now| 1 + now.as_millis() as u64 % 9_999)
}

fn log(message: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::warn_1(&message.into());
}

/// Tells the player why the game cannot run.
fn fail(message: &str) {
    log(message);
    #[cfg(target_arch = "wasm32")]
    web::show_failure(message);
}

#[cfg(not(target_arch = "wasm32"))]
const USAGE: &str = "railhead-client [--seed N]
railhead-client --screenshot DIRECTORY [--seed N] [--size WIDTHxHEIGHT] [--only NAME,…]
railhead-client --frames N [--months N] [--seed N] [--size WIDTHxHEIGHT]

Without a window, WGPU_FORCE_FALLBACK_ADAPTER=1 draws on the CPU.";

/// Runs the native client.
#[cfg(not(target_arch = "wasm32"))]
pub fn run() {
    let mut args = std::env::args().skip(1);
    let mut seed = None;
    let mut size = (1280, 720);
    let mut pictures = None;
    let mut only = None;
    let mut frames = None;
    let mut months = 6;
    while let Some(arg) = args.next() {
        let value = args.next();
        let number = value.as_deref().and_then(|value| value.parse().ok());
        let understood = match arg.as_str() {
            "--seed" => {
                seed = number;
                seed.is_some()
            }
            "--frames" => {
                frames = number;
                frames.is_some()
            }
            "--months" => {
                months = number.unwrap_or(months);
                number.is_some()
            }
            "--size" => {
                let parsed = value.as_deref().and_then(|value| {
                    let (width, height) = value.split_once('x')?;
                    Some((width.parse().ok()?, height.parse().ok()?))
                });
                size = parsed.unwrap_or(size);
                parsed.is_some()
            }
            "--screenshot" => {
                pictures = value.map(std::path::PathBuf::from);
                pictures.is_some()
            }
            "--only" => {
                only = value;
                only.is_some()
            }
            _ => false,
        };
        if !understood {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    let done = match (pictures, frames) {
        (Some(directory), _) => {
            // A map whose land is the same in the browser (worldgen#298), where every click of
            // `check-web.mjs` finds its place.
            stage::pictures(&directory, seed.unwrap_or(10), size, only.as_deref())
        }
        (None, Some(frames)) => stage::frames(frames, months, seed.unwrap_or(9), size),
        (None, None) => app::run(seed),
    };
    if let Err(error) = done {
        fail(&error);
        std::process::exit(1);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    use crate::kit::{self, Archives};

    #[wasm_bindgen(start)]
    pub fn start() {
        std::panic::set_hook(Box::new(|info| {
            console_error_panic_hook::hook(info);
            show_failure(&info.to_string());
        }));
        let seed = query("seed").and_then(|seed| seed.parse().ok());
        if let Err(error) = super::app::run(seed) {
            super::fail(&error);
        }
    }

    /// The value of `name` in the page's address.
    pub fn query(name: &str) -> Option<String> {
        let search = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&search)
            .ok()?
            .get(name)
    }

    /// The archives of the kits, which the page has beside the program.
    pub async fn fetch_kits() -> Result<Archives, String> {
        Ok(Archives {
            railway: fetch(kit::RAILWAY).await?,
            country: fetch(kit::COUNTRY).await?,
            people: fetch(kit::PEOPLE).await?,
        })
    }

    async fn fetch(name: &str) -> Result<Vec<u8>, String> {
        let failed = |error: JsValue| format!("the models did not arrive: {error:?}");
        let window = web_sys::window().ok_or("no window")?;
        let response = JsFuture::from(window.fetch_with_str(&format!("./{name}")));
        let response: web_sys::Response = response.await.map_err(failed)?.unchecked_into();
        if !response.ok() {
            return Err(format!("the models did not arrive: {}", response.status()));
        }
        let bytes = JsFuture::from(response.array_buffer().map_err(failed)?);
        Ok(js_sys::Uint8Array::new(&bytes.await.map_err(failed)?).to_vec())
    }

    /// Writes into the page's `#failure`.
    pub fn show_failure(message: &str) {
        let document = web_sys::window().and_then(|window| window.document());
        if let Some(place) = document.and_then(|document| document.get_element_by_id("failure")) {
            place.set_text_content(Some(message));
        }
    }

    /// Marks the page once the game draws.
    pub fn show_ready() {
        let document = web_sys::window().and_then(|window| window.document());
        if let Some(body) = document.and_then(|document| document.body()) {
            let _ = body.set_attribute("data-ready", "true");
        }
    }
}
