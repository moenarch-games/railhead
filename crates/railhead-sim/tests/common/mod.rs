//! What the scripted sessions share: small worlds, and what must hold in all of them.
#![allow(dead_code)]

use glam::DVec2;
use railhead_sim::cargo::PerCargo;
use railhead_sim::charter::Charter;
use railhead_sim::command::{Anchor, Command, Course, StationSite};
use railhead_sim::crossing::Crossing;
use railhead_sim::places::{Site, SiteKind};
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::service::Service;
use railhead_sim::survey::POUND;
use railhead_sim::terrain::Terrain;
use railhead_sim::track::StationId;
use railhead_sim::train::Stop;
use railhead_sim::world::World;

pub const RICH: Scenario = Scenario {
    cash: 10_000_000 * POUND,
    charter: Charter::Dividend { profit: i64::MAX },
    years: 1000,
};

pub fn site(kind: SiteKind, x: f64, y: f64) -> Site {
    Site {
        kind,
        name: format!("{kind:?}"),
        at: DVec2::new(x, y),
        facing: DVec2::X,
        people: 0,
        rich: 1.0,
        service: Service::default(),
        houses: Vec::new(),
        made: PerCargo::default(),
        stock: PerCargo::default(),
    }
}

/// A mine in the west and works in the east of the given land.
pub fn chain(land: Terrain) -> Session {
    let sites = vec![
        site(SiteKind::Mine, -1000.0, 90.0),
        site(SiteKind::Works, 1000.0, 90.0),
    ];
    Session::of(World::with(1, RICH, land, sites))
}

pub fn level() -> Terrain {
    Terrain::from_fn(-100.0, |_| 0.0)
}

/// Level ground cut by a river 120 m wide in the middle, too long a way round.
pub fn river() -> Terrain {
    Terrain::from_fn(0.0, |at| if at.x.abs() < 60.0 { -5.0 } else { 6.0 })
}

pub fn station(session: &mut Session, x: f64, y: f64) -> StationId {
    let site = StationSite::Ground {
        at: DVec2::new(x, y),
        heading: 0.0,
    };
    session.apply(Command::BuildStation(site)).unwrap();
    *session.world.stations.last_key_value().unwrap().0
}

pub fn end(session: &World, station: StationId, end: usize) -> Anchor {
    Anchor::Node(
        session.network.segments[&session.stations[&station].platforms[0].segment].nodes[end],
    )
}

pub fn stop(station: StationId) -> Stop {
    Stop {
        station,
        full_load: false,
    }
}

pub fn earned(world: &World) -> i64 {
    world.trains.values().map(|train| train.total.earned).sum()
}

/// No two trains on one stretch, and none on track it does not hold.
pub fn check_blocks(world: &World) {
    let mut taken = std::collections::BTreeMap::new();
    for (id, train) in &world.trains {
        for leg in &train.trail {
            assert_eq!(world.network.segments[&leg.segment].holder, Some(*id));
            assert_eq!(
                taken.insert(leg.segment, *id),
                None,
                "two trains on {leg:?}"
            );
        }
        assert!(train.front <= train.trail_length(&world.network) + 1e-6);
        assert!(
            train.front - train.length() >= -1e-6,
            "{}",
            train.front - train.length()
        );
    }
}

pub fn lay(from: Anchor, to: Anchor, gradient: f64) -> Command {
    Command::LayTrack {
        from,
        to,
        gradient,
        crossing: Crossing::Level,
        double: false,
        course: Course::default(),
    }
}

/// Stations at both sites and a straight line between them, joined in the middle.
pub fn straight_line(session: &mut Session) -> [StationId; 2] {
    line_joined_at(session, 0.0)
}

pub fn line_joined_at(session: &mut Session, joint: f64) -> [StationId; 2] {
    let west = station(session, -1000.0, 0.0);
    let east = station(session, 1000.0, 0.0);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let middle = Anchor::Ground(DVec2::new(joint, 0.0));
    session.apply(lay(from, middle, 0.03)).unwrap();
    let laid = session
        .world
        .network
        .segments
        .last_key_value()
        .unwrap()
        .1
        .nodes[1];
    session.apply(lay(Anchor::Node(laid), to, 0.03)).unwrap();
    [west, east]
}

/// Stations in the west and the east at `y` and a line between them on level ground.
pub fn line_at(session: &mut Session, y: f64) -> [StationId; 2] {
    let west = station(session, -1000.0, y);
    let east = station(session, 1000.0, y);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let middle = DVec2::new(0.0, y);
    for (from, to) in [(from, Anchor::Ground(middle)), (to, Anchor::Ground(middle))] {
        let to = session
            .world
            .network
            .nearest_node(middle, 1.0)
            .map_or(to, Anchor::Node);
        let gradient = 0.03;
        session.apply(lay(from, to, gradient)).unwrap();
    }
    [west, east]
}

pub fn replayed(session: &Session, mut again: Session) -> World {
    let record = session.record();
    for (tick, command) in record.commands {
        while again.world.tick < tick {
            again.world.tick();
        }
        again.apply(command).unwrap();
    }
    while again.world.tick < record.ticks {
        again.world.tick();
    }
    again.world
}
