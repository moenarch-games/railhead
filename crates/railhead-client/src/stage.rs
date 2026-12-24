//! Pictures and timings without a window: the scripted player builds a railway, the camera goes to
//! the places worth looking at.
use std::path::Path;
use std::time::Instant;

use glam::{DVec2, DVec3, Vec2};
use railhead_sim::autoplay::Manager;
use railhead_sim::command::{Anchor, Command};
use railhead_sim::geometry::turned;
use railhead_sim::places::SiteKind;
use railhead_sim::track::Spot;
use railhead_sim::train::Doing;
use railhead_sim::world::{MONTH, World};

use crate::app::scale_of;
use crate::camera::Camera;
use crate::controls::Controls;
use crate::game::{Chosen, Game, Page, Pointer, Tool};
use crate::gpu::Gpu;
use crate::hud;
use crate::store::Options;
use crate::ui::Ui;
use crate::view::{self, View};

struct Stage {
    gpu: Gpu,
    view: View,
    game: Game,
    options: Options,
    size: Vec2,
    pointer: Vec2,
}

impl Stage {
    /// The scripted player has run the company on `seed` for half a year.
    fn new(seed: u64, size: (u32, u32)) -> Result<Self, String> {
        let mut gpu = Gpu::offscreen(size)?;
        let mut game = Game::new(seed);
        let mut manager = Manager::default();
        for tick in 0..6 * MONTH {
            if tick % 200 == 0 {
                manager.manage(&mut game.session);
            }
            game.session.world.tick();
        }
        game.session.world.take_events();
        game.page = Page::Play;
        let view = View::new(&mut gpu.world, &game.session.world, &crate::kit::read()?)?;
        Ok(Self {
            gpu,
            view,
            game,
            options: Options::load(),
            size: Vec2::new(size.0 as f32, size.1 as f32),
            pointer: Vec2::ZERO,
        })
    }

    /// Lets `seconds` pass and brings what is drawn up to date.
    fn pass(&mut self, seconds: f64) {
        let passed = self.game.pass(seconds);
        let sim = &self.game.session.world;
        self.game.camera.settle(&sim.land, 10.0);
        let world = &mut self.gpu.world;
        let (ahead, eye) = (self.game.ahead(), self.game.camera.eye());
        self.view.update(world, sim, ahead, passed as f32, eye);
    }

    fn draw(&mut self) -> Result<(), String> {
        let scale = scale_of(self.size, self.size.y / 720.0);
        let mut ui = Ui::new(self.size, scale, self.pointer, false);
        let controls = Controls::default();
        hud::draw(&mut ui, &mut self.game, &controls, &mut self.options);
        self.view.mark(&mut self.gpu.world, &self.game.marks());
        let land = &self.game.session.world.land;
        self.view
            .plan(&mut self.gpu.world, self.game.planned(), land);
        let mut scene = view::scene(&self.game.camera, self.options.shadows());
        self.gpu.render(&mut scene, &ui.items)
    }

    fn look(&mut self, at: DVec2, distance: f64, yaw: f64, pitch: f64) {
        self.game.camera = Camera::over(at, distance);
        self.game.camera.yaw = yaw;
        self.game.camera.pitch = pitch;
        self.game.camera.settle(&self.game.session.world.land, 10.0);
    }

    /// Goes to the first place of a kind, seen from its front.
    fn visit(&mut self, kind: SiteKind, distance: f64) {
        let sites = &self.game.session.world.sites;
        if let Some(site) = sites.iter().find(|site| site.kind == kind) {
            let (at, front) = (site.at, site.facing);
            let yaw = (-front.x).atan2(front.y) + 0.5;
            self.look(at, distance, yaw, 0.6);
        }
    }

    /// Two places on the screen, in a frame of 1280 by 720 as the game opens, between which the
    /// track tool builds a bridge: where `scripts/check-web.mjs` clicks.
    fn crossing(&self) -> Option<[Vec2; 2]> {
        const FRAME: Vec2 = Vec2::new(1280.0, 720.0);
        let mut game = Game::new(self.game.session.world.seed);
        game.session = self.game.session.clone();
        game.page = Page::Play;
        game.camera.settle(&game.session.world.land, 10.0);
        let at = |index: i32| {
            // Clear of the panels.
            Vec2::new(
                360.0 + 20.0 * (index % 32) as f32,
                90.0 + 20.0 * (index / 32) as f32,
            )
        };
        let point = |game: &mut Game, at: Vec2, click: bool| {
            let pointer = Pointer {
                at,
                click,
                ..Pointer::default()
            };
            game.point(&pointer, FRAME, false);
        };
        (0..32 * 22).map(at).find_map(|from| {
            let reach = [40.0, 60.0, 90.0, 130.0];
            let ways = [Vec2::X, Vec2::Y, Vec2::ONE.normalize()];
            let ends = reach.iter().flat_map(|far| ways.map(|way| way * *far));
            ends.map(|way| from + way).find_map(|to| {
                game.take_tool(Tool::Track);
                point(&mut game, from, true);
                point(&mut game, to, false);
                let survey = game.planned()?;
                (survey.bridges.len() == 1 && to.x < 1000.0 && to.y < 550.0).then_some([from, to])
            })
        })
    }

    fn save(&self, path: &Path) -> Result<(), String> {
        let pixels = self.gpu.read_frame()?;
        let file = std::fs::File::create(path).map_err(|error| error.to_string())?;
        let (width, height) = self.gpu.size();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&pixels))
            .map_err(|error| error.to_string())
    }

    /// Goes to where `name` shows.
    fn stage(&mut self, name: &str) {
        let world = &self.game.session.world;
        match name {
            "title" => {
                self.game.page = Page::Title;
                self.look(DVec2::ZERO, 1_900.0, 0.45, 0.8);
            }
            "overview" => self.look(DVec2::ZERO, 3_000.0, 0.45, 0.95),
            "colliery" => self.visit(SiteKind::Colliery, 210.0),
            "ironworks" => self.visit(SiteKind::Works, 210.0),
            "mine" => self.visit(SiteKind::Mine, 210.0),
            "sawmill" => self.visit(SiteKind::Sawmill, 210.0),
            "forest" => self.visit(SiteKind::Forest, 210.0),
            "town" => self.visit(SiteKind::Town, 380.0),
            "slope" => {
                // Where the line climbs most, a train on it if there is one.
                let steepest = world
                    .network
                    .segments
                    .values()
                    .max_by(|a, b| a.profile.steepest().total_cmp(&b.profile.steepest()));
                if let Some(segment) = steepest {
                    let length = segment.length();
                    let steep = |along: f64| segment.profile.gradient(along).abs();
                    let along = (0..40)
                        .map(|index| length * f64::from(index) / 40.0)
                        .max_by(|a, b| steep(*a).total_cmp(&steep(*b)))
                        .unwrap_or(0.0);
                    let (at, direction) = segment.path.at(along);
                    let yaw = direction.x.atan2(-direction.y) + 0.9;
                    self.look(at, 230.0, yaw, 0.5);
                }
            }
            "station" => {
                // Wait for a train to stand in one.
                for _ in 0..MONTH {
                    let standing = self
                        .game
                        .session
                        .world
                        .trains
                        .iter()
                        .find_map(|(id, train)| match train.doing {
                            Doing::Standing { station, .. } if train.fill().0 > 0 => {
                                Some((*id, station))
                            }
                            _ => None,
                        });
                    if let Some((train, station)) = standing {
                        let station = &self.game.session.world.stations[&station];
                        let (at, heading) = (station.at, station.heading);
                        let yaw = heading.x.atan2(-heading.y) - 0.8;
                        self.look(at, 250.0, yaw, 0.55);
                        self.game.chosen = Some(Chosen::Train(train));
                        break;
                    }
                    self.game.session.world.tick();
                }
            }
            "train" => {
                if let Some(train) = world.trains.values().find(|train| train.speed > 5.0) {
                    let (leg, along) = train.locate(&world.network, train.front - 40.0);
                    let segment = &world.network.segments[&leg.segment];
                    let (at, direction) = segment.path.at(along);
                    let yaw = direction.x.atan2(-direction.y) + 0.7;
                    self.look(at, 120.0, yaw, 0.45);
                }
            }
            "bridge" => {
                // Wait for a train on the longest bridge.
                let bridges = |world: &World| {
                    let all = world.network.segments.iter().flat_map(|(id, segment)| {
                        let spans = segment.bridges.iter();
                        spans.map(|bridge| (*id, bridge.clone()))
                    });
                    all.max_by(|a, b| a.1.length().total_cmp(&b.1.length()))
                };
                for _ in 0..3 * MONTH {
                    let world = &self.game.session.world;
                    let Some((id, bridge)) = bridges(world) else {
                        break;
                    };
                    let middle = (bridge.from + bridge.to) / 2.0;
                    let crossed = world.trains.values().any(|train| {
                        let (leg, along) = train.locate(&world.network, train.front - 45.0);
                        leg.segment == id && (along - middle).abs() < 6.0
                    });
                    let (at, direction) = world.network.segments[&id].path.at(middle);
                    let yaw = direction.x.atan2(-direction.y) + 0.9;
                    if crossed {
                        self.look(at, (bridge.length() * 1.3).max(220.0), yaw, 0.42);
                        break;
                    }
                    self.game.session.world.tick();
                }
            }
            "build" => {
                // A branch planned from the open line: the first a line can take.
                self.game.take_tool(Tool::Track);
                let world = &self.game.session.world;
                let line = world
                    .network
                    .segments
                    .iter()
                    .flat_map(|(id, segment)| {
                        let along = segment.length() / 2.0;
                        let (at, direction) = segment.path.at(along);
                        let from = Anchor::Track(Spot {
                            segment: *id,
                            along,
                        });
                        [0.5, -0.5, 0.8, -0.8]
                            .map(|angle| (from, at, at + turned(direction, angle) * 330.0))
                    })
                    .find(|(from, _, to)| {
                        let lay = Command::LayTrack {
                            from: *from,
                            to: Anchor::Ground(*to),
                            gradient: 0.03,
                        };
                        world.plan(&lay).is_ok()
                    });
                if let Some((from, at, aim)) = line {
                    self.look(at.midpoint(aim), 800.0, 0.4, 0.9);
                    self.game.start = Some(from);
                    let world = &self.game.session.world;
                    let point = DVec3::new(aim.x, world.land.height(aim), aim.y);
                    if let Some(pixel) = self.game.camera.project(point, self.size) {
                        self.pointer = pixel;
                        let pointer = Pointer {
                            at: pixel,
                            ..Pointer::default()
                        };
                        self.game.point(&pointer, self.size, false);
                    }
                }
            }
            _ => {}
        }
    }
}

const PICTURES: [&str; 13] = [
    "overview",
    "town",
    "forest",
    "sawmill",
    "mine",
    "colliery",
    "ironworks",
    "slope",
    "station",
    "train",
    "bridge",
    "build",
    "title",
];

/// Writes the pictures into `directory`, or only the one called `only`, and the game they show as the
/// client saves it.
///
/// # Errors
///
/// If there is no adapter or a file cannot be written.
pub fn pictures(
    directory: &Path,
    seed: u64,
    size: (u32, u32),
    only: Option<&str>,
) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let mut stage = Stage::new(seed, size)?;
    let record = serde_json::to_string(&stage.game.session.record());
    record.map_err(|error| error.to_string()).and_then(|text| {
        std::fs::write(directory.join("game.json"), text).map_err(|error| error.to_string())
    })?;
    if let Some([from, to]) = stage.crossing() {
        let text = format!("[[{}, {}], [{}, {}]]", from.x, from.y, to.x, to.y);
        std::fs::write(directory.join("bridge.json"), text).map_err(|error| error.to_string())?;
    }
    for name in PICTURES {
        if only.is_some_and(|only| only != name) {
            continue;
        }
        stage.stage(name);
        // Time for the smoke to rise.
        for _ in 0..30 {
            stage.pass(0.05);
        }
        stage.draw()?;
        let path = directory.join(format!("{name}.png"));
        stage.save(&path)?;
        println!("{}", path.display());
        stage.game.take_tool(Tool::Look);
        stage.pointer = Vec2::ZERO;
    }
    Ok(())
}

/// Times `count` frames over the middle of the map.
///
/// # Errors
///
/// If there is no adapter.
pub fn frames(count: u64, seed: u64, size: (u32, u32)) -> Result<(), String> {
    let begun = Instant::now();
    let mut stage = Stage::new(seed, size)?;
    println!("built in {:.2} s", begun.elapsed().as_secs_f64());
    stage.look(DVec2::ZERO, 1_200.0, 0.45, 0.86);
    stage.draw()?;
    let mut spent = [0.0; 2];
    for _ in 0..count.max(1) {
        let begun = Instant::now();
        stage.pass(1.0 / 60.0);
        spent[0] += begun.elapsed().as_secs_f64();
        stage.draw()?;
        spent[1] += begun.elapsed().as_secs_f64();
    }
    let [update, all] = spent.map(|seconds| seconds * 1000.0 / count.max(1) as f64);
    println!("{count} frames, {all:.1} ms each, {update:.2} ms of it the update");
    Ok(())
}
