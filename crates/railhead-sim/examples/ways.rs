//! Tells how much the land asks: for every two places a line could join on the seeds from the first
//! to the second argument, the way round the hills, the way over them and the way through are
//! surveyed, and each gets the trains that suit it best. The third argument is how many maps are
//! looked at at once; with a fourth every pair is told.
use std::sync::atomic::{AtomicU64, Ordering};

use railhead_sim::autoplay::{Manager, Offer, Style, survey_ways};
use railhead_sim::hills;
use railhead_sim::places::Site;
use railhead_sim::replay::Session;
use railhead_sim::scenario::Scenario;
use railhead_sim::survey::POUND;

const STYLES: [Style; 3] = [Style::ROUND, Style::OVER, Style::THROUGH];
/// The months a line has to earn its price in: early in a game, and with all of it ahead.
const MONTHS: [f64; 3] = [10.0, 20.0, 40.0];

struct Pair {
    text: String,
    /// Whether the range lies between the places.
    is_hilly: bool,
    ways: [Option<Offer>; 3],
}

fn price(offer: &Offer) -> f64 {
    (offer.way.price / POUND) as f64
}

fn monthly(offer: &Offer) -> f64 {
    (offer.fleet.monthly / POUND) as f64
}

fn pairs_of(seed: u64) -> Vec<Pair> {
    let session = Session::new(seed, Scenario::FIRST_PAYING_LINE);
    let sites = &session.world.sites;
    let ways = survey_ways(&session, &STYLES);
    let offers = Manager::default().weigh(&session.world, &ways);
    let mut pairs: Vec<Pair> = Vec::new();
    let is_beyond = |site: &Site| {
        let range = session.world.land.range();
        range.is_some_and(|range| range.place(site.at).1 > 0.0)
    };
    let mut keys = Vec::new();
    for offer in offers {
        let key = (offer.way.from, offer.way.to, offer.cargo);
        let index = keys.iter().position(|known| *known == key);
        let index = index.unwrap_or_else(|| {
            keys.push(key);
            let [from, to] = [key.0, key.1].map(|index| &sites[index]);
            let hill = hills::between(&session.world.land, from.at, to.at);
            pairs.push(Pair {
                is_hilly: is_beyond(from) != is_beyond(to),
                text: format!(
                    "seed {seed} {} {} - {}, {:.0} m, a hill of {:.0} m and {:.0} m to bore, {:.0} m round it",
                    key.2.name(),
                    from.name,
                    to.name,
                    from.at.distance(to.at),
                    hill.height,
                    hill.under,
                    hills::Around::from(&session.world.land, from.at, 0.03).to(to.at)
                ),
                ways: [None, None, None],
            });
            pairs.len() - 1
        });
        let style = offer.way.style;
        pairs[index].ways[style] = Some(offer);
    }
    pairs
}

fn main() {
    let arguments: Vec<u64> = std::env::args()
        .skip(1)
        .map(|text| text.parse().expect("a number"))
        .collect();
    let (first, last, threads) = (arguments[0], arguments[1], arguments[2]);
    let next = AtomicU64::new(first);
    let mut pairs: Vec<Pair> = std::thread::scope(|scope| {
        let work = || {
            let mut found = Vec::new();
            loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed > last {
                    return found;
                }
                found.extend(pairs_of(seed));
            }
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        let found = workers.into_iter().map(|w| w.join().expect("surveyed"));
        found.flatten().collect()
    });
    pairs.sort_by(|a, b| a.text.cmp(&b.text));
    if arguments.len() > 3 {
        for pair in &pairs {
            println!("{}", pair.text);
            for (style, offer) in STYLES.iter().zip(&pair.ways) {
                match offer {
                    None => println!("  {:8} none", style.name),
                    Some(o) => println!(
                        "  {:8} £{:.0}k, {:.0} m, {:.0} m climb, bored {:.0}, bridged {:.0}; {} {:?} with {}: £{:.0} a month",
                        style.name,
                        price(o) / 1000.0,
                        o.way.length,
                        o.way.climb,
                        o.way.bored,
                        o.way.bridged,
                        o.fleet.trains,
                        o.fleet.engine,
                        o.fleet.wagons.len(),
                        monthly(o)
                    ),
                }
            }
        }
    }
    let (hilly, open): (Vec<Pair>, Vec<Pair>) = pairs.into_iter().partition(|pair| pair.is_hilly);
    println!("across the range:");
    report(&hilly);
    println!("without:");
    report(&open);
}

fn report(pairs: &[Pair]) {
    let count = pairs.len() as f64;
    let share = |test: &dyn Fn(&Pair) -> bool| {
        100.0 * pairs.iter().filter(|pair| test(pair)).count() as f64 / count
    };
    println!("{count} pairs of places with something to carry");
    for (index, style) in STYLES.iter().enumerate() {
        let of: Vec<&Offer> = pairs
            .iter()
            .filter_map(|p| p.ways[index].as_ref())
            .collect();
        let mean = |what: &dyn Fn(&Offer) -> f64| {
            of.iter().map(|o| what(o)).sum::<f64>() / of.len().max(1) as f64
        };
        println!(
            "  {:8} on {:.0}%: £{:.1}k, {:.0} m, climbs {:.0} m, £{:.0} a month; a tunnel on {:.0}%, a bridge on {:.0}%",
            style.name,
            100.0 * of.len() as f64 / count,
            mean(&|o| price(o) / 1000.0),
            mean(&|o| o.way.length),
            mean(&|o| o.way.climb),
            mean(&monthly),
            100.0 * mean(&|o| f64::from(u8::from(o.way.bored > 0.0))),
            100.0 * mean(&|o| f64::from(u8::from(o.way.bridged > 0.0))),
        );
    }
    let apart = |pair: &Pair, what: &dyn Fn(&Offer) -> f64| {
        let all = pair.ways.iter().flatten().map(what);
        let (least, most) = all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        (most - least) / most.abs().max(1.0)
    };
    println!(
        "prices differ by a quarter on {:.0}%, earnings by a tenth on {:.0}%, by a quarter on {:.0}%",
        share(&|p| apart(p, &price) > 0.25),
        share(&|p| apart(p, &monthly) > 0.1),
        share(&|p| apart(p, &monthly) > 0.25),
    );
    let best = |pair: &Pair, months: f64| {
        let worth = |o: &Offer| monthly(o) * months - price(o);
        let ways = pair.ways.iter().enumerate();
        let ways = ways.filter_map(|(i, o)| Some((i, worth(o.as_ref()?))));
        ways.max_by(|a, b| a.1.total_cmp(&b.1)).expect("one way")
    };
    for months in MONTHS {
        let mut counts = [0.0; 3];
        let mut lost = [0.0; 3];
        for pair in pairs {
            let (index, most) = best(pair, months);
            counts[index] += 100.0 / count;
            for (style, lost) in lost.iter_mut().enumerate() {
                let worth = pair.ways[style]
                    .as_ref()
                    .map_or(0.0, |o| monthly(o) * months - price(o));
                *lost += (most.max(0.0) - worth.max(0.0)) / 1000.0 / count;
            }
        }
        println!(
            "over {months:.0} months the best is round {:.0}%, over {:.0}%, through {:.0}%; always the same loses £{:.1}k, £{:.1}k, £{:.1}k a line",
            counts[0], counts[1], counts[2], lost[0], lost[1], lost[2]
        );
    }
    println!(
        "the best way changes between 10 and 40 months on {:.0}%",
        share(&|p| best(p, 10.0).0 != best(p, 40.0).0)
    );
}
