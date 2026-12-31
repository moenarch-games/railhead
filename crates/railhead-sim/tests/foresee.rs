//! Whether it is known beforehand that trains will lock each other in, and what helps.

mod common;

use common::*;
use glam::DVec2;
use railhead_sim::autoplay::add_train;
use railhead_sim::cargo::Wagon;
use railhead_sim::command::Command;
use railhead_sim::foresee::{Cure, Jam};
use railhead_sim::replay::{Record, Session};
use railhead_sim::train::Engine;
use railhead_sim::world::{Event, MONTH, World};

fn foresee(world: &World) -> Option<Jam> {
    let mut work = world.foreseeing();
    loop {
        if let Some(found) = work.go_on() {
            return found;
        }
    }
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
    let command = match cure {
        Cure::TurnBack(id) => Command::TurnBack(id),
        Cure::Sell(id) => Command::SellTrain(id),
    };
    while session.apply(command.clone()).is_err() {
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

#[test]
fn trains_whose_loop_is_taken_up_are_foreseen_to_lock() {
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
