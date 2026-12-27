//! Draws the land of the seeds given as arguments and where its places are into PPM files, seen from
//! straight above.
use railhead_sim::places::{SiteKind, settle};
use railhead_sim::terrain::{CELL, MAP_SIZE, SIDE, Terrain};
fn main() {
    for seed in std::env::args().skip(1) {
        let start = std::time::Instant::now();
        let seed = seed.parse().expect("a seed is a number");
        let land = Terrain::generate(seed);
        let heights: Vec<f64> = (0..SIDE * SIDE)
            .map(|i| land.sample(i % SIDE, i / SIDE))
            .collect();
        println!(
            "seed {seed}: {:?}, water at {:.0}, heights {:.0}..{:.0}",
            start.elapsed(),
            land.water_level(),
            heights.iter().copied().fold(f64::MAX, f64::min),
            heights.iter().copied().fold(f64::MIN, f64::max)
        );
        let mut pixels = format!("P6 {SIDE} {SIDE} 255\n").into_bytes();
        for row in 0..SIDE {
            for column in 0..SIDE {
                let at = Terrain::sample_position(column, row);
                let h = land.height(at);
                if land.is_water(at) {
                    pixels.extend([50, 90, 150]);
                    continue;
                }
                let east = land.height(at + glam::DVec2::X * 8.0) - h;
                let south = land.height(at + glam::DVec2::Y * 8.0) - h;
                let shade = (0.7 - (east + south) * 0.25).clamp(0.2, 1.0);
                let level = (h - land.water_level()) / 160.0;
                let wood = land.woods(at);
                let steep = land.slope(at, 24.0) > 0.08;
                pixels.extend([
                    ((110.0 + 110.0 * level - 50.0 * wood) * shade + if steep { 25.0 } else { 0.0 })
                        as u8,
                    ((160.0 + 20.0 * level) * shade) as u8,
                    ((90.0 + 60.0 * level - 20.0 * wood) * shade) as u8,
                ]);
            }
        }
        for site in settle(seed, &land) {
            let color = match site.kind {
                SiteKind::Town => [230, 40, 40],
                _ if site.rich > 1.0 => [20, 20, 20],
                _ => [250, 230, 90],
            };
            let place = (site.at + glam::DVec2::splat(MAP_SIZE / 2.0)) / CELL;
            for (row, column) in (0..81).map(|i| (i / 9, i % 9)) {
                let pixel = (place.y as usize + row - 4) * SIDE + place.x as usize + column - 4;
                let start = pixels.len() - 3 * SIDE * SIDE + 3 * pixel;
                pixels[start..start + 3].copy_from_slice(&color);
            }
        }
        std::fs::write(format!("target/relief-{seed}.ppm"), pixels)
            .expect("the image can be written");
    }
}
