//! The panels over the map: money, date and target, the tools, what is chosen, the trains, the
//! news, and the pages before and after a game.
use glam::{DVec2, DVec3, Vec2};
use railhead_sim::bridge::SpanKind;
use railhead_sim::cargo::{Cargo, PerCargo, Wagon};
use railhead_sim::command::{Command, StationSite};
use railhead_sim::places::Recipe;
use railhead_sim::scenario::Outcome;
use railhead_sim::track::{StationId, TrainId};
use railhead_sim::train::{Doing, Hold, MAX_WAGONS, Stop, Train, price_of};
use railhead_sim::world::{REACH, World};

use crate::controls::Controls;
use crate::game::{Chosen, GRADIENTS, Game, Page, Tool, pounds};
use crate::store::Options;
use crate::ui::{Align, Area, BRASS, FADED, GREEN, INK, PAPER, RED, Ui};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
/// Height of a line of text in a panel.
const LINE: f32 = 22.0;

/// Draws everything and does what is clicked.
pub fn draw(ui: &mut Ui, game: &mut Game, controls: &Controls, options: &mut Options) {
    match game.page {
        Page::Title => title(ui, game),
        Page::Help => {
            // Under the help the map stays, but no click reaches it.
            help(ui, game, controls, options);
            ui.covered = true;
        }
        Page::Play => {
            let first = ui.items.len();
            top(ui, game, controls);
            tools(ui, game, controls);
            chosen(ui, game);
            trains(ui, game);
            if options.hints() {
                first_steps(ui, game, options);
            }
            end(ui, game);
            // The names lie under the panels, but the panels take the pointer first.
            let panels = ui.items.split_off(first);
            names(ui, game);
            ui.items.extend(panels);
            beside_pointer(ui, game);
        }
    }
    notices(ui, game);
}

fn top(ui: &mut Ui, game: &mut Game, controls: &Controls) {
    let world = &game.session.world;
    let mut bar = Area::new(12.0, 10.0, ui.size.x - 24.0, 46.0);
    ui.panel(bar);
    bar = bar.inset(8.0);
    bar.column(6.0);
    let color = if world.cash < 0 { RED } else { PAPER };
    ui.text(
        bar.column(118.0),
        &pounds(world.cash),
        22.0,
        color,
        Align::Left,
    );
    let (year, month) = world.date();
    let date = format!("{} {year}", MONTHS[month as usize - 1]);
    ui.text(bar.column(92.0), &date, 17.0, FADED, Align::Left);

    let (profit, target) = (world.profit(), world.scenario.target);
    let last = railhead_sim::scenario::FIRST_YEAR + world.scenario.years - 1;
    let text = format!(
        "Operating profit {} of {} by Dec {last}",
        pounds(profit),
        pounds(target)
    );
    let mut goal = bar.column(330.0);
    ui.text(goal.row(18.0), &text, 14.0, PAPER, Align::Left);
    goal.row(4.0);
    let share = profit as f32 / target as f32;
    let color = if profit < 0 { RED } else { GREEN };
    ui.bar(goal.row(7.0), share, color);

    if ui.button(bar.right(64.0), "Menu", false) {
        game.save();
        game.seed = game.session.world.seed;
        game.page = Page::Title;
    }
    bar.right(6.0);
    let help = format!("Help {}", controls.name("help"));
    if ui.button(bar.right(66.0), &help, false) {
        game.page = Page::Help;
    }
    bar.right(18.0);
    for (index, label) in [(3, "8x"), (2, "3x"), (1, "1x"), (0, "Pause")] {
        let width = if index == 0 { 60.0 } else { 40.0 };
        if ui.button(bar.right(width), label, game.speed == index) {
            game.set_speed(index);
        }
        bar.right(5.0);
    }
}

fn tools(ui: &mut Ui, game: &mut Game, controls: &Controls) {
    let entries = [
        (Tool::Look, "Look", "cancel"),
        (Tool::Track, "Track", "track"),
        (Tool::Station, "Station", "station"),
        (Tool::Loop, "Passing loop", "loop"),
        (Tool::Remove, "Take up", "remove"),
    ];
    let widths = [72.0, 82.0, 92.0, 124.0, 92.0];
    let total: f32 = widths.iter().map(|width| width + 6.0).sum::<f32>() + 10.0;
    let mut bar = Area::new((ui.size.x - total) / 2.0, ui.size.y - 58.0, total, 48.0);
    ui.panel(bar);
    bar = bar.inset(8.0);
    for ((tool, label, key), width) in entries.into_iter().zip(widths) {
        let label = match tool {
            Tool::Look => label.to_string(),
            _ => format!("{label}  {}", controls.name(key)),
        };
        if ui.button(bar.column(width), &label, game.tool == tool) {
            game.take_tool(tool);
        }
        bar.column(6.0);
    }

    let hint = match (game.tool, game.start) {
        (Tool::Look, _) if game.route.is_some() => {
            "Click the stations the train shall call at, in order.".to_string()
        }
        (Tool::Look, _) => return,
        (Tool::Track, None) => {
            "Click where the track begins: a track's end, anywhere along a track, or open ground."
                .to_string()
        }
        (Tool::Track, Some(_)) => {
            "Click where this piece ends; the next goes on from there. Right click to stop."
                .to_string()
        }
        (Tool::Station, _) => format!(
            "Click to build, {} to turn it. It serves what lies within the ring.",
            controls.name("rotate")
        ),
        (Tool::Loop, _) => {
            "Click beside a track, on the side where the loop shall lie. Trains can meet there."
                .to_string()
        }
        (Tool::Remove, _) => "Click a track to take it up. Part of its price comes back.".into(),
    };
    let track = game.tool == Tool::Track;
    let width = ui.width(&hint, 15.0) + 32.0;
    let extra = if track { 38.0 } else { 0.0 };
    let width = width.max(if track { 430.0 } else { 0.0 });
    let mut panel = Area::new(
        (ui.size.x - width) / 2.0,
        ui.size.y - 98.0 - extra,
        width,
        34.0 + extra,
    );
    ui.panel(panel);
    if track {
        let mut row = panel.row(38.0).inset(6.0);
        row.at.x += (row.size.x - 400.0) / 2.0;
        row.size.x = 400.0;
        let label = format!("Steepest climb  {}", controls.name("gradient"));
        ui.text(row.column(150.0), &label, 14.0, FADED, Align::Left);
        for (index, gradient) in GRADIENTS.into_iter().enumerate() {
            let label = format!("{:.0}%", gradient * 100.0);
            if ui.button(row.column(54.0), &label, game.gradient == index) {
                game.gradient = index;
            }
            row.column(6.0);
        }
    }
    ui.text(panel, &hint, 15.0, PAPER, Align::Center);
}

/// What a click here would do or why it cannot, beside the pointer.
fn beside_pointer(ui: &mut Ui, game: &Game) {
    let Some((command, plan)) = &game.plan else {
        return;
    };
    let mut lines = Vec::new();
    match plan {
        Err(refusal) => lines.push((refusal.to_string(), RED)),
        Ok(plan) => {
            let price = match command {
                Command::Remove(_) => format!("{} back", pounds(-plan.price)),
                _ => pounds(plan.price),
            };
            lines.push((price, GREEN));
            if let (Some(survey), false) =
                (&plan.survey, matches!(command, Command::BuildStation(_)))
            {
                lines.push((
                    format!(
                        "{:.0} m, climbs up to {:.1}%",
                        survey.path.length(),
                        survey.profile.steepest() * 100.0
                    ),
                    PAPER,
                ));
                let radius = survey.path.tightest_radius();
                if radius < 600.0 {
                    lines.push((format!("Curve of {radius:.0} m slows trains"), FADED));
                }
                for bridge in &survey.bridges {
                    let mut kinds: Vec<SpanKind> =
                        bridge.spans.iter().map(|span| span.kind).collect();
                    kinds.sort_unstable();
                    kinds.dedup();
                    let kinds: Vec<&str> = kinds.into_iter().map(SpanKind::name).collect();
                    lines.push((
                        format!(
                            "Bridge of {:.0} m, {:.0} m high, {}",
                            bridge.length(),
                            bridge.height,
                            kinds.join(" and ")
                        ),
                        BRASS,
                    ));
                }
                if survey.bridge_price > 0 {
                    let text = format!("{} of it for bridging", pounds(survey.bridge_price));
                    lines.push((text, FADED));
                }
                if survey.deepest > 1.0 || survey.highest > 1.0 {
                    lines.push((
                        format!(
                            "Cutting {:.0} m, embankment {:.0} m",
                            survey.deepest, survey.highest
                        ),
                        FADED,
                    ));
                }
            }
        }
    }
    if let Command::BuildStation(site) = command {
        let world = &game.session.world;
        let at = match site {
            StationSite::Ground { at, .. } => Some(*at),
            StationSite::Track(spot) => {
                let segment = world.network.segments.get(&spot.segment);
                segment.map(|segment| segment.path.at(spot.along).0)
            }
        };
        let served = at.map_or(Vec::new(), |at| served(world, at));
        if served.is_empty() {
            lines.push(("Serves nothing here".into(), BRASS));
        }
        lines.extend(served.into_iter().map(|line| (line, PAPER)));
    }
    let width = lines
        .iter()
        .fold(0.0f32, |width, (line, _)| width.max(ui.width(line, 15.0)));
    let size = Vec2::new(width + 20.0, lines.len() as f32 * 20.0 + 10.0);
    // Clear of the tools at the bottom.
    let room = ui.size - size - Vec2::new(6.0, 142.0);
    let at = (ui.pointer + Vec2::new(18.0, 18.0)).min(room);
    let mut area = Area { at, size };
    ui.fill(area, 6.0, INK, 0.92);
    area = area.inset(5.0);
    area.column(5.0);
    for (line, color) in lines {
        ui.text(area.row(20.0), &line, 15.0, color, Align::Left);
    }
}

/// What a station at `at` would serve.
fn served(world: &World, at: DVec2) -> Vec<String> {
    let mut lines = Vec::new();
    for site in &world.sites {
        let share = site.share_within(at, REACH);
        if share > 0.0 {
            let part = if share < 0.995 {
                format!(" ({:.0}% of it)", share * 100.0)
            } else {
                String::new()
            };
            lines.push(format!("Serves {}{part}", site.name));
        }
    }
    lines
}

/// The cargo that waits, most first.
fn waiting(amounts: &PerCargo) -> Vec<(Cargo, u32)> {
    let mut list: Vec<(Cargo, u32)> = Cargo::ALL
        .into_iter()
        .map(|cargo| (cargo, amounts[cargo.index()] as u32))
        .filter(|(_, units)| *units > 0)
        .collect();
    list.sort_by_key(|(_, units)| std::cmp::Reverse(*units));
    list
}

/// The names of the places and stations over the map, and money as it is earned.
fn names(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    let mut tags: Vec<(Vec2, Chosen, String, String)> = Vec::new();
    let size = ui.size;
    let screen = |at: DVec3| game.camera.project(at, size);
    let over = |at: DVec2, up: f64| DVec3::new(at.x, world.land.height(at) + up, at.y);
    for (id, station) in &world.stations {
        let Some(at) = screen(over(station.at, 16.0)) else {
            continue;
        };
        let waits = waiting(&station.waiting)
            .into_iter()
            .map(|(cargo, units)| format!("{} {units}", cargo.name()))
            .collect::<Vec<_>>()
            .join("  ");
        tags.push((at, Chosen::Station(*id), station.name.clone(), waits));
    }
    for (index, site) in world.sites.iter().enumerate() {
        let Some(at) = screen(over(site.at, 30.0)) else {
            continue;
        };
        let does = match site.makes() {
            Some((cargo, _)) => format!("makes {}", cargo.name().to_lowercase()),
            None => {
                let made = |recipe: Recipe| {
                    let helper = recipe.with.map_or(String::new(), |helper| {
                        format!(" and {}", helper.cargo.name().to_lowercase())
                    });
                    let makes = recipe.makes.name().to_lowercase();
                    format!("{}{helper} to {makes}", recipe.from.name())
                };
                site.kind.recipe().map_or(String::new(), made)
            }
        };
        tags.push((at, Chosen::Site(index), site.name.clone(), does));
    }
    let mut taken: Vec<Area> = Vec::new();
    let mut picked = None;
    for (at, what, name, below) in tags {
        let station = matches!(what, Chosen::Station(_));
        let width = ui.width(&name, 15.0).max(ui.width(&below, 12.0)) + 16.0;
        let height = if below.is_empty() { 22.0 } else { 36.0 };
        let mut area = Area {
            at: at - Vec2::new(width / 2.0, height),
            size: Vec2::new(width, height),
        };
        // Names that would cover each other are stacked.
        for _ in 0..4 {
            let hit = taken.iter().find(|other| {
                (area.at - other.at)
                    .abs()
                    .cmplt(
                        (area.size + other.size) / 2.0
                            + Vec2::new(
                                (area.size.x - other.size.x).abs() / 2.0,
                                (area.size.y - other.size.y).abs() / 2.0,
                            ),
                    )
                    .all()
            });
            match hit {
                Some(other) => area.at.y = other.at.y - height - 2.0,
                None => break,
            }
        }
        taken.push(area);
        let on = game.chosen == Some(what);
        let (back, ink) = match (on, station) {
            (true, _) => (BRASS, INK),
            (_, true) => (PAPER, INK),
            _ => (INK, PAPER),
        };
        ui.fill(area, 5.0, back, if station || on { 0.95 } else { 0.72 });
        if game.tool == Tool::Look && !ui.covered && ui.take(area) {
            picked = Some(what);
        }
        let mut rows = area;
        ui.text(rows.row(21.0), &name, 15.0, ink, Align::Center);
        if !below.is_empty() {
            let faint = if ink == PAPER { FADED } else { 0x5d564a };
            ui.text(rows.row(13.0), &below, 12.0, faint, Align::Center);
        }
    }
    for floating in &game.floating {
        if let Some(at) = screen(floating.at + DVec3::Y * f64::from(floating.age) * 12.0) {
            let area = Area {
                at: at - Vec2::new(120.0, 60.0),
                size: Vec2::new(240.0, 24.0),
            };
            let shade = Area {
                at: area.at + 1.5,
                ..area
            };
            ui.text(shade, &floating.text, 18.0, INK, Align::Center);
            ui.text(area, &floating.text, 18.0, 0xc4f0a6, Align::Center);
        }
    }
    if picked.is_some() {
        game.choose(picked);
    }
}

/// A panel at the left with a heading. Returns the room for its lines; true if it was closed.
fn side_panel(ui: &mut Ui, height: f32, name: &str, about: &str) -> (Area, bool) {
    let panel = Area::new(12.0, 66.0, 318.0, height.min(ui.size.y - 134.0));
    ui.panel(panel);
    let mut area = panel.inset(12.0);
    let mut head = area.row(26.0);
    let closed = ui.button(head.right(26.0), "x", false);
    ui.text(head, name, 20.0, PAPER, Align::Left);
    ui.text(area.row(20.0), about, 14.0, FADED, Align::Left);
    area.row(8.0);
    (area, closed)
}

fn chosen(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    let closed = match game.chosen {
        None => return,
        Some(Chosen::Site(index)) => {
            let site = &world.sites[index];
            let about = match site.people {
                0 => site.kind.name().to_string(),
                people => format!("{}, {people} people", site.kind.name()),
            };
            let mut lines = Vec::new();
            if let Some((cargo, amount)) = site.makes() {
                lines.push(format!(
                    "Makes {amount:.0} {} a month",
                    cargo.name().to_lowercase()
                ));
            }
            match site.kind.recipe() {
                Some(recipe) => lines.extend(recipe_lines(recipe, &site.stock)),
                None if site.kind.takes().is_empty() => {}
                None => lines.push(format!("Takes {}", list(site.kind.takes()))),
            }
            lines.push("A station within 330 m serves it.".into());
            let height = 86.0 + LINE * lines.len() as f32;
            let (mut area, closed) = side_panel(ui, height, &site.name, &about);
            for line in lines {
                ui.text(area.row(LINE), &line, 15.0, PAPER, Align::Left);
            }
            closed
        }
        Some(Chosen::Station(id)) if world.stations.contains_key(&id) => station(ui, game, id),
        Some(Chosen::Train(id)) if world.trains.contains_key(&id) => train(ui, game, id),
        // It was sold or taken up.
        Some(_) => true,
    };
    if closed {
        game.chosen = None;
        game.route = None;
    }
}

/// What an industry makes of deliveries, and what it has kept of them.
fn recipe_lines(recipe: Recipe, stock: &PerCargo) -> Vec<String> {
    let name = |cargo: Cargo| cargo.name().to_lowercase();
    let mut lines = vec![format!(
        "Makes {} from {}, {:.1} of each",
        name(recipe.makes),
        name(recipe.from),
        recipe.share
    )];
    if let Some(helper) = recipe.with {
        lines.push(format!(
            "With {:.1} {} to each it makes {:.1}",
            helper.each,
            name(helper.cargo),
            helper.share
        ));
        lines.push(format!(
            "{} in store: {:.0}",
            helper.cargo.name(),
            stock[helper.cargo.index()]
        ));
    }
    lines
}

fn list(cargo: &[Cargo]) -> String {
    let names: Vec<&str> = cargo.iter().map(|cargo| cargo.name()).collect();
    names.join(", ").to_lowercase()
}

fn station(ui: &mut Ui, game: &mut Game, id: StationId) -> bool {
    let world = &game.session.world;
    let station = &world.stations[&id];
    let (makes, takes) = world.trade(station);
    let serves: Vec<&str> = station
        .serves
        .iter()
        .map(|(index, _)| world.sites[*index].name.as_str())
        .collect();
    let about = if serves.is_empty() {
        "Serves nothing: too far from any place".to_string()
    } else {
        format!("Serves {}", serves.join(", "))
    };
    let mut lines = Vec::new();
    for cargo in Cargo::ALL {
        let (waits, comes) = (station.waiting[cargo.index()], makes[cargo.index()]);
        if waits >= 1.0 || comes > 0.0 {
            let comes = match comes {
                0.0 => String::new(),
                comes => format!(", {comes:.0} come a month"),
            };
            lines.push((
                format!("{}: {waits:.0} waiting{comes}", cargo.name()),
                PAPER,
            ));
        }
    }
    if !takes.is_empty() {
        lines.push((format!("Takes {}", list(&takes)), FADED));
    }
    let height = 86.0 + LINE * lines.len() as f32 + 168.0;
    let (mut area, closed) = side_panel(ui, height, &station.name, &about);
    for (line, color) in lines {
        ui.text(area.row(LINE), &line, 15.0, color, Align::Left);
    }
    area.row(10.0);
    ui.text(area.row(LINE), "Buy a train here", 16.0, BRASS, Align::Left);
    area.row(4.0);
    let mut row = area.row(28.0);
    for kind in Wagon::ALL {
        if ui.button(row.column(56.0), kind.holds(), game.wagon == kind) {
            game.wagon = kind;
        }
        row.column(4.0);
    }
    area.row(8.0);
    let mut row = area.row(28.0);
    if ui.button(row.column(28.0), "-", false) {
        game.wagons = (game.wagons - 1).max(1);
    }
    let wagons = format!("{} wagons, {} units", game.wagons, 20 * game.wagons);
    ui.text(row.column(170.0), &wagons, 15.0, PAPER, Align::Center);
    if ui.button(row.column(28.0), "+", false) {
        game.wagons = (game.wagons + 1).min(MAX_WAGONS);
    }
    area.row(8.0);
    let price = price_of(&vec![game.wagon; game.wagons]);
    let label = format!("Buy for {}", pounds(price));
    let row = area.row(32.0);
    if world.cash < price {
        ui.disabled(row, &label);
    } else if ui.button(row, &label, true) {
        game.buy(id);
    }
    closed
}

/// What a train is doing.
fn status(world: &World, train: &Train) -> (String, u32) {
    let next = train.route.get(train.next);
    let next = next.and_then(|stop| world.stations.get(&stop.station));
    let next = next.map_or("?", |station| station.name.as_str());
    match (train.hold, train.doing) {
        (Some(Hold::NoWay), _) => (format!("No track leads to {next}"), RED),
        (Some(Hold::Line), _) => ("Waiting for the line ahead".into(), BRASS),
        (None, Doing::Travelling) => (format!("On the way to {next}"), GREEN),
        (None, Doing::Standing { station, .. }) => {
            let here = world.stations.get(&station);
            let here = here.map_or("a station", |station| station.name.as_str());
            if train.route.len() < 2 {
                (format!("Has no route yet, stands at {here}"), BRASS)
            } else if train.running {
                (format!("Loading at {here}"), GREEN)
            } else {
                (format!("Stopped at {here}"), FADED)
            }
        }
    }
}

fn train(ui: &mut Ui, game: &mut Game, id: TrainId) -> bool {
    let world = &game.session.world;
    let train = &world.trains[&id];
    let (units, room) = train.fill();
    let kind = train.wagons.first().map_or("wagons", |kind| kind.plural());
    let about = format!("{} {kind}, {units} of {room} units", train.wagons.len());
    let editing = game.route.as_ref().filter(|(of, _)| *of == id);
    let stops: Vec<Stop> = editing.map_or_else(|| train.route.clone(), |(_, stops)| stops.clone());
    let height = 226.0 + 30.0 * stops.len().max(1) as f32;
    let (mut area, closed) = side_panel(ui, height, &train.name, &about);
    let (doing, color) = status(world, train);
    ui.text(area.row(LINE), &doing, 15.0, color, Align::Left);
    let speed = format!("{:.0} km/h", train.speed * 3.6);
    ui.text(area.row(LINE), &speed, 15.0, PAPER, Align::Left);
    for (label, account) in [("This year", &train.year), ("In all", &train.total)] {
        let text = format!(
            "{label}: {} earned, {} spent",
            pounds(account.earned),
            pounds(account.spent)
        );
        ui.text(area.row(LINE), &text, 15.0, PAPER, Align::Left);
    }
    area.row(8.0);
    let mut change: Option<Vec<Stop>> = None;
    ui.text(area.row(LINE), "Route", 16.0, BRASS, Align::Left);
    if stops.is_empty() {
        ui.text(area.row(30.0), "None yet", 15.0, FADED, Align::Left);
    }
    for (index, stop) in stops.iter().enumerate() {
        let mut row = area.row(30.0);
        row.size.y = 26.0;
        if ui.button(row.right(26.0), "x", false) {
            let mut fewer = stops.clone();
            fewer.remove(index);
            change = Some(fewer);
        }
        row.right(6.0);
        if ui.button(row.right(92.0), "Full load", stop.full_load) {
            let mut other = stops.clone();
            other[index].full_load ^= true;
            change = Some(other);
        }
        let name = world.stations.get(&stop.station);
        let name = name.map_or("gone", |station| station.name.as_str());
        let text = format!("{}. {name}", index + 1);
        ui.text(row, &text, 15.0, PAPER, Align::Left);
    }
    area.row(6.0);
    let running = train.running;
    let standing = matches!(train.doing, Doing::Standing { .. });
    let routed = train.route.len() >= 2;
    let mut row = area.row(30.0);
    let adding = game.route.is_some();
    if ui.button(row.column(98.0), "Add stops", adding) {
        game.route = (!adding).then(|| (id, stops.clone()));
    }
    row.column(6.0);
    let mut order = None;
    if routed {
        let label = if running { "Stop" } else { "Start" };
        if ui.button(row.column(84.0), label, !running) {
            order = Some(Command::SetRunning {
                train: id,
                running: !running,
            });
        }
    } else {
        ui.disabled(row.column(84.0), "Start");
    }
    row.column(6.0);
    if standing {
        if ui.button(row.column(100.0), "Sell", false) {
            order = Some(Command::SellTrain(id));
        }
    } else {
        ui.disabled(row.column(100.0), "Sell");
    }
    if let Some(stops) = change {
        game.route = Some((id, stops));
        game.set_route(id);
    }
    if let Some(order) = order {
        game.give(order);
    }
    closed
}

/// The list of trains at the right.
fn trains(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    if world.trains.is_empty() {
        return;
    }
    let shown = world
        .trains
        .len()
        .min(((ui.size.y - 260.0) / 42.0) as usize);
    let width = 268.0;
    let height = 38.0 + 42.0 * shown as f32;
    let panel = Area::new(ui.size.x - width - 12.0, 66.0, width, height);
    ui.panel(panel);
    let mut area = panel.inset(8.0);
    let mut head = area.row(24.0);
    ui.text(head.right(100.0), "this year", 13.0, FADED, Align::Right);
    ui.text(head, "Trains", 16.0, BRASS, Align::Left);
    let mut picked = None;
    // The newest first when they do not all fit.
    for (id, train) in world.trains.iter().rev().take(shown) {
        let mut row = area.row(42.0);
        row.size.y = 38.0;
        let on = game.chosen == Some(Chosen::Train(*id));
        let hot = row.contains(ui.pointer);
        if on || hot {
            ui.fill(row, 5.0, if on { 0x4a4a3a } else { 0x36424a }, 1.0);
        }
        if ui.take(row) {
            picked = Some(*id);
        }
        let mut row = row.inset(3.0);
        row.column(3.0);
        let profit = train.year.profit();
        let color = if profit < 0 { RED } else { GREEN };
        ui.text(row.right(80.0), &pounds(profit), 16.0, color, Align::Right);
        ui.text(row.row(17.0), &train.name, 15.0, PAPER, Align::Left);
        let (doing, color) = status(world, train);
        let color = if color == GREEN { FADED } else { color };
        ui.text(row.row(15.0), &doing, 12.0, color, Align::Left);
    }
    if let Some(id) = picked {
        let train = &world.trains[&id];
        let (leg, along) = train.locate(&world.network, train.front);
        let at = world.network.segments[&leg.segment].path.at(along).0;
        game.camera.wanted = (at, game.camera.wanted.1.min(420.0));
        game.take_tool(Tool::Look);
        game.chosen = Some(Chosen::Train(id));
        game.route = None;
    }
}

/// What to do first, ticked off as it is done.
fn first_steps(ui: &mut Ui, game: &Game, options: &mut Options) {
    let world = &game.session.world;
    if game.chosen.is_some() || world.outcome != Outcome::Open {
        return;
    }
    let paid = world.books.iter().any(|year| year.income() > 0);
    let serves = |makes: bool| {
        world.stations.values().any(|station| {
            let (made, takes) = world.trade(station);
            if makes {
                made.iter().any(|amount| *amount > 0.0)
            } else {
                !takes.is_empty()
            }
        })
    };
    let joined = world.trains.values().any(|train| train.route.len() >= 2);
    let steps = [
        ("Build a station (B) by the iron mine", serves(true)),
        ("Build another by the ironworks", serves(false)),
        (
            "Join them with track (T), piece by piece",
            world.network.segments.len() > world.stations.len() && world.stations.len() > 1,
        ),
        ("Click a station and buy a train", !world.trains.is_empty()),
        ("Click the other station: its route", joined),
        ("Watch it earn, then grow the line", paid),
    ];
    if steps.iter().all(|(_, done)| *done) {
        options.set_hints(false);
        return;
    }
    let panel = Area::new(12.0, 66.0, 300.0, 40.0 + 24.0 * steps.len() as f32);
    ui.panel(panel);
    let mut area = panel.inset(10.0);
    let mut head = area.row(24.0);
    if ui.button(head.right(50.0), "Hide", false) {
        options.set_hints(false);
    }
    ui.text(head, "Your first line", 17.0, BRASS, Align::Left);
    area.row(2.0);
    let current = steps.iter().position(|(_, done)| !done);
    for (index, (text, done)) in steps.iter().enumerate() {
        let mut row = area.row(24.0);
        let mut dot = row.column(18.0);
        dot.at += Vec2::new(1.0, 8.0);
        dot.size = Vec2::splat(9.0);
        ui.fill(dot, 4.5, if *done { GREEN } else { 0x55636a }, 1.0);
        let color = if current == Some(index) { PAPER } else { FADED };
        ui.text(row, text, 15.0, color, Align::Left);
    }
}

fn notices(ui: &mut Ui, game: &Game) {
    let mut y = ui.size.y - 70.0;
    for notice in game.notices.iter().rev() {
        let width = ui.width(&notice.text, 15.0) + 34.0;
        let right = ui.size.x - 12.0 - width;
        // Above the tools where they would meet.
        let low = right < ui.size.x / 2.0 + 260.0;
        if low {
            y = y.min(ui.size.y - 150.0);
        }
        let area = Area::new(right, y - 30.0, width, 28.0);
        ui.fill(area, 6.0, INK, 0.9);
        let mut line = area;
        let mark = line.column(18.0);
        ui.fill(
            Area::new(mark.at.x + 8.0, mark.at.y + 7.0, 4.0, 14.0),
            2.0,
            notice.color,
            1.0,
        );
        ui.text(line, &notice.text, 15.0, PAPER, Align::Left);
        y -= 32.0;
    }
}

/// A panel in the middle.
fn middle(ui: &mut Ui, width: f32, height: f32) -> Area {
    let area = Area {
        at: (ui.size - Vec2::new(width, height)) / 2.0,
        size: Vec2::new(width, height),
    };
    ui.panel(area);
    area.inset(24.0)
}

fn title(ui: &mut Ui, game: &mut Game) {
    let begun = game.session.world.tick > 0 || !game.session.world.network.segments.is_empty();
    let height = if begun || game.has_save { 338.0 } else { 290.0 };
    let mut area = middle(ui, 470.0, height);
    ui.text(area.row(46.0), "RAILHEAD", 44.0, BRASS, Align::Center);
    area.row(8.0);
    let scenario = &game.session.world.scenario;
    let target = format!(
        "make {} of operating profit within {} years.",
        pounds(scenario.target),
        scenario.years
    );
    let capital = format!(
        "It is 1838 and you have {} to build a railway.",
        pounds(scenario.cash)
    );
    for line in [
        capital.as_str(),
        "Find a line through the hills, carry what the country makes,",
        "and do not end up in debt. To win,",
        target.as_str(),
    ] {
        ui.text(area.row(LINE), line, 16.0, PAPER, Align::Center);
    }
    area.row(16.0);
    if begun {
        if ui.button(area.row(40.0), "Back to the game", true) {
            game.page = Page::Play;
        }
        area.row(8.0);
    } else if game.has_save {
        if ui.button(area.row(40.0), "Go on with the saved game", true) {
            game.go_on();
            return;
        }
        area.row(8.0);
    }
    let mut row = area.row(36.0);
    ui.text(row.column(48.0), "Map", 16.0, FADED, Align::Left);
    let mut seed = None;
    if ui.button(row.column(36.0), "-", false) {
        seed = Some(game.seed.saturating_sub(1).max(1));
    }
    ui.text(
        row.column(110.0),
        &game.seed.to_string(),
        20.0,
        PAPER,
        Align::Center,
    );
    if ui.button(row.column(36.0), "+", false) {
        seed = Some(game.seed + 1);
    }
    row.column(12.0);
    if ui.button(row, "Any other map", false) {
        seed = Some(crate::any_seed());
    }
    if let Some(seed) = seed {
        if begun {
            game.save();
        }
        game.show_map(seed);
        return;
    }
    area.row(8.0);
    let label = if begun {
        "Begin anew on this map"
    } else {
        "Begin on this map"
    };
    if ui.button(area.row(40.0), label, !begun && !game.has_save) {
        if begun {
            game.show_map(game.seed);
        }
        game.page = Page::Play;
    }
}

fn help(ui: &mut Ui, game: &mut Game, controls: &Controls, options: &mut Options) {
    let mut area = middle(ui, 640.0, 426.0);
    let mut head = area.row(34.0);
    if ui.button(head.right(80.0), "Close", true) {
        game.page = Page::Play;
    }
    ui.text(head, "How to run a railway", 26.0, BRASS, Align::Left);
    area.row(8.0);
    let key = |action| controls.name(action);
    let lines = [
        "A mine's ore goes to the ironworks, whose ironware sells in the towns. Logs go to the".into(),
        "sawmill, lumber to the towns. People travel between towns.".into(),
        "Towns burn coal, and ironworks that get coal as well make nearly twice the ironware.".into(),
        "Pay grows with distance as the crow flies and falls with time: gentle, straight lines earn.".into(),
        "Steep track costs less to build but slows a heavy train and burns more coal.".into(),
        "A bridge goes from bank to bank in one piece; it costs more the longer and higher it is.".into(),
        "Two trains never share a piece of track. On a single line they meet at stations and loops.".into(),
        String::new(),
        "Drag the map to move it, drag with the right button to turn it, scroll to come nearer.".into(),
        format!(
            "{}{}{}{} move, {} and {} turn. {} pauses, 1, 2 and 3 set the speed.",
            key("north"), key("west"), key("south"), key("east"),
            key("turn_left"), key("turn_right"), key("pause")
        ),
        format!(
            "{} lays track, {} builds a station, {} a passing loop, {} takes track up.",
            key("track"), key("station"), key("loop"), key("remove")
        ),
        format!(
            "{} changes the steepest climb, {} turns a new station, {} drops what is in hand.",
            key("gradient"), key("rotate"), key("cancel")
        ),
        "The game saves itself.".into(),
    ];
    for line in lines {
        ui.text(area.row(LINE), &line, 15.0, PAPER, Align::Left);
    }
    area.row(16.0);
    let mut row = area.row(30.0);
    ui.text(row.column(64.0), "Sound", 15.0, FADED, Align::Left);
    for (label, volume) in [("Off", 0.0), ("Low", 0.3), ("Full", 0.6)] {
        let on = (options.volume() - volume).abs() < 0.05;
        if ui.button(row.column(54.0), label, on) {
            options.set_volume(volume);
        }
        row.column(6.0);
    }
    row.column(20.0);
    let shadows = options.shadows();
    if ui.button(row.column(110.0), "Shadows", shadows) {
        options.set_shadows(!shadows);
    }
    row.column(6.0);
    let hints = options.hints();
    if ui.button(row.column(110.0), "First steps", hints) {
        options.set_hints(!hints);
    }
}

fn end(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    if world.outcome == Outcome::Open || game.acknowledged {
        return;
    }
    let (year, month) = world.date();
    let when = format!("{} {year}", MONTHS[month as usize - 1]);
    let (heading, color, line) = match world.outcome {
        Outcome::Won => (
            "The railway pays",
            GREEN,
            format!("{} of operating profit by {when}.", pounds(world.profit())),
        ),
        Outcome::Bankrupt => (
            "Bankrupt",
            RED,
            format!("The creditors took over in {when}."),
        ),
        _ => (
            "Out of time",
            RED,
            format!(
                "Only {} of operating profit by {when}.",
                pounds(world.profit())
            ),
        ),
    };
    let mut area = middle(ui, 430.0, 210.0);
    ui.covered = true;
    ui.text(area.row(40.0), heading, 32.0, color, Align::Center);
    ui.text(area.row(30.0), &line, 17.0, PAPER, Align::Center);
    area.row(18.0);
    let playing = world.outcome.is_playing();
    let seed = world.seed;
    let mut row = area.row(40.0);
    if playing {
        if ui.button(row.column(185.0), "Play on", true) {
            game.acknowledged = true;
        }
        row.column(12.0);
    }
    if ui.button(row, "Another map", !playing) {
        game.show_map(seed + 1);
    }
}
