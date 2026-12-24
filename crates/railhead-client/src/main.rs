//! The native client: `cargo run -p railhead-client --release`.

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    railhead_client::run();
}
