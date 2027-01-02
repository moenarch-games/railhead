//! Whether it is known beforehand that trains will lock each other in, and what helps.

mod common;

use common::*;
use glam::DVec2;
use railhead_sim::autoplay::add_train;
use railhead_sim::cargo::Wagon;
use railhead_sim::command::Command;
use railhead_sim::foresee::{Cure, Jam, Lookout};
use railhead_sim::replay::{Record, Session};
use railhead_sim::signal::SignalKind;
use railhead_sim::train::Engine;
use railhead_sim::world::{Event, MONTH, World};

/// What a look ahead finds, with what helps.
fn foresee(world: &World) -> Option<Jam> {
    let mut lookout = Lookout::default();
    lookout.look(world);
    while lookout.go_on(world) {}
    lookout.jam().cloned()
}

/// Runs on, and whether trains lock.
fn locks(session: &mut Session, months: u64) -> bool {
    session.world.take_events();
    for _ in 0..months * MONTH {
        session.world.tick();
    }
    let events = session.world.take_events();
    events.iter().any(|e| matches!(e, Event::Locked { .. }))
}

fn take(session: &mut Session, cure: Cure) {
    let command = cure.commands().remove(0);
    while !cure.is_due(&session.world) || session.apply(command.clone()).is_err() {
        session.world.tick();
    }
}

/// A game that was saved by the version of 2026-12-28, in which a train too many had been sold.
#[test]
fn an_old_game_that_would_lock_is_told_what_helps() {
    let saved = include_str!("saves/718-locks.json");
    let record: Record = serde_json::from_str(saved).unwrap();
    let session = match Session::resume(record) {
        Ok(session) => session,
        // The land of some machines differs.
        Err(why) => return assert!(why.contains("machine"), "{why}"),
    };
    let jam = foresee(&session.world).expect("it locks");
    assert!(jam.trains.len() > 1);
    assert!(locks(&mut session.clone(), 1), "nobody did anything");
    let mut helped = session;
    take(&mut helped, jam.cure.expect("something helps"));
    assert_eq!(foresee(&helped.world), None);
    assert!(!locks(&mut helped, 12));
}

/// A line with a loop in the middle and two trains that pass each other there.
fn two_trains() -> Session {
    let mut session = chain(level());
    let ends = straight_line(&mut session);
    let near = session.world.network.nearest(DVec2::new(-300.0, 0.0), 3.0);
    let at = near.expect("track there");
    session
        .apply(Command::BuildLoop { at, left: true })
        .unwrap();
    let mut stops = ends.map(stop);
    for _ in 0..2 {
        while add_train(&mut session, Engine::Tank, &[Wagon::Hopper; 3], &stops).is_err() {
            session.world.tick();
        }
        stops.reverse();
    }
    session
}

fn look(lookout: &mut Lookout, world: &World) {
    lookout.look(world);
    while lookout.go_on(world) {}
}

#[test]
fn trains_whose_loop_is_taken_up_are_foreseen_to_lock() {
    let mut session = two_trains();
    assert_eq!(foresee(&session.world), None);

    let network = &session.world.network;
    let beside = network.segments.iter().find(|(_, track)| {
        let middle = track.path.at(track.length() / 2.0).0;
        track.station.is_none() && middle.y.abs() > 5.0
    });
    let beside = *beside.expect("a loop").0;
    while session.apply(Command::Remove(beside)).is_err() {
        session.world.tick();
    }
    let jam = foresee(&session.world).expect("they cannot pass");
    let cure = jam.cure.expect("one of them can go");
    assert!(matches!(cure, Cure::Sell(_)), "{cure:?}");
    take(&mut session, cure);
    assert!(!locks(&mut session, 12));
}

#[test]
fn a_signal_that_closes_the_way_is_to_be_taken_away() {
    let mut session = two_trains();
    let mut lookout = Lookout::default();
    look(&mut lookout, &session.world);
    assert_eq!(lookout.jam(), None);

    let near = session.world.network.nearest(DVec2::new(600.0, 0.0), 3.0);
    session
        .apply(Command::PlaceSignal {
            at: near.expect("track there"),
            forward: true,
            kind: SignalKind::Block,
            every: None,
        })
        .unwrap();
    look(&mut lookout, &session.world);
    let jam = lookout.jam().expect("one way is closed").clone();
    let Some(Cure::Unsign(posts)) = &jam.cure else {
        panic!("{jam:?}");
    };
    assert_eq!(posts.len(), 1);
    take(&mut session, jam.cure.clone().unwrap());
    look(&mut lookout, &session.world);
    assert_eq!(lookout.jam(), None);
    assert!(!locks(&mut session, 12));
}

/// Nobody listens: what was said stays said, and once the trains stand it is said what gets them out.
#[test]
fn no_lock_comes_without_a_word_and_what_helps_is_said_after_it_too() {
    let mut session = two_trains();
    let mut lookout = Lookout::default();
    look(&mut lookout, &session.world);
    let network = &session.world.network;
    let beside = network.segments.iter().find(|(_, track)| {
        let middle = track.path.at(track.length() / 2.0).0;
        track.station.is_none() && middle.y.abs() > 5.0
    });
    let beside = *beside.expect("a loop").0;
    while session.apply(Command::Remove(beside)).is_err() {
        session.world.tick();
    }
    look(&mut lookout, &session.world);
    let at = lookout.jam().expect("they cannot pass").at;
    session.world.take_events();
    loop {
        session.world.tick();
        lookout.go_on(&session.world);
        let events = session.world.take_events();
        if let Some(event) = events.iter().find(|e| matches!(e, Event::Locked { .. })) {
            assert_eq!(session.world.tick, at, "when it was said they would");
            lookout.hear(&session.world, event);
            break;
        }
        assert!(session.world.tick < at);
    }
    while lookout.go_on(&session.world) {}
    let jam = lookout.jam().expect("they are locked in").clone();
    assert!(jam.trains.iter().any(|id| session.world.trains[id].locked));
    take(&mut session, jam.cure.expect("something helps"));
    assert!(!locks(&mut session, 12));
}

/// Right after one is turned back the others still count as locked, though they come loose.
#[test]
fn trains_that_are_about_to_come_loose_are_not_told_of() {
    let saved = include_str!("saves/718-locks.json");
    let record: Record = serde_json::from_str(saved).unwrap();
    let mut session = match Session::resume(record) {
        Ok(session) => session,
        Err(why) => return assert!(why.contains("machine"), "{why}"),
    };
    assert!(locks(&mut session, 1));
    let now = session.world.tick;
    assert_eq!(foresee(&session.world).expect("they are locked").at, now);

    let ids: Vec<_> = session.world.trains.keys().copied().collect();
    let turned = ids
        .into_iter()
        .any(|id| session.apply(Command::TurnBack(id)).is_ok());
    assert!(turned);
    assert!(session.world.trains.values().any(|train| train.locked));
    assert_eq!(foresee(&session.world), None);
    assert!(!locks(&mut session, 12));
}

/// What was foreseen reaches so far; with nothing done it is looked on before that is over.
#[test]
fn it_looks_on_when_nothing_is_done() {
    let mut session = two_trains();
    let mut lookout = Lookout::default();
    look(&mut lookout, &session.world);
    for _ in 0..15 * MONTH {
        assert!(!lookout.is_looking());
        session.world.tick();
    }
    lookout.go_on(&session.world);
    assert!(lookout.is_looking());
}

#[test]
fn a_train_sent_where_it_cannot_go_gets_its_route_back() {
    let mut session = two_trains();
    // Another line, which no track joins to the first.
    let other = line_at(&mut session, 400.0).map(stop);
    let mut lookout = Lookout::default();
    look(&mut lookout, &session.world);
    assert_eq!(lookout.jam(), None);
    let on_the_line = |session: &Session| {
        let mut trains = session.world.trains.iter();
        let found = trains.find(|(_, train)| train.standing_at().is_none());
        found.map(|(id, train)| (*id, train.route.clone()))
    };
    while on_the_line(&session).is_none() {
        session.world.tick();
    }
    let (train, had) = on_the_line(&session).unwrap();
    let stops = other.to_vec();
    session.apply(Command::SetRoute { train, stops }).unwrap();
    look(&mut lookout, &session.world);
    let jam = lookout.jam().expect("it stands in the other's way").clone();
    assert_eq!(jam.cure, Some(Cure::Reroute(train, had)));
    take(&mut session, jam.cure.unwrap());
    assert!(!locks(&mut session, 12));
}
