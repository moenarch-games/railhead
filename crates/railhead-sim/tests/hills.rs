//! The question the land asks: the range on every map, the surveyor's ways past a hill, and a climb
//! that gets a tunnel once there are trains to pay for it.
mod common;

use common::*;
use glam::DVec2;
use railhead_sim::autoplay::{Style, add_train};
use railhead_sim::cargo::{Cargo, Wagon};
use railhead_sim::command::{Anchor, Command, Course};
use railhead_sim::crossing::Crossing;
use railhead_sim::hills;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::surveyor::End;
use railhead_sim::terrain::Terrain;
use railhead_sim::track::StationId;
use railhead_sim::train::{Engine, hauls, length_of, mass_of};
use railhead_sim::tunnel::Through;
use railhead_sim::world::{MONTH, World};

/// A ridge 34 m high, which a line at 6 % gets over, with its ends 1,400 m to the north and south.
fn ridge() -> Terrain {
    Terrain::from_fn(-100.0, |at| {
        let across = libm::exp(-(at.x / 260.0).powi(2));
        let end = ((at.y.abs() - 900.0) / 500.0).clamp(0.0, 1.0);
        34.0 * across * (1.0 - end * end * (3.0 - 2.0 * end))
    })
}

/// A mine and its works on both sides of the ridge, and a line at 6 % over it.
fn over_the_ridge() -> (Session, [StationId; 2]) {
    let mut session = chain(ridge());
    let west = station(&mut session, -1000.0, 0.0);
    let east = station(&mut session, 1000.0, 0.0);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let mut at = from;
    for x in [-400.0, 0.0, 400.0] {
        let place = DVec2::new(x, 0.0);
        session.apply(open(at, Anchor::Ground(place))).unwrap();
        let node = session.world.network.nearest_node(place, 1.0).unwrap();
        at = Anchor::Node(node);
    }
    session.apply(open(at, to)).unwrap();
    (session, [west, east])
}

fn open(from: Anchor, to: Anchor) -> Command {
    Command::LayTrack {
        from,
        to,
        gradient: 0.06,
        crossing: Crossing::Level,
        double: false,
        course: Course {
            through: Through::Open,
            lift: None,
        },
    }
}

#[test]
fn on_every_map_a_range_parts_a_rich_mine_from_the_places_that_want_its_coal() {
    for seed in 1..9 {
        let world = World::new(seed, Scenario::FIRST_PAYING_LINE);
        let range = world.land.range().expect("every map has a range");
        let is_beyond = |at: DVec2| range.place(at).1 > 0.0;
        let mines = world.sites.iter().filter(|site| is_beyond(site.at));
        let mine = mines
            .clone()
            .find(|site| site.offers(Cargo::Coal))
            .unwrap_or_else(|| panic!("a colliery beyond the range of {seed}"));
        assert!(mine.rich > 1.5, "{seed}: {}", mine.rich);
        let hidden = world
            .sites
            .iter()
            .filter(|site| site.accepts(Cargo::Coal) && !is_beyond(site.at))
            .filter(|site| {
                let hill = hills::between(&world.land, mine.at, site.at);
                hill.height > 20.0
            });
        assert!(hidden.count() > 0, "{seed}");
    }
}

#[test]
fn the_surveyor_knows_a_cheap_way_over_and_a_gentle_way_through() {
    let world = chain(ridge()).world;
    let ends = [End::Site(0), End::Site(1)];
    let way = |style| world.propose(ends[0], ends[1], style);
    let over = way(&Style::OVER).expect("a way over");
    let through = way(&Style::THROUGH).expect("a way through");
    assert!(through.bored > 100.0 && over.bored == 0.0);
    assert!(through.price > over.price);
    assert!(over.course.climb() > 1.5 * through.course.climb());
    assert!(over.steepest > 0.03 && through.steepest <= 0.031);
    let trip = |way: &railhead_sim::surveyor::Proposal| {
        let service = way.service.as_ref().expect("there is ore to carry");
        assert_eq!(service.cargo, Cargo::Ore);
        service.fleet.monthly
    };
    assert!(trip(&through) > trip(&over));

    // What it said is what is built and paid.
    let mut session = chain(ridge());
    let cash = session.world.cash;
    through.lay(&mut session).unwrap();
    assert_eq!(cash - session.world.cash, through.price);
    assert_eq!(session.world.stations.len(), 2);
    let stations: Vec<StationId> = session.world.stations.keys().copied().collect();
    assert!(session.world.course(stations[0], stations[1]).is_some());
}

#[test]
fn a_station_with_no_track_free_gets_another_beside_it() {
    let mut session = chain(ridge());
    let ends = [End::Site(0), End::Site(1)];
    // Every line takes an end of each station's track, so the third finds both taken.
    for laid in 1..=3 {
        let known: Vec<StationId> = session.world.stations.keys().copied().collect();
        let ends = match known.first_chunk() {
            Some(first) => first.map(End::Station),
            None => ends,
        };
        let way = session.world.propose(ends[0], ends[1], &Style::OVER);
        let way = way.unwrap_or_else(|reason| panic!("line {laid}: {reason:?}"));
        assert!(laid < 3 || !way.stations.is_empty());
        session.world.cash += way.price;
        way.lay(&mut session).unwrap();
    }
}

#[test]
fn a_climb_gets_a_tunnel_once_trains_pay_for_it() {
    let (mut session, [west, east]) = over_the_ridge();
    let before = session.world.course(west, east).unwrap();
    // Nobody runs there: it is known what a tunnel would spare, but it saves nothing yet.
    let idle = session.world.better(west, east).map(|way| way.savings);
    assert!(idle.flatten().is_none());
    add_train(
        &mut session,
        Engine::Goods,
        &[Wagon::Hopper; 6],
        &[stop(west), stop(east)],
    )
    .unwrap();
    for _ in 0..16 * MONTH {
        session.world.tick();
    }
    let way = session.world.better(west, east).expect("a better way");
    let savings = way.savings.unwrap();
    assert_eq!(savings.trains, 1);
    assert!(savings.climb > 10.0 && savings.monthly > 0, "{savings:?}");
    assert!(way.bored > 100.0, "{}", way.bored);
    way.lay(&mut session).unwrap();
    let after = session.world.course(west, east).unwrap();
    let spared = before.climb() - after.climb();
    assert!(
        (spared - savings.climb / 2.0).abs() < 1.0,
        "{spared} {savings:?}"
    );

    // The train takes it by itself, and burns less for a load.
    let old = session.world.trains.values().next().unwrap().trip.unwrap();
    for _ in 0..14 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
    }
    let new = session.world.trains.values().next().unwrap().trip.unwrap();
    assert!(new.steam < old.steam * 9 / 10, "{old:?} {new:?}");
}

#[test]
fn a_steep_climb_shortens_trains() {
    for engine in Engine::ALL {
        assert!(hauls(engine, 0.06) < hauls(engine, 0.03));
    }
    assert!(hauls(Engine::Goods, 0.06) > hauls(Engine::Tank, 0.06));
    assert!(hauls(Engine::Tank, 0.06) >= 1);
}

#[test]
fn a_train_is_only_reckoned_for_a_line_it_gets_going_on_again() {
    let (session, [west, east]) = over_the_ridge();
    let course = session.world.course(west, east).unwrap();
    let count = course.hauls(Engine::Tank);
    assert!((1..8).contains(&count), "{count}");
    let steepest = course.steepest(1.0);
    assert!(course.steepest(200.0) < steepest);
    let (_, service) = session.world.line(west, east).unwrap();
    let fleet = service.unwrap().fleet;
    let full = mass_of(fleet.engine, &fleet.wagons, Some(Cargo::Ore));
    assert!(course.is_climbed(fleet.engine, full, length_of(fleet.wagons.len())));
}
