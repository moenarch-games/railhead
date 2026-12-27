//! Prints hashes that a native and a `wasm32` build must agree on
//! (`scripts/cross-build-hashes.sh`): a game the scripted player plays, on a seed whose land is
//! the same in both, and a busy main line. worldgen's own `sin` makes a few seeds' land differ (worldgen#298).
use glam::DVec2;
use railhead_sim::autoplay::{Manager, add_train, double_line};
use railhead_sim::cargo::Wagon;
use railhead_sim::command::{Anchor, Command, Course, StationSite};
use railhead_sim::crossing::Crossing;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::POUND;
use railhead_sim::terrain::Terrain;
use railhead_sim::train::{Engine, Stop};
use railhead_sim::tunnel::Through;
use railhead_sim::world::World;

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
    let mut session = main_line();
    for tick in 0..ticks / 2 {
        if tick % 200 == 0 {
            println!("main line, tick {tick}: {:016x}", session.world.hash());
        }
        session.world.tick();
    }
}

/// Six trains on a doubled and signalled line with another over it and one across it, and a tunnel
/// beside them.
fn main_line() -> Session {
    let land = Terrain::from_fn(-100.0, |at| {
        let off = (at - DVec2::new(350.0, -1300.0)).length() / 160.0;
        (at.x / 300.0).abs().min(4.0) + at.y / 400.0 + 45.0 * libm::exp(-off * off)
    });
    let rich = Scenario {
        cash: 10_000_000 * POUND,
        ..Scenario::FIRST_PAYING_LINE
    };
    let mut session = Session::of(World::with(1, rich, land, Vec::new()));
    let mut give = |command: Command| session.apply(command).expect("it can be built");
    let ground = |x: f64, y: f64| Anchor::Ground(DVec2::new(x, y));
    let lay = |from: Anchor, to: Anchor, crossing: Crossing| Command::LayTrack {
        from,
        to,
        gradient: 0.03,
        crossing,
        double: false,
        course: Course::default(),
    };
    for (x, y) in [(-1200.0, 0.0), (1200.0, 120.0)] {
        give(Command::BuildStation(StationSite::Ground {
            at: DVec2::new(x, y),
            heading: 0.0,
        }));
    }
    let end = |session: &Session, station: usize, end: usize| {
        let world = &session.world;
        let station = world.stations.values().nth(station).expect("it was built");
        Anchor::Node(world.network.segments[&station.platforms[0].segment].nodes[end])
    };
    let from = end(&session, 0, 1);
    let first = lay(from, ground(0.0, 60.0), Crossing::Level);
    session.apply(first).expect("the first half");
    let joint = session
        .world
        .network
        .nearest_node(DVec2::new(0.0, 60.0), 1.0);
    let joint = Anchor::Node(joint.expect("the end of the first half"));
    let last = lay(joint, end(&session, 1, 0), Crossing::Level);
    session.apply(last).expect("the second half");
    let on_line = [-500.0, 500.0].map(|x| {
        let network = &session.world.network;
        let near = network.nearest(DVec2::new(x, 60.0), 200.0);
        let spot = near.expect("the line is near");
        network.segments[&spot.segment].path.at(spot.along).0
    });
    double_line(&mut session, &on_line).expect("the line is doubled");
    for (at, crossing) in on_line.into_iter().zip([Crossing::Over, Crossing::Level]) {
        let line = lay(
            ground(at.x, at.y - 450.0),
            ground(at.x + 60.0, at.y + 450.0),
            crossing,
        );
        session.apply(line).expect("the crossing");
    }
    let through = Command::LayTrack {
        from: ground(0.0, -1100.0),
        to: ground(700.0, -1500.0),
        gradient: 0.03,
        crossing: Crossing::Level,
        double: false,
        course: Course {
            through: Through::Tunnel,
            lift: Some(-9.0),
        },
    };
    session.apply(through).expect("the tunnel");
    let stations: Vec<_> = session.world.stations.keys().copied().collect();
    let stops: Vec<Stop> = stations
        .into_iter()
        .map(|station| Stop {
            station,
            full_load: false,
        })
        .collect();
    let back = [stops[1], stops[0]];
    for _ in 0..3 {
        for stops in [&stops[..], &back] {
            let _ = add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], stops);
        }
        for _ in 0..900 {
            session.world.tick();
        }
    }
    session
}
