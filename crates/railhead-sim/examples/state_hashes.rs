//! Prints hashes that a native and a `wasm32` build must agree on
//! (`scripts/cross-build-hashes.sh`): a game the scripted player plays, on a seed whose land is
//! the same in both. worldgen's own `sin` makes a few seeds' land differ (worldgen#298).
use railhead_sim::autoplay::Manager;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;

fn main() {
    let ticks = std::env::args()
        .nth(1)
        .map_or(12_000, |ticks| ticks.parse().expect("ticks"));
    let mut session = Session::new(4, Scenario::FIRST_PAYING_LINE);
    println!("land: {:016x}", session.world.land.hash());
    let mut manager = Manager::default();
    for tick in 0..ticks {
        if tick % 200 == 0 {
            manager.manage(&mut session);
            println!("tick {tick}: {:016x}", session.world.hash());
        }
        session.world.tick();
    }
}
