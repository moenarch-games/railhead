//! The panels over the map: money, date and target, the tools, what is chosen, the trains, the
//! news, and the pages before and after a game.
use glam::{DVec2, DVec3, Vec2};
use railhead_sim::bridge::SpanKind;
use railhead_sim::build::Works;
use railhead_sim::cargo::{Cargo, PerCargo, Wagon};
use railhead_sim::command::{Command, StationSite};
use railhead_sim::compare::{Comparison, Way};
use railhead_sim::crossing::Crossing;
use railhead_sim::double::Crossover;
use railhead_sim::foresee::Cure;
use railhead_sim::places::{Recipe, Site};
use railhead_sim::scenario::Outcome;
use railhead_sim::service;
use railhead_sim::signal::SignalKind;
use railhead_sim::survey::{MAX_EARTH, Survey};
use railhead_sim::track::{StationId, TrainId};
use railhead_sim::traffic::{Aspect, Bore, Month, sum};
use railhead_sim::train::{Doing, Engine, MAX_WAGONS, Stop, Train, hauls, price_of};
use railhead_sim::tunnel::Through;
use railhead_sim::world::{REACH, World};

use crate::charter;
use crate::controls::Controls;
use crate::game::{
    self, Chosen, EVERY, GRADIENTS, Game, LIFT_STEP, MONTHS, Page, STRETCH, Settings, Tool, front,
    post_at, pounds,
};
use crate::store::Options;
use crate::surveyor;
use crate::traffic::{self, status};
use crate::ui::{Align, Area, BRASS, FADED, GREEN, INK, PAPER, RED, Ui};

/// Height of a line of text in a panel.
const LINE: f32 = 22.0;

/// Draws everything and does what is clicked.
pub fn draw(ui: &mut Ui, game: &mut Game, controls: &Controls, options: &mut Options) {
    let mut above = ui.size.y;
    match game.page {
        Page::Title => title(ui, game),
        Page::Charter => {
            charter::names(ui, game);
            charter::choose(ui, game);
        }
        Page::Help => {
            // Under the help the map stays, but no click reaches it.
            help(ui, game, controls, options);
            ui.covered = true;
        }
        Page::Play => {
            let first = ui.items.len();
            top(ui, game, controls);
            above = tools(ui, game, controls);
            surveyor::panel(ui, game);
            chosen(ui, game);
            trains(ui, game);
            if game.traffic && game.chosen.is_none() {
                traffic_panel(ui, game);
            } else if game.shows_charter && game.chosen.is_none() && game.enquiry.is_none() {
                charter::panel(ui, game);
            } else if options.hints() && game.enquiry.is_none() {
                first_steps(ui, game, options);
            }
            above = warning(ui, game, above);
            end(ui, game);
            // The names lie under the panels, but the panels take the pointer first.
            let panels = ui.items.split_off(first);
            signals(ui, game);
            names(ui, game);
            ui.items.extend(panels);
            beside_pointer(ui, game, above);
        }
    }
    notices(ui, game, above);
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

    let mut goal = bar;
    goal.size.x = (goal.size.x - 456.0).min(460.0);
    charter::top(ui, game, goal);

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
    bar.right(6.0);
    let label = format!("Traffic {}", controls.name("traffic"));
    if ui.button(bar.right(80.0), &label, game.traffic) {
        game.traffic ^= true;
        game.chosen = None;
        game.shows_charter = false;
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

/// The tools, and what can be chosen about the one in hand. Returns the height they begin at.
fn tools(ui: &mut Ui, game: &mut Game, controls: &Controls) -> f32 {
    let entries = [
        (Tool::Look, "Look", "cancel"),
        (Tool::Survey, "Surveyor", "survey"),
        (Tool::Track, "Track", "track"),
        (Tool::Station, "Station", "station"),
        (Tool::Loop, "Loop", "loop"),
        (Tool::Second, "Second track", "second"),
        (Tool::Crossover, "Crossover", "crossover"),
        (Tool::Signal, "Signal", "signal"),
        (Tool::Remove, "Take up", "remove"),
    ];
    let widths = [58.0, 102.0, 76.0, 88.0, 72.0, 122.0, 106.0, 82.0, 92.0];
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
        (Tool::Look, _) => return bar.at.y - 8.0,
        (Tool::Survey, _) => match game.from {
            None => "Click a station or a place, then another: the surveyor shows the ways round, over and through the hills.",
            Some(_) => "Click where the line is to go. Where trains run already it looks for a better way.",
        }
        .to_string(),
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
        (Tool::Second, _) => {
            "Click beside a track, on the side where the second one shall lie. It takes the stations along."
                .to_string()
        }
        (Tool::Crossover, _) => {
            "Click one of two tracks that lie side by side where trains shall change over.".to_string()
        }
        (Tool::Signal, _) => match game.settings.signal {
            SignalKind::Block => {
                "Trains pass it when the block behind it is clear. Click it again to take it away."
            }
            SignalKind::Junction => {
                "Trains pass it only if they can also leave the block behind it: before junctions."
            }
        }
        .to_string(),
        (Tool::Remove, _) => {
            "Click a track or a signal to take it up. Part of its price comes back.".into()
        }
    };
    let choices = choices(game, controls);
    let wide = |choice: &Choice| {
        let options = choice.options.iter();
        ui.width(&choice.label, 14.0)
            + 10.0
            + options
                .map(|(label, _)| ui.width(label, 15.0) + 24.0)
                .sum::<f32>()
            + GAP
    };
    let widths: Vec<f32> = choices.iter().map(wide).collect();
    let rows = rows_of(&widths, ui.size.x - 40.0);
    let widest = rows.iter().map(|row| row.1).fold(0.0, f32::max);
    let extra = CHOICES * rows.len() as f32;
    let width = (ui.width(&hint, 15.0) + 32.0).max(widest + 16.0);
    let top = ui.size.y - 98.0 - extra;
    let mut panel = Area::new((ui.size.x - width) / 2.0, top, width, 34.0 + extra);
    ui.panel(panel);
    let mut choices = choices.into_iter();
    for (count, row_width) in rows {
        let mut row = panel.row(CHOICES).inset(6.0);
        row.column((row.size.x - row_width) / 2.0);
        for choice in choices.by_ref().take(count) {
            let label = row.column(ui.width(&choice.label, 14.0) + 10.0);
            ui.text(label, &choice.label, 14.0, FADED, Align::Left);
            for (label, set) in choice.options {
                let area = row.column(ui.width(&label, 15.0) + 18.0);
                let mut after = game.settings;
                set(&mut after);
                if ui.button(area, &label, after == game.settings) {
                    game.settings = after;
                }
                row.column(6.0);
            }
            row.column(GAP);
        }
    }
    ui.text(panel, &hint, 15.0, PAPER, Align::Center);
    top
}

/// Between two choices, and the height of a row of them.
const GAP: f32 = 14.0;
const CHOICES: f32 = 38.0;

/// How many of the things of these `widths`, one after the other, go into each row of at most `room`,
/// and how wide the row then is without the last gap.
fn rows_of(widths: &[f32], room: f32) -> Vec<(usize, f32)> {
    let mut rows: Vec<(usize, f32)> = Vec::new();
    for width in widths {
        match rows.last_mut() {
            Some((count, all)) if *all + width <= room => {
                *count += 1;
                *all += width;
            }
            _ => rows.push((1, width - GAP)),
        }
    }
    rows
}

/// Something about the tool in hand that can be chosen, and what each choice makes of it.
struct Choice {
    label: String,
    options: Vec<(String, Set)>,
}

type Set = Box<dyn Fn(&mut Settings)>;

fn choices(game: &Game, controls: &Controls) -> Vec<Choice> {
    let key = |label: &str, action: &str| format!("{label}  {}", controls.name(action));
    fn one<T: Copy + 'static>(
        label: String,
        options: &[(&str, T)],
        set: fn(&mut Settings, T),
    ) -> Choice {
        let options = options.iter().map(|(name, value)| {
            let value = *value;
            let set: Set = Box::new(move |all| set(all, value));
            (name.to_string(), set)
        });
        Choice {
            label,
            options: options.collect(),
        }
    }
    match game.tool {
        Tool::Track => vec![
            Choice {
                label: key("Steepest climb", "gradient"),
                options: (0..GRADIENTS.len())
                    .map(|index| {
                        let set: Set = Box::new(move |all| all.gradient = index);
                        (format!("{:.0}%", GRADIENTS[index] * 100.0), set)
                    })
                    .collect(),
            },
            one(
                key("Tracks", "option"),
                &[("Single", false), ("Double", true)],
                |all, double| all.double = double,
            ),
            one(
                key("Other track", "rotate"),
                &[("Over it", Crossing::Over), ("Level", Crossing::Level)],
                |all, crossing| all.crossing = crossing,
            ),
            one(
                key("Hills", "hill"),
                &[
                    ("As it pays", Through::Auto),
                    ("Tunnel", Through::Tunnel),
                    ("No tunnel", Through::Open),
                ],
                |all, through| all.course.through = through,
            ),
            end_height(game, controls),
        ],
        Tool::Second => {
            let part = format!("{STRETCH:.0} m of it");
            vec![one(
                key("How much", "option"),
                &[("The whole line", true), (&part, false)],
                |all, whole| all.whole = whole,
            )]
        }
        Tool::Crossover => vec![one(
            key("Leads", "rotate"),
            &[
                ("Both ways", Crossover::Both),
                ("Away from here", Crossover::Out),
                ("To here", Crossover::In),
            ],
            |all, shape| all.shape = shape,
        )],
        Tool::Signal => {
            let row = format!("Every {EVERY:.0} m");
            vec![
                one(
                    key("Kind", "rotate"),
                    &[
                        ("Block", SignalKind::Block),
                        ("Junction", SignalKind::Junction),
                    ],
                    |all, signal| all.signal = signal,
                ),
                one(
                    key("Place", "option"),
                    &[("One", false), (&row, true)],
                    |all, row| all.row = row,
                ),
            ]
        }
        _ => Vec::new(),
    }
}

/// How far above or below the ground the next piece of track is to end.
fn end_height(game: &Game, controls: &Controls) -> Choice {
    let lift = game.settings.course.lift;
    let by = |step: f64| -> Set {
        let most = MAX_EARTH - 1.0;
        let lift = (lift.unwrap_or(0.0) + step).clamp(-most, most);
        Box::new(move |all| all.course.lift = Some(lift))
    };
    let now = match lift {
        Some(lift) if lift < 0.0 => format!("{:.0} m deep", -lift),
        Some(lift) if lift > 0.0 => format!("{lift:.0} m high"),
        Some(_) => "Level".into(),
        None => "Set".into(),
    };
    Choice {
        label: "Ends".into(),
        options: vec![
            ("As it fits".into(), Box::new(|all| all.course.lift = None)),
            (format!("-  {}", controls.name("lower")), by(-LIFT_STEP)),
            (
                now,
                Box::new(move |all| all.course.lift = Some(lift.unwrap_or(0.0))),
            ),
            (format!("+  {}", controls.name("raise")), by(LIFT_STEP)),
        ],
    }
}

/// What a click here would do or why it cannot, beside the pointer.
fn beside_pointer(ui: &mut Ui, game: &Game, above: f32) {
    let Some((command, plan)) = &game.plan else {
        return;
    };
    let mut lines = Vec::new();
    match plan {
        Err(refusal) => {
            lines.push((refusal.to_string(), RED));
            if let Some(plan) = &game.dear {
                lines.extend(track_lines(&plan.surveys));
            }
        }
        Ok(plan) => {
            let price = match command {
                Command::Remove(_) | Command::RemoveSignal(_) => {
                    format!("{} back", pounds(-plan.price))
                }
                _ => pounds(plan.price),
            };
            lines.push((price, GREEN));
            if !plan.clear.is_empty() {
                let when = "A train is at the points: laid and paid for once it has gone on";
                lines.push((when.into(), BRASS));
            }
            if !matches!(command, Command::BuildStation(_)) {
                lines.extend(track_lines(&plan.surveys));
            }
            if let Some(works) = &plan.works {
                lines.extend(works_lines(&game.session.world, command, works));
            }
        }
    }
    if let Some(compared) = &game.compared {
        lines.extend(compared_lines(compared));
    }
    if let Some(savings) = &game.saves {
        let price = game
            .planned()
            .or(game.dear.as_ref())
            .map_or(0, |plan| plan.price);
        lines.push(surveyor::saved(savings, price));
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
    let room = Vec2::new(ui.size.x, above) - size - 6.0;
    let at = (ui.pointer + Vec2::new(18.0, 18.0)).min(room);
    let mut area = Area { at, size };
    ui.fill(area, 6.0, INK, 0.92);
    area = area.inset(5.0);
    area.column(5.0);
    for (line, color) in lines {
        ui.text(area.row(20.0), &line, 15.0, color, Align::Left);
    }
}

/// What there is to say of new track.
fn track_lines(surveys: &[Survey]) -> Vec<(String, u32)> {
    let mut lines = Vec::new();
    if surveys.is_empty() {
        return lines;
    }
    let most = |of: fn(&Survey) -> f64| surveys.iter().map(of).fold(0.0, f64::max);
    let length: f64 = surveys.iter().map(|survey| survey.path.length()).sum();
    let steepest = most(|survey| survey.profile.steepest()) * 100.0;
    lines.push((format!("{length:.0} m, climbs up to {steepest:.1}%"), PAPER));
    if steepest >= 1.0 {
        let pulls = Engine::ALL.map(|engine| {
            let name = engine.name().replace(" engine", "").to_lowercase();
            format!("{name} {}", hauls(engine, steepest / 100.0))
        });
        let text = format!("Full wagons an engine gets up it: {}", pulls.join(", "));
        lines.push((text, FADED));
    }
    let radii = surveys.iter().map(|survey| survey.path.tightest_radius());
    let radius = radii.fold(f64::INFINITY, f64::min);
    if radius < 600.0 {
        lines.push((format!("Curve of {radius:.0} m slows trains"), FADED));
    }
    let bridges: Vec<_> = surveys.iter().flat_map(|survey| &survey.bridges).collect();
    for bridge in bridges.iter().take(3) {
        let mut kinds: Vec<SpanKind> = bridge.spans.iter().map(|span| span.kind).collect();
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
    if bridges.len() > 3 {
        lines.push((format!("and {} more bridges", bridges.len() - 3), BRASS));
    }
    let bridging = surveys.iter().map(|survey| survey.bridge_price).sum();
    if bridging > 0 {
        let text = format!("{} of it for bridging", pounds(bridging));
        lines.push((text, FADED));
    }
    let tunnels: Vec<_> = surveys.iter().flat_map(|survey| &survey.tunnels).collect();
    for tunnel in tunnels.iter().take(3) {
        let shafts = match tunnel.shafts.len() {
            0 => String::new(),
            1 => ", one shaft".into(),
            count => format!(", {count} shafts"),
        };
        let text = format!(
            "Tunnel of {:.0} m, {:.0} m deep{shafts}",
            tunnel.length(),
            tunnel.depth
        );
        lines.push((text, BRASS));
    }
    let boring = surveys.iter().map(|survey| survey.tunnel_price).sum();
    if boring > 0 {
        let text = format!("{} of it for boring", pounds(boring));
        lines.push((text, FADED));
    }
    let (deepest, highest) = (most(|survey| survey.deepest), most(|survey| survey.highest));
    if deepest > 1.0 || highest > 1.0 {
        let text = format!("Cutting {deepest:.0} m, embankment {highest:.0} m");
        lines.push((text, FADED));
    }
    lines
}

/// What a planned tunnel saves against the ways without one.
fn compared_lines(compared: &Comparison) -> Vec<(String, u32)> {
    let tunnel = &compared.tunnel;
    let against = |name: &str, way: &Way| {
        let (shorter, flatter) = (way.length - tunnel.length, way.climb - tunnel.climb);
        let dearer = tunnel.price - way.price;
        let mut saves = Vec::new();
        if shorter.abs() >= 5.0 {
            let word = if shorter > 0.0 { "shorter" } else { "longer" };
            saves.push(format!("{:.0} m {word}", shorter.abs()));
        }
        if flatter.abs() >= 1.0 {
            let word = if flatter > 0.0 { "less" } else { "more" };
            saves.push(format!("{:.0} m {word} to climb", flatter.abs()));
        }
        if saves.is_empty() {
            saves.push("much the same way".into());
        }
        let price = if dearer >= 0 {
            format!("{} dearer", pounds(dearer))
        } else {
            format!("{} cheaper", pounds(-dearer))
        };
        let color = if dearer < 0 { GREEN } else { PAPER };
        (format!("{name}: {}, {price}", saves.join(", ")), color)
    };
    let mut lines = Vec::new();
    match &compared.over {
        Ok(way) => lines.push(against("Than over the hill", way)),
        Err(_) => lines.push(("Over the hill there is no way".into(), PAPER)),
    }
    match &compared.round {
        Some((way, _)) => lines.push(against("Than round it", way)),
        None => lines.push(("No short way round it".into(), PAPER)),
    }
    lines
}

/// What a plan does to the railway besides laying track.
fn works_lines(world: &World, command: &Command, works: &Works) -> Vec<(String, u32)> {
    let mut lines = Vec::new();
    let before = &world.network.diamonds;
    let is_new = |at: DVec2| before.iter().all(|old| old.at.distance(at) > 1.0);
    let crossings = works.network.diamonds.iter();
    match crossings.filter(|diamond| is_new(diamond.at)).count() {
        0 => {}
        1 => lines.push(("Crosses a track on the level".into(), BRASS)),
        count => lines.push((format!("Crosses {count} tracks on the level"), BRASS)),
    }
    if let Command::PlaceSignal { kind, .. } = command {
        let name = kind.name();
        match works.posts.as_slice() {
            [post] => {
                let node = &works.network.nodes[&post.node];
                let first = node.branches.iter().find(|b| b.ahead == post.ahead);
                let blocks = &works.network.blocks;
                let length: f64 = first.map_or(0.0, |first| {
                    let ids = blocks.around(first.leg.segment).segments.iter();
                    ids.map(|id| works.network.segments[id].length()).sum()
                });
                lines.push((format!("{name}: a block of {length:.0} m"), PAPER));
                if node.signals.iter().flatten().count() < 2 {
                    lines.push(("No train passes it the other way".into(), FADED));
                }
            }
            posts => lines.push((format!("{} signals in a row", posts.len()), PAPER)),
        }
    }
    lines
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

/// Signals seen from afar as dots, round for a block signal and square for a junction signal, and
/// how long trains have waited.
fn signals(ui: &mut Ui, game: &Game) {
    let world = &game.session.world;
    let distance = game.camera.distance;
    let over = |at: DVec2, up: f64| DVec3::new(at.x, world.land.height(at) + up, at.y);
    let is_shown = game.shows_blocks();
    if is_shown || distance > 260.0 {
        // Close by the arms are plain to see.
        let size = if distance > 1_800.0 { 6.0 } else { 9.0 };
        for (post, signal) in world.network.signals() {
            let node = &world.network.nodes[&post.node];
            let at = post_at(&world.network, post);
            let Some(at) = game
                .camera
                .project(DVec3::new(at.x, node.height + 9.0, at.y), ui.size)
            else {
                continue;
            };
            let color = match world.aspect(post) {
                Aspect::Clear => 0x63d06a,
                Aspect::Danger(_) => 0xe8402c,
            };
            let dot = |size: f32| Area {
                at: at - size / 2.0,
                size: Vec2::splat(size),
            };
            let round = match signal.kind {
                SignalKind::Block => 0.5,
                SignalKind::Junction => 0.0,
            };
            ui.fill(dot(size + 3.0), (size + 3.0) * round, INK, 1.0);
            ui.fill(dot(size), size * round, color, 1.0);
            if is_shown && distance < 700.0 {
                let label = Area {
                    at: at + Vec2::new(size, -9.0),
                    size: Vec2::new(40.0, 18.0),
                };
                let number = signal.number.to_string();
                let shade = Area {
                    at: label.at + 1.0,
                    ..label
                };
                ui.text(shade, &number, 14.0, INK, Align::Left);
                ui.text(label, &number, 14.0, PAPER, Align::Left);
            }
        }
    }
    for train in world.trains.values().filter(|train| train.waits()) {
        let seconds = traffic::waited(world, train);
        if !train.locked && (!is_shown || seconds < 5) {
            continue;
        }
        let at = over(front(&world.network, train), 14.0);
        let Some(at) = game.camera.project(at, ui.size) else {
            continue;
        };
        let (text, color) = if train.locked {
            (format!("{} is locked in", train.name), RED)
        } else {
            (format!("waits {seconds} s"), BRASS)
        };
        let size = Vec2::new(ui.width(&text, 13.0) + 12.0, 19.0);
        let area = Area {
            at: at - size * Vec2::new(0.5, 1.0),
            size,
        };
        ui.fill(area, 5.0, color, 0.95);
        ui.text(area, &text, 13.0, INK, Align::Center);
    }
}

/// What the lines carry, how much of their time the trains wait, and where.
fn traffic_panel(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    let lines = traffic::lines(world);
    let queues = traffic::queues(world, 3);
    let waiting = world.trains.values().filter(|train| train.waits()).count();
    let about = match (world.trains.len(), waiting) {
        (0, _) => "No trains yet".to_string(),
        (1, 0) => "One train, not waiting".into(),
        (count, 0) => format!("{count} trains, none waits now"),
        (count, waiting) => format!("{count} trains, {waiting} waiting now"),
    };
    let shown = lines.len().min(5);
    let waits = match queues.len() {
        0 => 0.0,
        count => 30.0 + 26.0 * count as f32,
    };
    let height = 78.0 + 40.0 * shown as f32 + 86.0 + waits + 56.0;
    let (mut area, closed) = side_panel(ui, height, "Traffic", &about);
    for line in lines.iter().take(shown) {
        let mut row = area.row(40.0);
        ui.text(row.row(18.0), &line.name, 14.0, PAPER, Align::Left);
        let share = line.sum.waiting();
        let trains = match line.trains.len() {
            1 => "1 train".to_string(),
            count => format!("{count} trains"),
        };
        let mut row = row.row(16.0);
        ui.text(
            row.right(92.0),
            &format!("{:.0}% waiting", share * 100.0),
            13.0,
            busy(share),
            Align::Right,
        );
        let text = format!(
            "{trains}, {:.0} units, {} a month",
            line.carried(),
            pounds(line.profit())
        );
        ui.text(row, &text, 13.0, FADED, Align::Left);
    }
    area.row(4.0);
    let months = traffic::carried(world);
    let label = "Units delivered, month by month";
    ui.text(area.row(LINE), label, 14.0, BRASS, Align::Left);
    bars(ui, area.row(56.0), &months);
    if !queues.is_empty() {
        area.row(8.0);
        let label = "Where trains wait longest";
        ui.text(area.row(LINE), label, 14.0, BRASS, Align::Left);
    }
    let mut picked = None;
    for queue in &queues {
        let mut row = area.row(26.0);
        row.size.y = 23.0;
        if row.contains(ui.pointer) {
            ui.fill(row, 4.0, 0x36424a, 1.0);
        }
        if ui.take(row) {
            picked = Some(queue.node);
        }
        let seconds = format!("{} s", queue.seconds);
        ui.text(row.right(60.0), &seconds, 14.0, PAPER, Align::Right);
        ui.text(row, &queue.name, 14.0, PAPER, Align::Left);
    }
    area.row(6.0);
    let worst = lines
        .iter()
        .max_by(|a, b| a.sum.waiting().total_cmp(&b.sum.waiting()));
    let advice = if let Some(line) = worst.filter(|line| line.sum.waiting() > 0.25) {
        [
            "Trains stand still much of their time.",
            if !line.is_double {
                "A second track and signals let more by."
            } else if world.network.signals().next().is_none() {
                "Signals let them follow each other."
            } else {
                "More signals may help, or fewer trains."
            },
        ]
    } else {
        [
            "On the map: red is held by a train, amber",
            "closed with it, other colours are free.",
        ]
    };
    for text in advice {
        ui.text(area.row(19.0), text, 13.0, FADED, Align::Left);
    }
    if let Some(at) = picked.and_then(|id| Some(world.network.nodes.get(&id)?.at)) {
        game.camera.wanted = (at, game.camera.wanted.1.min(500.0));
    }
    if closed {
        game.traffic = false;
    }
}

/// The colour of a share of time spent waiting.
fn busy(share: f64) -> u32 {
    match share {
        ..0.12 => GREEN,
        ..0.3 => BRASS,
        _ => RED,
    }
}

/// A column for each month, as high as what it brought and coloured by the waiting in it.
fn bars(ui: &mut Ui, mut area: Area, months: &[Month]) {
    let most = months.iter().map(|month| month.carried).max().unwrap_or(0);
    let labels = area.row(14.0);
    let text = format!("most: {most}");
    ui.text(labels, &text, 12.0, FADED, Align::Right);
    let width = area.size.x / railhead_sim::traffic::REMEMBERED as f32;
    for month in months {
        let slot = area.column(width);
        let high = slot.size.y * month.carried as f32 / most.max(1) as f32;
        let bar = Area {
            at: slot.at + Vec2::new(1.0, slot.size.y - high.max(2.0)),
            size: Vec2::new(width - 3.0, high.max(2.0)),
        };
        ui.fill(bar, 2.0, busy(month.waiting()), 1.0);
    }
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
        let growth = site.growth().sum() * 100.0;
        let does = if growth.abs() < 0.05 {
            does
        } else {
            format!("{does}, {growth:+.1}% a month")
        };
        let does = match charter::tag(world, index) {
            Some(tag) if does.is_empty() => tag,
            Some(tag) => format!("{does}, {tag}"),
            None => does,
        };
        tags.push((at, Chosen::Site(index), site.name.clone(), does));
    }
    let named = world.scenario.charter.places();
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
        let is_named = matches!(what, Chosen::Site(index) if named.contains(&index));
        let shown = if is_named && !on { BRASS } else { ink };
        let mut rows = area;
        ui.text(rows.row(21.0), &name, 15.0, shown, Align::Center);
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
                _ => format!("{}, {:.0} people", site.kind.name(), site.population()),
            };
            let mut lines = Vec::new();
            if let Some((cargo, amount)) = site.makes() {
                let sends = format!("Sends {amount:.0} {} a month", lower(cargo));
                lines.push((sends, PAPER));
            }
            if site.rich > 1.05 {
                let text = format!("Rich: {:.1} times what others send", site.rich);
                lines.push((text, BRASS));
            }
            lines.extend(service_lines(site));
            match site.kind.recipe() {
                Some(recipe) => lines.extend(recipe_lines(recipe, &site.stock)),
                None if site.kind.takes().is_empty() => {}
                None => lines.push((format!("Takes {}", list(site.kind.takes())), FADED)),
            }
            lines.push(("A station within 330 m serves it.".into(), FADED));
            let height = 86.0 + LINE * lines.len() as f32;
            let (mut area, closed) = side_panel(ui, height, &site.name, &about);
            for (line, color) in lines {
                ui.text(area.row(LINE), &line, 15.0, color, Align::Left);
            }
            closed
        }
        Some(Chosen::Station(id)) if world.stations.contains_key(&id) => station(ui, game, id),
        Some(Chosen::Train(id)) if world.trains.contains_key(&id) => train(ui, game, id),
        Some(Chosen::Tunnel(bore)) if world.tunnel(bore).is_some() => tunnel(ui, game, bore),
        // It was sold or taken up.
        Some(_) => true,
    };
    if closed {
        game.chosen = None;
        game.route = None;
    }
}

fn lower(cargo: Cargo) -> String {
    cargo.name().to_lowercase()
}

/// How a place is served, and what that makes of it.
fn service_lines(site: &Site) -> Vec<(String, u32)> {
    let served = &site.service;
    let percent = |share: f64| format!("{:+.1}%", share * 100.0);
    let color = |share: f64| if share < 0.0 { RED } else { GREEN };
    let growth = site.growth();
    let mut lines = Vec::new();
    if let Some((_, amount)) = site.makes() {
        let enough = service::ENOUGH * 100.0;
        if served.fetched() > 0.0 {
            let fetched = served.fetched();
            let share = (fetched / amount.max(1.0)).min(1.0) * 100.0;
            let change = percent(growth.fetched);
            let text = format!("Trains fetch {fetched:.0} of it, {share:.0}%: {change} a month");
            lines.push((text, color(growth.fetched)));
            lines.push((
                format!("It sends more if over {enough:.0}% is fetched."),
                FADED,
            ));
        } else {
            lines.push(("No train fetches any of it yet".into(), FADED));
        }
    }
    for cargo in site.wants() {
        let (gets, need) = (served.brought(*cargo), service::need(site.population()));
        let text = format!("{}: gets {gets:.0} of {need:.0} it wants", cargo.name());
        let more = growth.goods[cargo.index()];
        if more > 0.0 {
            lines.push((format!("{text}: {}", percent(more)), GREEN));
        } else {
            lines.push((text, FADED));
        }
    }
    let since = served.custom - 1.0;
    if since.abs() >= 0.01 {
        let text = format!("In all {} since the railway came", percent(since));
        lines.push((text, color(since)));
    }
    lines
}

/// What an industry makes of deliveries, and what it has kept of them.
fn recipe_lines(recipe: Recipe, stock: &PerCargo) -> Vec<(String, u32)> {
    let mut lines = vec![format!(
        "Makes {} from {}, {:.1} of each",
        lower(recipe.makes),
        lower(recipe.from),
        recipe.share
    )];
    if let Some(helper) = recipe.with {
        lines.push(format!(
            "With {:.1} {} to each it makes {:.1}",
            helper.each,
            lower(helper.cargo),
            helper.share
        ));
        lines.push(format!(
            "{} in store: {:.0}",
            helper.cargo.name(),
            stock[helper.cargo.index()]
        ));
    }
    lines.into_iter().map(|line| (line, PAPER)).collect()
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
    let height = 86.0 + LINE * lines.len() as f32 + 226.0;
    let (mut area, closed) = side_panel(ui, height, &station.name, &about);
    for (line, color) in lines {
        ui.text(area.row(LINE), &line, 15.0, color, Align::Left);
    }
    area.row(10.0);
    ui.text(area.row(LINE), "Buy a train here", 16.0, BRASS, Align::Left);
    area.row(4.0);
    if let Some(engine) = engines(ui, area.row(28.0), game.engine) {
        game.engine = engine;
    }
    let about = engine_line(game.engine);
    ui.text(area.row(22.0), &about, 13.0, FADED, Align::Left);
    area.row(8.0);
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
    let price = price_of(game.engine, &vec![game.wagon; game.wagons]);
    let label = format!("Buy for {}", pounds(price));
    let row = area.row(32.0);
    if world.cash < price {
        ui.disabled(row, &label);
    } else if ui.button(row, &label, true) {
        game.buy(id);
    }
    closed
}

/// The engines to choose from; returns the one that was clicked.
fn engines(ui: &mut Ui, mut row: Area, chosen: Engine) -> Option<Engine> {
    let mut picked = None;
    for engine in Engine::ALL {
        let name = engine.name().trim_end_matches(" engine");
        if ui.button(row.column(94.0), name, engine == chosen) {
            picked = Some(engine);
        }
        row.column(6.0);
    }
    picked
}

/// What an engine is good for and costs.
fn engine_line(engine: Engine) -> String {
    let good = match engine {
        Engine::Tank => "Does for most",
        Engine::Goods => "Strong, slow, thrifty",
        Engine::Express => "Fast, burns more",
    };
    format!(
        "{good}: {:.0} km/h, {}, {} a month",
        engine.top_speed() * 3.6,
        pounds(engine.price()),
        pounds(engine.upkeep())
    )
}

/// What the last load of a train was paid and why, against what its steam cost.
fn trip_lines(world: &World, train: &Train) -> Vec<(String, u32)> {
    let Some(trip) = &train.trip else {
        return vec![("Nothing delivered yet".into(), FADED)];
    };
    let speed = trip.distance / trip.seconds.max(1.0) * 3.6;
    let share = trip.cargo.promptness(trip.distance, trip.seconds) - 1.0;
    let why = match share {
        share if share > 0.01 => (format!("{:+.0}% for speed", share * 100.0), GREEN),
        share if share < -0.01 => (format!("{:+.0}%, late", share * 100.0), BRASS),
        _ => ("the full fare".into(), PAPER),
    };
    let mut lines = vec![
        (
            format!(
                "Last load: {} {} for {}",
                trip.units,
                lower(trip.cargo),
                pounds(trip.paid)
            ),
            PAPER,
        ),
        (
            format!("{speed:.0} km/h as the crow flies: {}", why.0),
            why.1,
        ),
        (
            format!("Steam there and back: {}", pounds(trip.steam)),
            if trip.steam * 4 > trip.paid {
                RED
            } else {
                PAPER
            },
        ),
    ];
    // Where it was brought: from the stop that sends it to the one that takes it.
    let serves = |stop: Option<&Stop>| {
        let station = world.stations.get(&stop?.station)?;
        Some(station.serves.as_slice())
    };
    if let (Some(from), Some(to)) = (serves(train.route.first()), serves(train.route.get(1))) {
        let line = |ends| charter::trip_line(world, trip, ends);
        lines.extend(line([from, to]).or_else(|| line([to, from])));
    }
    lines
}

/// What a train of `engine` and `count` wagons would do on the route, for the player to compare.
fn forecast_line(world: &World, train: &Train, engine: Engine, count: usize) -> Option<String> {
    let kind = *train.wagons.first()?;
    let [from, to] = [train.route.first()?, train.route.get(1)?].map(|stop| stop.station);
    let cargo = train.trip.map(|trip| trip.cargo).or_else(|| {
        let all = Cargo::ALL.into_iter();
        all.into_iter().find(|cargo| kind.carries(*cargo))
    })?;
    let distance = world
        .stations
        .get(&from)?
        .at
        .distance(world.stations.get(&to)?.at);
    let journey = world
        .course(from, to)?
        .journey(engine, &vec![kind; count], cargo, distance);
    let steam = journey.there.steam + journey.back.steam;
    Some(format!(
        "Full: {:.0} s there, {} for {} of steam",
        journey.there.seconds,
        pounds(journey.paid),
        pounds(steam)
    ))
}

fn train(ui: &mut Ui, game: &mut Game, id: TrainId) -> bool {
    let world = &game.session.world;
    let train = &world.trains[&id];
    let (units, room) = train.fill();
    let kind = train.wagons.first().map_or("wagons", |kind| kind.plural());
    let about = format!(
        "{}, {} {kind}, {units} of {room} units",
        train.engine.name(),
        train.wagons.len()
    );
    let editing = game.route.as_ref().filter(|(of, _)| *of == id);
    let stops: Vec<Stop> = editing.map_or_else(|| train.route.clone(), |(_, stops)| stops.clone());
    // In a station it has nowhere to turn back to.
    let waits = train.waits() && train.standing_at().is_none();
    let extra = if waits { 36.0 } else { 0.0 };
    let trip = trip_lines(world, train);
    let height =
        226.0 + LINE * (1.0 + trip.len() as f32) + 134.0 + extra + 30.0 * stops.len().max(1) as f32;
    let (mut area, closed) = side_panel(ui, height, &train.name, &about);
    let (mut doing, color) = status(world, train);
    if game.leaving.contains(&id) {
        doing = format!("{doing}, to be sold there");
    }
    ui.text(area.row(LINE), &doing, 15.0, color, Align::Left);
    let mut speed = format!("{:.0} km/h", train.speed * 3.6);
    if !world.underground(id).is_empty() {
        speed.push_str(", in a tunnel");
    }
    let mut row = area.row(LINE);
    let is_followed = game.follow == Some(id);
    let mut follow = None;
    if ui.button(row.right(76.0), "Follow", is_followed) {
        follow = Some((!is_followed).then_some(id));
    }
    ui.text(row, &speed, 15.0, PAPER, Align::Left);
    for (label, account) in [("This year", &train.year), ("In all", &train.total)] {
        let text = format!(
            "{label}: {} earned, {} spent",
            pounds(account.earned),
            pounds(account.spent)
        );
        ui.text(area.row(LINE), &text, 15.0, PAPER, Align::Left);
    }
    let (all, months) = sum(&train.months, 12);
    let (all, months) = if months == 0 {
        (train.month, 1)
    } else {
        (all, months)
    };
    let carried = f64::from(all.carried) / months as f64;
    let share = all.waiting();
    let text = format!(
        "{carried:.0} units a month, waits {:.0}% of its time",
        share * 100.0
    );
    let color = if share < 0.12 { PAPER } else { busy(share) };
    ui.text(area.row(LINE), &text, 15.0, color, Align::Left);
    for (line, color) in trip {
        ui.text(area.row(LINE), &line, 15.0, color, Align::Left);
    }
    let mut order = None;
    if waits {
        area.row(6.0);
        let mut row = area.row(30.0);
        if ui.button(row.column(110.0), "Turn back", train.locked) {
            order = Some(Command::TurnBack(id));
        }
        row.column(6.0);
        if train.locked && ui.button(row.column(120.0), "Lift it off", false) {
            order = Some(Command::SellTrain(id));
        }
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
    let mut leaves = game.leaving.contains(&id);
    if standing {
        if ui.button(row.column(100.0), "Sell", false) {
            order = Some(Command::SellTrain(id));
        }
    } else if ui.button(row.column(100.0), "Sell at stop", leaves) {
        // It is sold once it stands in a station, unless one thinks better of it.
        leaves ^= true;
    }
    area.row(8.0);
    // What it has, or is to have, unless something else is looked at.
    let (engine, wagons) = train.make();
    let looked = game.refit.filter(|(of, ..)| *of == id);
    let (_, new, count) = looked.unwrap_or((id, engine, wagons.len()));
    let mut look = None;
    if let Some(engine) = engines(ui, area.row(28.0), new) {
        look = Some((id, engine, count));
    }
    area.row(4.0);
    let mut row = area.row(28.0);
    if ui.button(row.column(28.0), "-", false) {
        look = Some((id, new, (count - 1).max(1)));
    }
    ui.text(
        row.column(94.0),
        &format!("{count} wagons"),
        15.0,
        PAPER,
        Align::Center,
    );
    if ui.button(row.column(28.0), "+", false) {
        look = Some((id, new, (count + 1).min(MAX_WAGONS)));
    }
    row.column(8.0);
    let kind = wagons.first().copied().unwrap_or(game.wagon);
    let refit = Command::Refit {
        train: id,
        engine: new,
        wagons: vec![kind; count],
    };
    if (new, count) == (engine, wagons.len()) {
        let text = match train.ordered {
            Some(_) => "at the next station",
            None => "as it is",
        };
        ui.text(row, text, 14.0, FADED, Align::Left);
    } else {
        match world.plan(&refit) {
            Ok(plan) => {
                let label = match plan.price {
                    price if price < 0 => format!("Change, {} back", pounds(-price)),
                    price => format!("Change for {}", pounds(price)),
                };
                if ui.button(row, &label, true) {
                    order = Some(refit);
                }
            }
            Err(_) => ui.disabled(row, "Too expensive"),
        }
    }
    if let Some(line) = forecast_line(world, train, new, count) {
        ui.text(area.row(LINE), &line, 13.0, FADED, Align::Left);
    }
    if let Some(look) = look {
        game.refit = Some(look);
    }
    if let Some(stops) = change {
        game.route = Some((id, stops));
        game.set_route(id);
    }
    if let Some(order) = order {
        game.give(order);
    }
    game.leaving.retain(|other| *other != id);
    if leaves {
        game.leaving.push(id);
    }
    if let Some(follow) = follow {
        game.set_follow(follow);
    }
    closed
}

/// A tunnel, and the trains in it.
fn tunnel(ui: &mut Ui, game: &mut Game, bore: Bore) -> bool {
    let world = &game.session.world;
    let tunnel = world.tunnel(bore).expect("it was just found");
    let segment = &world.network.segments[&bore.segment];
    let inside = world.trains_in(bore);
    let mut lines = vec![format!("{:.0} m under the ground at most", tunnel.depth)];
    let height = |along: f64| segment.profile.height(along);
    let slope = (height(tunnel.to) - height(tunnel.from)).abs() / tunnel.length();
    lines.push(format!("Climbs {:.1}%", slope * 100.0));
    lines.push(match tunnel.shafts.len() {
        0 => "No shafts".into(),
        1 => "One shaft lets the smoke out".into(),
        count => format!("{count} shafts let the smoke out"),
    });
    if inside.is_empty() {
        lines.push("No train in it".into());
    }
    let about = format!("{:.0} m long", tunnel.length());
    let height = 86.0 + LINE * lines.len() as f32 + 34.0 * inside.len() as f32;
    let (mut area, closed) = side_panel(ui, height, "Tunnel", &about);
    for line in lines {
        ui.text(area.row(LINE), &line, 15.0, PAPER, Align::Left);
    }
    let mut picked = None;
    for id in inside {
        let train = &world.trains[&id];
        let (doing, _) = status(world, train);
        let mut row = area.row(34.0);
        row.size.y = 28.0;
        if ui.button(row, &format!("{}: {doing}", train.name), false) {
            picked = Some(id);
        }
    }
    if picked.is_some() {
        game.choose(picked.map(Chosen::Train));
        game.set_follow(picked);
    }
    closed
}

/// The list of trains at the right.
fn trains(ui: &mut Ui, game: &mut Game) {
    let world = &game.session.world;
    if world.trains.is_empty() {
        return;
    }
    // Under them stands what is told of them.
    let below = if game.lookout.jam().is_some() {
        340.0
    } else {
        260.0
    };
    let shown = world
        .trains
        .len()
        .min(((ui.size.y - below) / 42.0) as usize);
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
        game.show_train(id);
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
        ("Ask the surveyor (P), or build a station (B)", serves(true)),
        ("Join the iron mine and the ironworks", serves(false)),
        (
            "By hand: track (T), piece by piece",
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

/// Trains that will lock each other in, or have: it stands over the tools, clear of them and of the panels, for
/// as long as nothing is done about it. Returns the height it begins at.
fn warning(ui: &mut Ui, game: &mut Game, above: f32) -> f32 {
    const WIDEST: f32 = 560.0;
    let Some(jam) = game.lookout.jam() else {
        return above;
    };
    let trains = &game.session.world.trains;
    let train = jam.cure.as_ref().and_then(Cure::train);
    let train = train.filter(|id| trains.contains_key(id));
    let undoes = match &jam.cure {
        Some(cure @ (Cure::Unsign(_) | Cure::Reroute(..))) => cure.commands(),
        _ => Vec::new(),
    };
    let [who, cure] = game::warning(game, jam);
    let mut lines: Vec<(String, u32)> = Vec::new();
    lines.extend(
        wrapped(ui, &who, WIDEST)
            .into_iter()
            .map(|line| (line, PAPER)),
    );
    lines.push((cure, BRASS));
    let button = match undoes.len() {
        _ if matches!(jam.cure, Some(Cure::Reroute(..))) => Some("Give it back".into()),
        0 => train.map(|id| format!("Show {}", trains[&id].name)),
        1 => Some("Take it away".into()),
        _ => Some("Take them away".into()),
    };
    let room = button
        .as_ref()
        .map_or(0.0, |label| ui.width(label, 15.0) + 30.0);
    let widest = lines.iter().enumerate().map(|(index, (line, _))| {
        let beside = if index + 1 == lines.len() { room } else { 0.0 };
        ui.width(line, 15.0) + beside
    });
    let width = widest.fold(0.0, f32::max) + 34.0;
    let height = 16.0 + 24.0 * lines.len() as f32;
    let low = above.min(ui.size.y - 64.0) - 8.0;
    let area = Area::new(ui.size.x - 12.0 - width, low - height, width, height);
    ui.panel(area);
    ui.fill(
        Area::new(area.at.x + 8.0, area.at.y + 10.0, 4.0, height - 20.0),
        2.0,
        RED,
        1.0,
    );
    let mut rest = area.inset(8.0);
    rest.column(12.0);
    let last = lines.len() - 1;
    let mut is_shown = false;
    for (index, (line, color)) in lines.into_iter().enumerate() {
        let mut row = rest.row(24.0);
        if index == last
            && let Some(label) = &button
        {
            is_shown = ui.button(row.right(room - 8.0), label, false);
        }
        ui.text(row, &line, 15.0, color, Align::Left);
    }
    if is_shown {
        for command in undoes {
            game.give(command);
        }
        if let Some(id) = train {
            game.show_train(id);
        }
    }
    area.at.y
}

/// `text` in lines no wider than `most`.
fn wrapped(ui: &Ui, text: &str, most: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("there is one");
        let longer = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || ui.width(&longer, 15.0) <= most {
            *line = longer;
        } else {
            lines.push(word.to_string());
        }
    }
    lines
}

fn notices(ui: &mut Ui, game: &Game, above: f32) {
    let mut y = ui.size.y - 70.0;
    for notice in game.notices.iter().rev() {
        let width = ui.width(&notice.text, 15.0) + 34.0;
        let right = ui.size.x - 12.0 - width;
        // Above the tools where they would meet.
        let low = right < ui.size.x / 2.0 + 260.0;
        if low {
            y = y.min(above.min(ui.size.y - 138.0) - 12.0);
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
    let capital = format!(
        "It is 1838 and you have {} to build a railway.",
        pounds(scenario.cash)
    );
    for line in [
        capital.as_str(),
        "Find a line through the hills, carry what the country makes,",
        "and do not end up in debt. The map decides which charters",
        "the company is offered, and you which one it takes.",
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
        game.show_charters();
    }
}

fn help(ui: &mut Ui, game: &mut Game, controls: &Controls, options: &mut Options) {
    let mut area = middle(ui, 690.0, 712.0);
    let mut head = area.row(34.0);
    if ui.button(head.right(80.0), "Close", true) {
        game.page = Page::Play;
    }
    ui.text(head, "How to run a railway", 26.0, BRASS, Align::Left);
    area.row(8.0);
    let key = |action| controls.name(action);
    let lines = [
        "The company has one charter to meet, shown at the top with whether it is on course. Click it for more.".into(),
        "A mine's ore goes to the ironworks, whose ironware sells in the towns. Logs go to the".into(),
        "sawmill, lumber to the towns. People travel between towns.".into(),
        "Towns burn coal, and ironworks that get coal as well make nearly twice the ironware.".into(),
        "A place sends more each month if trains fetch over 40% of what it has, else less.".into(),
        "Towns also grow with the lumber, ironware and coal they get, and then more people travel.".into(),
        "Pay grows with distance as the crow flies. People pay for speed and do not wait long: send short,".into(),
        "fast trains often. Ore, coal and logs can wait: send long ones.".into(),
        "Steep track costs less to build but burns steam on every trip and slows a heavy train. A goods".into(),
        "engine climbs with a long train; an express needs straight, gentle track to earn its price.".into(),
        "A bridge goes from bank to bank in one piece; it costs more the longer and higher it is.".into(),
        "A hill too high for a cutting is bored through, if that pays: dear, but shorter and flatter.".into(),
        "A range crosses the map; beyond it wait a rich colliery and a crowded town. Round, over or through?".into(),
        format!(
            "{} asks the surveyor for the ways between two places, or for a better one where trains run.",
            key("survey")
        ),
        "Two trains never share a piece of track. On a single line they meet at stations and loops.".into(),
        "A second track gives each way its own, for a place that outgrew its line. Signals divide it: trains".into(),
        "follow each other, one to a block. A signal faces one way and closes the track to the other.".into(),
        "Before a junction use a junction signal: it holds a train until it can also leave the block.".into(),
        String::new(),
        "Drag the map to move it, drag with the right button to turn it, scroll to come nearer.".into(),
        format!(
            "{}{}{}{} move, {} and {} turn. {} pauses, 1, 2 and 3 set the speed.",
            key("north"), key("west"), key("south"), key("east"),
            key("turn_left"), key("turn_right"), key("pause")
        ),
        format!(
            "{} lays track, {} builds a station, {} a passing loop, {} takes track up, {} places signals.",
            key("track"), key("station"), key("loop"), key("remove"), key("signal")
        ),
        format!(
            "{} lays a second track, {} joins two tracks, {} shows the traffic and the blocks.",
            key("second"), key("crossover"), key("traffic")
        ),
        format!(
            "{} changes the steepest climb, {} and {} the other choices, {} drops what is in hand.",
            key("gradient"), key("rotate"), key("option"), key("cancel")
        ),
        format!(
            "{} says how track passes hills, {} and {} end it lower or higher. {} follows a train.",
            key("hill"), key("lower"), key("raise"), key("follow")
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
    let (met, told) = charter::ending(world, world.outcome == Outcome::Won);
    let (heading, color, line) = match world.outcome {
        Outcome::Won => (met, GREEN, format!("{told} by {when}.")),
        Outcome::Bankrupt => (
            "Bankrupt",
            RED,
            format!("The creditors took over in {when}."),
        ),
        _ => ("Out of time", RED, format!("{told} by {when}.")),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Item;

    /// What a game with `tool` in hand draws on a page of `size`, but for marks over the map.
    fn page(tool: Tool, size: Vec2) -> Ui {
        let mut game = Game::new(1);
        game.page = Page::Play;
        game.tool = tool;
        let mut ui = Ui::new(size, 1.0, Vec2::ZERO, false);
        tools(&mut ui, &mut game, &Controls::default());
        ui
    }

    #[test]
    fn the_tools_and_their_choices_stay_on_the_page() {
        let all = [
            Tool::Look,
            Tool::Survey,
            Tool::Track,
            Tool::Station,
            Tool::Loop,
            Tool::Second,
            Tool::Crossover,
            Tool::Signal,
            Tool::Remove,
        ];
        for width in [1080.0, 1280.0, 1920.0] {
            for tool in all {
                let ui = page(tool, Vec2::new(width, 720.0));
                for item in &ui.items {
                    let (left, right) = match item {
                        Item::Rect { position, size, .. } => (position.x, position.x + size.x),
                        Item::Glyph { pen, size, .. } => (pen.x, pen.x + size / 2.0),
                    };
                    assert!(
                        left >= 0.0 && right <= width,
                        "{tool:?} at {width}: {left} to {right}"
                    );
                }
            }
        }
    }

    #[test]
    fn rows_hold_as_much_as_there_is_room_for() {
        let widths = [100.0, 200.0, 150.0];
        assert_eq!(rows_of(&widths, 1000.0), [(3, 450.0 - GAP)]);
        assert_eq!(
            rows_of(&widths, 300.0),
            [(2, 300.0 - GAP), (1, 150.0 - GAP)]
        );
        assert_eq!(rows_of(&[], 300.0), []);
    }
}
