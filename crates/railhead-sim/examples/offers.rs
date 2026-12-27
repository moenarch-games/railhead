//! Prints the lines the scripted player finds on the given seeds: what each costs and could earn, and
//! the pairings of places between which it finds none.
use railhead_sim::autoplay::{Manager, Plan, survey_ways};
use railhead_sim::cargo::Cargo;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::POUND;

fn main() {
    for seed in std::env::args().skip(1) {
        let seed = seed.parse().expect("a seed is a number");
        let session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
        let sites = &session.world.sites;
        let land = &session.world.land;
        println!("seed {seed}, water at {:.0}", land.water_level());
        for site in sites {
            println!(
                "  {:24} at {:5.0} {:5.0}, {:.0} m high, {} people",
                site.name,
                site.at.x,
                site.at.y,
                land.height(site.at),
                site.people
            );
        }
        let ways = survey_ways(&session, Plan::default().styles);
        let offers = Manager::default().weigh(&session.world, &ways);
        for offer in &offers {
            let [from, to] = [offer.way.from, offer.way.to].map(|index| &sites[index]);
            println!(
                "  {:10} {} - {}: {:.0} m, £{}k, £{} a month with {} {}s of {}; {:.0} m of track, {:.0} m in tunnels, {:.0} m on bridges, climbs {:.0} m",
                offer.cargo.name(),
                from.name,
                to.name,
                from.at.distance(to.at),
                offer.way.price / POUND / 1000,
                offer.fleet.monthly / POUND,
                offer.fleet.trains,
                offer.fleet.engine.name().to_lowercase(),
                offer.fleet.wagons.len(),
                offer.way.length,
                offer.way.bored,
                offer.way.bridged,
                offer.way.climb
            );
        }
        for (index, from) in sites.iter().enumerate() {
            for (other, to) in sites.iter().enumerate() {
                let fits = |cargo: &Cargo| from.offers(*cargo) && to.accepts(*cargo);
                let is_known = offers
                    .iter()
                    .any(|o| o.way.from == index && o.way.to == other);
                if other != index && Cargo::ALL.iter().any(fits) && !is_known {
                    let apart = from.at.distance(to.at);
                    println!("  none: {} - {}, {apart:.0} m apart", from.name, to.name);
                }
            }
        }
    }
}
