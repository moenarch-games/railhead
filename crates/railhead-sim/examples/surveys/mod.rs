//! The lines that could be built on a map, kept from one run of a tool to the next.
use std::sync::Arc;

use railhead_sim::autoplay::{Plan, Style, Way, survey_ways};
use railhead_sim::replay::Session;

/// The lines there are on a map in the styles of a plan. Surveying them takes most of a game's time,
/// so they are kept in `target/surveys`, by seed and style: clear the directory after changing the
/// prices and rules of building, or the maps.
pub fn ways(session: &Session, plan: &Plan) -> Arc<Vec<Way>> {
    let mut ways = Vec::new();
    for (index, style) in plan.styles.iter().enumerate() {
        for mut way in known_ways(session, style) {
            way.style = index;
            ways.push(way);
        }
    }
    Arc::new(ways)
}

fn known_ways(session: &Session, style: &Style) -> Vec<Way> {
    let name = format!("target/surveys/{}-{}.json", session.world.seed, style.name);
    if let Some(ways) = std::fs::read(&name)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
    {
        return ways;
    }
    let ways = survey_ways(session, std::slice::from_ref(style));
    std::fs::create_dir_all("target/surveys").expect("target can be written");
    // Another worker may write the same one.
    let fresh = format!("{name}.{:?}", std::thread::current().id());
    std::fs::write(&fresh, serde_json::to_vec(&ways).expect("plain data")).expect("written");
    std::fs::rename(fresh, name).expect("renamed");
    ways
}
