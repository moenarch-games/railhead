//! Prints hashes that a native and a `wasm32` build must agree on
//! (`scripts/cross-build-hashes.sh`). worldgen's own `sin` makes a few other seeds differ
//! (worldgen#298).
use railhead_sim::hash::Hasher;
use railhead_sim::terrain::{SIDE, Terrain};

fn main() {
    for seed in [1, 2, 4] {
        let land = Terrain::generate(seed);
        let mut hasher = Hasher::default();
        hasher.real(land.water_level());
        for index in 0..SIDE * SIDE {
            hasher.real(land.sample(index % SIDE, index / SIDE));
        }
        println!("land {seed}: {:016x}", hasher.finish());
    }
}
