//! Tunnels and cuttings: planned, priced, refused, built, run through, doubled, signalled, crossed
//! over and replayed, and what a line through a hill is worth beside one round it.
mod common;

use common::*;
use glam::DVec2;
use railhead_sim::autoplay::add_train;
use railhead_sim::cargo::Wagon;
use railhead_sim::command::{Anchor, Command, Course, StationSite};
use railhead_sim::crossing::Crossing;
use railhead_sim::replay::Session;
use railhead_sim::signal::SignalKind;
use railhead_sim::survey::{MAX_EARTH, Money, POUND, Refusal, Survey};
use railhead_sim::terrain::Terrain;
use railhead_sim::track::{SegmentId, Spot, StationId};
use railhead_sim::traffic::Aspect;
use railhead_sim::train::Engine;
use railhead_sim::tunnel::{self, Through};
use railhead_sim::world::{MONTH, World};

/// A ridge `height` metres high and some 500 wide from north to south, which ends 700 m to each
/// side of the middle.
fn ridge(height: f64) -> Terrain {
    ridge_to(height, 0.0)
}

/// The same with its ends as high as `rest` of it: a pass on each side.
fn ridge_to(height: f64, rest: f64) -> Terrain {
    Terrain::from_fn(-100.0, move |at| {
        let across = libm::exp(-(at.x / 200.0).powi(2));
        let end = ((at.y.abs() - 500.0) / 300.0).clamp(0.0, 1.0);
        height * across * (1.0 - (1.0 - rest) * end * end * (3.0 - 2.0 * end))
    })
}

fn ground(x: f64, y: f64) -> Anchor {
    Anchor::Ground(DVec2::new(x, y))
}

fn track(from: Anchor, to: Anchor, through: Through) -> Command {
    Command::LayTrack {
        from,
        to,
        gradient: 0.03,
        crossing: Crossing::Level,
        double: false,
        course: Course {
            through,
            lift: None,
        },
    }
}

fn survey(world: &World, command: &Command) -> Survey {
    world.plan(command).unwrap().surveys.remove(0)
}

fn refusal(land: Terrain, command: &Command) -> Refusal {
    let refusal = chain(land).world.plan(command).unwrap_err();
    println!("{refusal}");
    refusal
}

/// Stations on both sides of the ridge and the line through it.
fn through_line(session: &mut Session) -> [StationId; 2] {
    let west = station(session, -1000.0, 0.0);
    let east = station(session, 1000.0, 0.0);
    let (from, to) = (end(&session.world, west, 1), end(&session.world, east, 0));
    let first = track(from, ground(-450.0, 0.0), Through::Auto);
    session.apply(first).unwrap();
    let node = node_at(session, -450.0, 0.0);
    let second = track(node, ground(450.0, 0.0), Through::Auto);
    session.apply(second).unwrap();
    let node = node_at(session, 450.0, 0.0);
    session.apply(track(node, to, Through::Auto)).unwrap();
    [west, east]
}

fn node_at(session: &Session, x: f64, y: f64) -> Anchor {
    let network = &session.world.network;
    Anchor::Node(network.nearest_node(DVec2::new(x, y), 1.0).unwrap())
}

fn spot(session: &Session, x: f64, y: f64) -> Spot {
    let network = &session.world.network;
    network.nearest(DVec2::new(x, y), 1.0).unwrap()
}

fn bored(session: &Session) -> SegmentId {
    session.world.bores().next().unwrap().0.segment
}

#[test]
fn a_tunnel_goes_where_no_cutting_does() {
    let world = chain(ridge(50.0)).world;
    let command = track(ground(-450.0, 0.0), ground(450.0, 0.0), Through::Auto);
    let survey = survey(&world, &command);
    let [tunnel] = &survey.tunnels[..] else {
        panic!("{:?}", survey.tunnels);
    };
    for portal in [tunnel.from, tunnel.to] {
        let cover = world.land.height(survey.path.at(portal).0) - survey.profile.height(portal);
        assert!((tunnel::PORTAL..tunnel::PORTAL + 3.0).contains(&cover));
    }
    assert!(tunnel.depth > MAX_EARTH && survey.deepest <= MAX_EARTH);
    assert!(survey.is_tunnel(450.0) && !survey.is_tunnel(20.0));
    assert!(!tunnel.shafts.is_empty());
    let open = track(ground(-450.0, 0.0), ground(450.0, 0.0), Through::Open);
    assert!(matches!(world.plan(&open), Err(Refusal::TooSteep { .. })));
}

#[test]
fn a_longer_tunnel_costs_more_and_is_a_major_expense() {
    let mut last = (0.0, 0);
    for height in [22.0, 30.0, 45.0, 70.0] {
        let world = chain(ridge(height)).world;
        let command = track(ground(-500.0, 0.0), ground(500.0, 0.0), Through::Tunnel);
        let survey = survey(&world, &command);
        let length = survey.tunnels[0].length();
        println!(
            "{height} m high: {length:.0} m of tunnel for £{}, all £{}",
            survey.tunnel_price / POUND,
            survey.price / POUND
        );
        assert!(length > last.0 && survey.tunnel_price > last.1);
        assert!(survey.price > survey.tunnel_price);
        last = (length, survey.tunnel_price);
    }
    // A long one takes most of what a game begins with.
    assert!(last.1 > 50_000 * POUND);
}

#[test]
fn a_low_hill_is_cut_and_not_bored() {
    let land = || ridge(9.5);
    let command = |through| track(ground(-400.0, 0.0), ground(400.0, 0.0), through);
    let world = chain(land()).world;
    let mut flat = command(Through::Auto);
    let Command::LayTrack { gradient, .. } = &mut flat else {
        unreachable!()
    };
    *gradient = 0.005;
    let survey = survey(&world, &flat);
    println!("{:.1} m deep", survey.deepest);
    assert!(survey.tunnels.is_empty());
    assert!(
        (3.0..=MAX_EARTH).contains(&survey.deepest),
        "{}",
        survey.deepest
    );
    assert!(matches!(
        refusal(land(), &command(Through::Tunnel)),
        Refusal::TunnelTooShallow { .. }
    ));
}

#[test]
fn tunnels_that_cannot_be_are_refused_with_the_reason() {
    let bore = |from: (f64, f64), to: (f64, f64)| {
        track(ground(from.0, from.1), ground(to.0, to.1), Through::Tunnel)
    };
    // A high plain between two low ones.
    let plain = Terrain::from_fn(-100.0, |at| ((760.0 - at.x.abs()) / 5.0).clamp(0.0, 40.0));
    assert!(matches!(
        refusal(plain, &bore((-790.0, 0.0), (790.0, 0.0))),
        Refusal::TunnelTooLong { length } if length > tunnel::MAX_LENGTH
    ));
    let cliff = Terrain::from_fn(-100.0, |at| ((200.0 - at.x.abs()) * 1.2).clamp(0.0, 60.0));
    assert!(matches!(
        refusal(cliff, &bore((-400.0, 0.0), (400.0, 0.0))),
        Refusal::PortalTooSteep { slope } if slope > tunnel::STEEPEST
    ));
    // A lake lies in the way.
    let lake = Terrain::from_fn(0.0, |at| ((at.x.abs() - 150.0) / 20.0).clamp(-4.0, 3.0));
    let low = refusal(lake, &bore((-260.0, 0.0), (260.0, 0.0)));
    assert!(matches!(low, Refusal::UnderWater), "{low}");
    assert!(matches!(
        refusal(ridge(60.0), &bore((-450.0, 0.0), (0.0, 0.0))),
        Refusal::EndsInHill { .. }
    ));
}

#[test]
fn a_tunnel_is_not_bored_round_a_tight_curve() {
    // A round hill in the bend of a line that turns by a right angle.
    let hill = Terrain::from_fn(-100.0, |at| {
        45.0 * libm::exp(-at.distance_squared(DVec2::new(50.0, 120.0)) / 4900.0)
    });
    let mut session = chain(hill);
    let before = track(ground(0.0, -250.0), ground(0.0, 0.0), Through::Auto);
    session.apply(before).unwrap();
    let bend = track(
        node_at(&session, 0.0, 0.0),
        ground(170.0, 170.0),
        Through::Tunnel,
    );
    let why = session.world.plan(&bend).unwrap_err();
    println!("{why}");
    assert!(matches!(why, Refusal::TunnelTooTight { radius } if radius < tunnel::MIN_RADIUS));
}

#[test]
fn trains_run_through_a_tunnel_and_the_queries_find_them_there() {
    let mut session = chain(ridge(50.0));
    let [west, east] = through_line(&mut session);
    let id = bored(&session);
    let inside = spot(&session, 0.0, 0.0);
    assert_eq!(inside.segment, id);
    // Nothing is cut on it, stands in it or signals in it.
    let world = &session.world;
    let refused = |command: Command| world.plan(&command).unwrap_err();
    let branch = track(Anchor::Track(inside), ground(300.0, 200.0), Through::Auto);
    assert_eq!(refused(branch), Refusal::InATunnel);
    let halt = Command::BuildStation(StationSite::Track(inside));
    assert_eq!(refused(halt), Refusal::InATunnel);
    let signal = Command::PlaceSignal {
        at: inside,
        forward: true,
        kind: SignalKind::Block,
        every: None,
    };
    assert_eq!(refused(signal), Refusal::InATunnel);

    let train = add_train(
        &mut session,
        Engine::Tank,
        &[Wagon::Hopper; 5],
        &[stop(west), stop(east)],
    )
    .unwrap();
    let (bore, tunnel) = session.world.bores().next().unwrap();
    let length = tunnel.length();
    let (mut hidden, mut whole) = (0, false);
    for _ in 0..6 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
        let parts = session.world.underground(train);
        assert_eq!(session.world.trains_in(bore).is_empty(), parts.is_empty());
        if let [(at, from, to)] = parts[..] {
            assert_eq!(at, bore);
            assert!(
                from >= -1e-9
                    && to - from <= length.min(session.world.trains[&train].length()) + 1e-6
            );
            whole |= to - from >= session.world.trains[&train].length() - 1e-6;
            hidden += 1;
        }
    }
    assert!(hidden > 0 && whole, "{hidden} ticks");
    assert!(session.world.trains[&train].total.earned > 0);
    assert_eq!(
        replayed(&session, chain(ridge(50.0))).hash(),
        session.world.hash()
    );
}

#[test]
fn a_tunnel_gets_a_second_bore_and_signals() {
    let mut session = chain(ridge(50.0));
    let [west, east] = through_line(&mut session);
    let second = Command::LaySecond {
        at: spot(&session, -700.0, 0.0),
        left: true,
        reach: None,
        sign: Vec::new(),
    };
    let plan = session.world.plan(&second).unwrap();
    let price: Money = plan.surveys.iter().map(|survey| survey.tunnel_price).sum();
    let first = survey(
        &chain(ridge(50.0)).world,
        &track(ground(-450.0, 0.0), ground(450.0, 0.0), Through::Auto),
    );
    println!(
        "bore £{}, second bore £{}",
        first.tunnel_price / POUND,
        price / POUND
    );
    assert!(price > first.tunnel_price / 2 && price < first.tunnel_price);
    session.apply(second).unwrap();
    let bores: Vec<f64> = session.world.bores().map(|(_, t)| t.length()).collect();
    assert_eq!(bores.len(), 2);
    assert!((bores[0] - bores[1]).abs() < 5.0, "{bores:?}");

    let at = spot(&session, 0.0, 0.0);
    let forward = session.world.network.segments[&at.segment].running.unwrap();
    // A row of signals leaves the tunnel out.
    let place = spot(&session, -470.0, 0.0);
    let row = Command::PlaceSignal {
        at: place,
        forward,
        kind: SignalKind::Block,
        every: Some(300.0),
    };
    session.apply(row).unwrap();
    let posts: Vec<_> = session
        .world
        .network
        .signals()
        .map(|(post, _)| post)
        .collect();
    assert!(posts.len() >= 2, "{posts:?}");
    for _ in 0..3 {
        let _ = add_train(
            &mut session,
            Engine::Tank,
            &[Wagon::Hopper; 4],
            &[stop(west), stop(east)],
        );
        for _ in 0..MONTH {
            session.world.tick();
        }
    }
    // A signal at a portal shows the train in the tunnel.
    let mut seen = false;
    for _ in 0..6 * MONTH {
        session.world.tick();
        check_blocks(&session.world);
        let world = &session.world;
        seen |= posts.iter().any(|post| {
            let Aspect::Danger(train) = world.aspect(*post) else {
                return false;
            };
            let parts = world.underground(train);
            parts
                .iter()
                .any(|(_, from, to)| to - from >= world.trains[&train].length() - 1e-6)
        });
    }
    assert!(seen, "no signal guards a train in the tunnel");
    assert_eq!(
        replayed(&session, chain(ridge(50.0))).hash(),
        session.world.hash()
    );
}

#[test]
fn a_line_crosses_over_a_tunnel() {
    let mut session = chain(ridge(50.0));
    through_line(&mut session);
    let over = track(ground(70.0, -300.0), ground(70.0, 300.0), Through::Auto);
    session.apply(over).unwrap();
    let network = &session.world.network;
    assert!(network.diamonds.is_empty());
    assert!(network.segments.values().all(|s| s.bridges.is_empty()));
    let over = network.segments.last_key_value().unwrap().1;
    let along = over.path.nearest(DVec2::new(70.0, 0.0)).0;
    let gap = over.profile.height(along)
        - session.world.network.height(Spot {
            segment: bored(&session),
            along: session.world.network.segments[&bored(&session)]
                .path
                .nearest(DVec2::new(70.0, 0.0))
                .0,
        });
    assert!(gap >= tunnel::APART, "{gap}");
    // Not where the ground over it is thin, and not over a shaft.
    let world = &session.world;
    let (bore, bored) = world.bores().next().unwrap();
    let path = &world.network.segments[&bore.segment].path;
    let cross = |x: f64| world.plan(&track(ground(x, -300.0), ground(x, 300.0), Through::Open));
    let thin = cross(path.at(bored.from + 4.0).0.x).unwrap_err();
    println!("{thin}");
    assert!(matches!(thin, Refusal::TooNearTunnel { .. }), "{thin}");
    let shaft = path.at(bored.shafts[0]).0.x;
    assert_eq!(cross(shaft).unwrap_err(), Refusal::ShaftInTheWay);
}

#[test]
fn a_tunnel_passes_under_a_line_that_is_there() {
    let mut session = chain(ridge(50.0));
    let over = track(ground(0.0, -300.0), ground(0.0, 300.0), Through::Open);
    session.apply(over).unwrap();
    through_line(&mut session);
    assert!(session.world.network.diamonds.is_empty());
    assert_eq!(session.world.bores().count(), 1);
}

/// The numbers of a line through the ridge beside one round it.
#[test]
fn through_the_hill_is_shorter_and_flatter_and_earns_more_than_round_it() {
    let mut round = chain(ridge_to(50.0, 0.35));
    let world = &round.world;
    let command = track(ground(-450.0, 0.0), ground(450.0, 0.0), Through::Tunnel);
    let compared = world.compare(&command).expect("there is a tunnel to weigh");
    println!("{compared:?}");
    assert!(compared.over.is_err());
    let (way, _) = compared.round.expect("there is a way round");
    assert!(way.length > compared.tunnel.length + 100.0 && way.climb > compared.tunnel.climb);
    assert_eq!(way.bored, 0.0);

    // A line round the north end of the ridge.
    let west = station(&mut round, -1000.0, 0.0);
    let east = station(&mut round, 1000.0, 0.0);
    let (from, to) = (end(&round.world, west, 1), end(&round.world, east, 0));
    let mut at = from;
    for (x, y) in [(-550.0, -300.0), (0.0, -720.0), (550.0, -300.0)] {
        round.apply(track(at, ground(x, y), Through::Open)).unwrap();
        at = node_at(&round, x, y);
    }
    round.apply(track(at, to, Through::Open)).unwrap();
    let mut through = chain(ridge_to(50.0, 0.35));
    let stations = through_line(&mut through);
    let result = |session: &mut Session, [west, east]: [StationId; 2]| {
        let network = &session.world.network;
        let length: f64 = network.segments.values().map(|s| s.length()).sum();
        let climb: f64 = network.segments.values().map(|s| s.profile.climb()).sum();
        add_train(
            session,
            Engine::Tank,
            &[Wagon::Hopper; 6],
            &[stop(west), stop(east)],
        )
        .unwrap();
        for _ in 0..36 * MONTH {
            session.world.tick();
        }
        let train = session.world.trains.values().next().unwrap();
        (length, climb, train.total.profit())
    };
    let round = result(&mut round, [west, east]);
    let through = result(&mut through, stations);
    for (name, (length, climb, profit)) in [("round", round), ("through", through)] {
        println!(
            "{name}: {length:.0} m, climbs {climb:.0} m, a train makes £{} in three years",
            profit / POUND
        );
    }
    assert!(through.0 < round.0 - 200.0 && through.1 < round.1 - 5.0);
    assert!(through.2 as f64 > 1.1 * round.2 as f64);
}

#[test]
fn the_end_of_a_piece_goes_as_high_or_low_as_is_asked() {
    let world = chain(level()).world;
    for lift in [-9.0, 0.0, 9.0] {
        let mut command = track(ground(-400.0, 200.0), ground(400.0, 200.0), Through::Open);
        let Command::LayTrack { course, .. } = &mut command else {
            unreachable!()
        };
        course.lift = Some(lift);
        let survey = survey(&world, &command);
        let last = survey.profile.height(survey.path.length());
        assert!((last - world.land.height(DVec2::new(400.0, 200.0)) - lift).abs() < 1e-6);
        assert!(lift >= 0.0 || survey.deepest >= 8.9);
        assert!(lift <= 0.0 || survey.highest >= 8.9 || !survey.bridges.is_empty());
    }
}
