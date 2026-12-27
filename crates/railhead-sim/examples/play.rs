//! Lets the scripted player play the scenario on the given seeds and prints how it went.
use railhead_sim::autoplay::Manager;
use railhead_sim::replay::Session;
use railhead_sim::scenario::{Outcome, Scenario};
use railhead_sim::survey::POUND;
use railhead_sim::world::{Event, MONTH};

fn main() {
    for seed in std::env::args().skip(1) {
        let seed = seed.parse().expect("a seed is a number");
        let mut session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
        let mut manager = Manager::default();
        println!("seed {seed}");
        while session.world.outcome == Outcome::Open {
            let (stations, trains) = (session.world.stations.len(), session.world.trains.len());
            if session.world.tick.is_multiple_of(200) {
                manager.manage(&mut session);
            }
            session.world.tick();
            let events = session.world.take_events();
            let world = &session.world;
            let month = world.tick / MONTH;
            if world.stations.len() > stations {
                let track = world.network.segments.values();
                let (length, price, steepest) = track.fold((0.0, 0, 0.0f64), |sum, segment| {
                    let steep = sum.2.max(segment.profile.steepest());
                    (sum.0 + segment.length(), sum.1 + segment.price, steep)
                });
                println!(
                    "  {month}: {} stations, {length:.0} m of track for £{}, steepest {:.1}%, £{} left",
                    world.stations.len(),
                    price / POUND,
                    steepest * 100.0,
                    world.cash / POUND
                );
            }
            if world.trains.len() > trains {
                println!("  {month}: train bought, £{} left", world.cash / POUND);
            }
            for event in events {
                match event {
                    Event::Stuck { .. }
                    | Event::NewYear { .. }
                    | Event::Ended(_)
                    | Event::InDebt { .. } => {
                        println!("  {month}: {event:?}, £{}", world.cash / POUND);
                    }
                    Event::Paid { load, money, .. } if month < 14 => {
                        println!("  {month}: {} units for £{}", load.units, money / POUND);
                    }
                    _ => {}
                }
            }
        }
    }
}
