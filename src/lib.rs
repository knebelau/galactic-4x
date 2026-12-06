//! Galactic 4X – MoO2-inspirierter 4X-Weltraumstrategie-Prototyp.
//!
//! Diese Lib enthält die gesamte Spiellogik (Zustand, Zeichnen, Klicks).
//! Der dünne Binary-Einstieg in `main.rs` ruft nur `run()` auf.

pub mod combat;
pub mod galaxy;
pub mod models;
pub mod rng;
pub mod ui;

use combat::{CombatResult, CombatShip, CombatState, WeaponKind, GRID_H, GRID_W};
use galaxy::Galaxy;
use macroquad::prelude::*;
use models::*;
use ui::{
    draw_bar, draw_button, draw_circle_button, draw_centered_text, draw_kv_row, draw_panel,
    draw_section_header, draw_text_shadow, text_width, Button, CYAN, GOLD, GOLD_DIM, GREEN,
    PANEL_BORDER, RED, TEXT, TEXT_DIM,
};

const TOP_BAR_H: f32 = 46.0;
const RIGHT_PANEL_W: f32 = 330.0;
const MAP_PADDING: f32 = 46.0;
const SYSTEM_CLICK_RADIUS: f32 = 24.0;
const STAR_RADIUS: f32 = 9.0;
const STAR_GLOW_RADIUS: f32 = 17.0;
const COMBAT_TILE: f32 = 56.0;
/// Sensorreichweite (normalisiert) bei Ankunft ohne Scout – knapp unter dem
/// minimalen Systemabstand (0.17), damit nur das Zielsystem bekannt wird.
const SENSOR_RADIUS_LOCAL: f32 = 0.14;
/// Erhoehte Sensorreichweite, wenn die ankommende Flotte einen Scout traegt.
const SENSOR_RADIUS_SCOUT: f32 = 0.32;
#[cfg(not(target_arch = "wasm32"))]
/// Dateiname des nativen Spielstands (F5/F9).
const SAVE_FILE: &str = "savegame.g4x";
/// Alle Fraktionen in Reihenfolge (Spieler zuerst).
const ALL_FACTIONS: [Faction; 4] = [Faction::Player, Faction::Ai, Faction::Ai2, Faction::Ai3];
/// Kosten des Nichtangriffspakts (Credits).
const PACT_COST: i64 = 80;
/// Kosten eines Handelsabkommens (Credits).
const TRADE_COST: i64 = 120;
/// Laufzeit eines Nichtangriffspakts (Runden).
const PACT_TURNS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Galaxy,
    TechTree,
    Combat,
    Diplomacy,
}

/// Endzustand des Spiels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GameOutcome {
    Victory,
    Defeat,
}

pub async fn run() {
    let mut game = GameState::new();
    loop {
        let (mx, my) = mouse_position();

        // Speichern/Laden. Nativ: F5/F9 schreiben bzw. lesen eine Datei.
        #[cfg(not(target_arch = "wasm32"))]
        {
            if is_key_pressed(KeyCode::F5) {
                match std::fs::write(SAVE_FILE, game.to_save_string()) {
                    Ok(()) => {
                        game.log.push("Spielstand gespeichert (savegame.g4x)".to_string());
                        game.trim_log();
                    }
                    Err(e) => {
                        game.log.push(format!("Speichern fehlgeschlagen: {}", e));
                        game.trim_log();
                    }
                }
            }
            if is_key_pressed(KeyCode::F9) {
                match std::fs::read_to_string(SAVE_FILE) {
                    Ok(data) => match replay_save(&data) {
                        Some(loaded) => game = loaded,
                        None => {
                            game.log.push("Spielstand unlesbar".to_string());
                            game.trim_log();
                        }
                    },
                    Err(_) => {
                        game.log.push("Kein Spielstand gefunden (savegame.g4x)".to_string());
                        game.trim_log();
                    }
                }
            }
        }
        // Web: glue.js legt einen per STRG+L geladenen Spielstand ab;
        // STRG+S holt den aktuellen Spielstand aus `save::latest_len`.
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(bytes) = save::take_pending() {
                let data = String::from_utf8_lossy(&bytes).into_owned();
                if let Some(loaded) = replay_save(&data) {
                    game = loaded;
                }
            }
            save::publish(&game.to_save_string());
        }

        if is_mouse_button_pressed(MouseButton::Left) {
            handle_click(&mut game, mx, my);
        }
        if is_key_pressed(KeyCode::Escape) {
            match game.screen {
                Screen::TechTree | Screen::Diplomacy => game.screen = Screen::Galaxy,
                Screen::Combat => {}
                Screen::Galaxy => {
                    game.selected_fleet = None;
                    game.colony_open = false;
                    game.selected_system = None;
                }
            }
        }
        if is_key_pressed(KeyCode::R) {
            game = GameState::new();
        }

        // Hotkeys: E/Leertaste = Runde beenden, T = Technologie umschalten.
        let galaxy_idle =
            game.screen == Screen::Galaxy && !game.combat.active && game.outcome.is_none();
        if galaxy_idle
            && (is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Space)
                || is_key_pressed(KeyCode::Enter))
        {
            game.do_end_turn();
        }
        if galaxy_idle && is_key_pressed(KeyCode::T) {
            game.screen = Screen::TechTree;
        }
        if galaxy_idle && is_key_pressed(KeyCode::D) {
            game.screen = Screen::Diplomacy;
        }
        if galaxy_idle && is_key_pressed(KeyCode::Tab) {
            cycle_player_colony(&mut game);
        }

        // KI handelt sofort, solange die aktuelle Schiff-Position KI ist.
        run_ai_combat(&mut game);

        draw(&game, mx, my);
        next_frame().await
    }
}

/// Laesst die KI im Taktikkampf so lange handeln, bis der Spieler
/// am Zug ist (oder der Kampf vorbei ist).
fn run_ai_combat(game: &mut GameState) {
    while game.screen == Screen::Combat && !game.combat.is_over() {
        let is_ai = game
            .combat
            .current_ship()
            .map(|s| s.faction != Faction::Player)
            .unwrap_or(false);
        if !is_ai {
            break;
        }
        ai_action(game);
    }
}

// ---------------------------------------------------------------------------
// Spielzustand
// ---------------------------------------------------------------------------

/// Eigene Wirtschaft + Forschung + Sensorwissen pro KI-Fraktion.
#[derive(Clone, Debug)]
struct AiState {
    credits: i64,
    rp: i64,
    /// Technologielevel der KI (eigenes Forschen, kein Cheaten).
    tech: TechState,
    /// Bekanntheit der Systeme aus Sicht dieser Fraktion.
    known: Vec<bool>,
    /// Reste eines Nichtangriffspakts mit dem Spieler (0 = kein Pakt).
    pact_turns: u32,
    /// Handelsabkommen mit dem Spieler (+15% Einkommen).
    trade: bool,
}

struct GameState {
    galaxy: Galaxy,
    fleets: Vec<Fleet>,
    colonies: Vec<Colony>,
    selected_system: Option<usize>,
    selected_fleet: Option<u32>,
    colony_open: bool,
    turn: u32,
    credits: i64,
    /// Eigene Ressourcen-Pools der KI-Fraktionen (Index 0 = KI, 1 = KI 2).
    ai_states: Vec<AiState>,
    rp: i64,
    log: Vec<String>,
    combat: CombatState,
    background_stars: Vec<(f32, f32, f32)>,
    /// Dekorative Nebel: (nx, ny, normierter Radius, Farbindex).
    nebulae: Vec<(f32, f32, f32, u8)>,
    screen: Screen,
    tech: TechState,
    outcome: Option<GameOutcome>,
    /// Bekanntheit der Systeme (Fog of War): Index = System-ID.
    explored: Vec<bool>,
    /// Seed der Galaxie – Basis des Spielstands (siehe Speichern/Laden).
    seed: u64,
    /// Vom Spieler ausgefuehrte Befehle in chronologischer Reihenfolge.
    history: Vec<SaveCommand>,
    /// Letzte Ereignismeldung (Text, Runde) - wird als Banner angezeigt.
    banner: Option<(String, u32)>,
}

impl GameState {
    /// Neues Spiel mit zufaelligem Seed (aus der Wanduhr).
    fn new() -> Self {
        let seed = (miniquad::date::now() * 1_000_000.0) as u64;
        Self::new_with_seed(seed)
    }

    /// Neues Spiel mit festem Seed. Grundlage von Speichern/Laden: Der
    /// Spielstand besteht aus Seed + Befehlsverlauf und wird beim Laden
    /// deterministisch abgespielt (KI und Kampf sind zufallsfrei).
    fn new_with_seed(seed: u64) -> Self {
        rng::init(seed);
        let galaxy = Galaxy::generate();
        let player_start = galaxy.player_start();
        let ai_start = galaxy.ai_start();
        let ai2_start = galaxy.ai2_start();
        let ai3_start = galaxy.ai3_start();

        let player_fleet = Fleet::docked(
            1,
            Faction::Player,
            player_start,
            vec![
                Ship::new(ShipKind::Zerstoerer),
                Ship::new(ShipKind::Scout),
                Ship::new(ShipKind::Kolonieschiff),
            ],
        );
        let ai_fleet = Fleet::docked(
            2,
            Faction::Ai,
            ai_start,
            vec![Ship::new(ShipKind::Zerstoerer), Ship::new(ShipKind::Zerstoerer)],
        );
        let ai2_fleet = Fleet::docked(
            3,
            Faction::Ai2,
            ai2_start,
            vec![Ship::new(ShipKind::Zerstoerer), Ship::new(ShipKind::Zerstoerer)],
        );

        let colony = Colony::new(&galaxy.systems[player_start], Faction::Player);
        let ai_colony = Colony::new(&galaxy.systems[ai_start], Faction::Ai);
        let ai2_colony = Colony::new(&galaxy.systems[ai2_start], Faction::Ai2);
        let ai3_colony = Colony::new(&galaxy.systems[ai3_start], Faction::Ai3);

        let mut log = Vec::new();
        log.push("Neue Galaxie generiert.".to_string());
        log.push(format!("Spielerstarthafen: {}", galaxy.systems[player_start].name));
        log.push(format!("KI-Basis: {}", galaxy.systems[ai_start].name));
        log.push(format!("KI-2-Basis: {}", galaxy.systems[ai2_start].name));
        log.push(format!("KI-3-Basis: {}", galaxy.systems[ai3_start].name));

        let mut background_stars = Vec::new();
        for _ in 0..160 {
            background_stars.push((
                rng::random_range(0.0..1.0),
                rng::random_range(0.0..1.0),
                rng::random_range(0.5..2.2),
            ));
        }

        // Dekorations-Nebel (rein kosmetisch, MoO2-Atmosphaere).
        let mut nebulae = Vec::new();
        for ci in 0..4u8 {
            nebulae.push((
                rng::random_range(0.08..0.92),
                rng::random_range(0.12..0.88),
                rng::random_range(0.09..0.18),
                ci,
            ));
        }

        // Initially bekannt: Startsystem + direkte Nachbarn.
        let mut explored = vec![false; galaxy.systems.len()];
        explored[player_start] = true;
        for (a, b) in &galaxy.connections {
            if *a == player_start {
                explored[*b] = true;
            }
            if *b == player_start {
                explored[*a] = true;
            }
        }

        // KI-Wissen spiegelt die Spieler-Sensoren (kein Cheaten) - pro
        // Fraktion getrennt.
        let make_known = |start: usize, galaxy: &Galaxy| {
            let mut known = vec![false; galaxy.systems.len()];
            known[start] = true;
            for (a, b) in &galaxy.connections {
                if *a == start {
                    known[*b] = true;
                }
                if *b == start {
                    known[*a] = true;
                }
            }
            known
        };
        let ai_known = make_known(ai_start, &galaxy);
        let ai2_known = make_known(ai2_start, &galaxy);
        let ai3_known = make_known(ai3_start, &galaxy);

        GameState {
            galaxy,
            fleets: vec![player_fleet, ai_fleet, ai2_fleet],
            colonies: vec![colony, ai_colony, ai2_colony, ai3_colony],
            selected_system: None,
            selected_fleet: None,
            colony_open: false,
            turn: 1,
            credits: 150,
            ai_states: vec![
                AiState {
                    credits: 150,
                    rp: 50,
                    tech: TechState::default(),
                    known: ai_known,
                    pact_turns: 0,
                    trade: false,
                },
                AiState {
                    credits: 150,
                    rp: 50,
                    tech: TechState::default(),
                    known: ai2_known,
                    pact_turns: 0,
                    trade: false,
                },
                AiState {
                    credits: 150,
                    rp: 50,
                    tech: TechState::default(),
                    known: ai3_known,
                    pact_turns: 0,
                    trade: false,
                },
            ],
            rp: 50,
            log,
            combat: CombatState::new(),
            background_stars,
            nebulae,
            screen: Screen::Galaxy,
            tech: TechState::default(),
            outcome: None,
            explored,
            seed,
            history: Vec::new(),
            banner: None,
        }
    }

    /// Ist das System fuer den Spieler bekannt?
    fn is_explored(&self, sys_id: usize) -> bool {
        self.explored.get(sys_id).copied().unwrap_or(false)
    }

    /// Beleuchtet alle Systeme innerhalb der (normalisierten) Reichweite.
    fn reveal_around(&mut self, center: usize, radius: f32) {
        for s in &self.galaxy.systems {
            if self.galaxy.distance(center, s.id) <= radius {
                self.explored[s.id] = true;
            }
        }
    }

    /// Index des KI-Ressourcen-Pools zu einer Fraktion.
    fn ai_idx(f: Faction) -> usize {
        match f {
            Faction::Ai => 0,
            Faction::Ai2 => 1,
            Faction::Ai3 => 2,
            _ => 0,
        }
    }

    /// Beleuchtet Systeme aus Sicht DER KI (umgehrter Nebel des Krieges):
    /// die KI greift nur Known-Systeme an, genau wie der Spieler nur
    /// Known-Systeme sieht.
    fn reveal_around_ai(&mut self, center: usize, radius: f32, f: Faction) {
        let idx = Self::ai_idx(f);
        for s in &self.galaxy.systems {
            if self.galaxy.distance(center, s.id) <= radius {
                self.ai_states[idx].known[s.id] = true;
            }
        }
    }

    /// Sichtbarkeit einer Flotte: eigene immer, feindliche nur bei
    /// bekanntem Standort (bzw. bekannter Route).
    fn fleet_known(&self, fleet: &Fleet) -> bool {
        if fleet.owner == Faction::Player {
            return true;
        }
        if let Some(sid) = fleet.system_id {
            return self.is_explored(sid);
        }
        if let Some(tid) = fleet.target_id {
            return self.is_explored(fleet.origin_id) || self.is_explored(tid);
        }
        false
    }

    fn map_rect(&self) -> (f32, f32, f32, f32) {
        (
            0.0,
            TOP_BAR_H,
            screen_width() - RIGHT_PANEL_W,
            screen_height() - TOP_BAR_H,
        )
    }

    fn system_pos(&self, system: &StarSystem) -> (f32, f32) {
        let (mx, my, mw, mh) = self.map_rect();
        let x = mx + MAP_PADDING + system.nx * (mw - 2.0 * MAP_PADDING);
        let y = my + MAP_PADDING + system.ny * (mh - 2.0 * MAP_PADDING);
        (x, y)
    }

    fn fleet_pos(&self, nx: f32, ny: f32) -> (f32, f32) {
        let (mx, my, mw, mh) = self.map_rect();
        (
            mx + MAP_PADDING + nx * (mw - 2.0 * MAP_PADDING),
            my + MAP_PADDING + ny * (mh - 2.0 * MAP_PADDING),
        )
    }

    /// Einkommen nur der Spielerkolonien (fuer Top-Bar + Rundenende).
    /// Handelsrouten: +2 BC pro Sternbahnverbindung zu einem
    /// eigenem System (MoO2: Infrastruktur vernetzt Oekonomie).
    fn trade_route_income(&self, owner: Faction) -> i64 {
        let mut income = 0;
        for colony in self.colonies.iter().filter(|c| c.owner == owner) {
            for (a, b) in &self.galaxy.connections {
                let other = if *a == colony.system_id {
                    *b
                } else if *b == colony.system_id {
                    *a
                } else {
                    continue;
                };
                if self.galaxy.systems[other].owner == Some(owner) {
                    income += 2;
                }
            }
        }
        income
    }

    fn total_income(&self) -> (i64, i64) {
        let mut credits = 0;
        let mut rp = 0;
        for colony in self.colonies.iter().filter(|c| c.owner == Faction::Player) {
            credits += colony.credits_per_turn(self.tech.industrie);
            rp += colony.rp_per_turn();
        }
        // Handelsrouten zu eigenen Systemen.
        credits += self.trade_route_income(Faction::Player);
        // Handelsabkommen: +15% Einkommen pro aktivem Abkommen.
        let trades = self.ai_states.iter().filter(|st| st.trade).count() as i64;
        credits = credits * (100 + 15 * trades) / 100;
        (credits, rp)
    }

    /// Fraktion eines KI-Status-Index (0 = KI, 1 = KI 2).
    fn faction_of_ai(idx: usize) -> Faction {
        match idx {
            0 => Faction::Ai,
            1 => Faction::Ai2,
            _ => Faction::Ai3,
        }
    }

    /// Diplomatie-Angebot pruefen und (falls angenommen) abschliessen.
    /// kind: 0 = Nichtangriffspakt, 1 = Handelsabkommen.
    fn try_diplomacy(&mut self, ai: usize, kind: u8) -> bool {
        let Some(state) = self.ai_states.get(ai) else {
            return false;
        };
        let faction = Self::faction_of_ai(ai);
        let cost = if kind == 0 { PACT_COST } else { TRADE_COST };
        if state.trade && kind == 1 {
            self.log.push("Handelsabkommen bereits aktiv".to_string());
            return false;
        }
        if kind == 0 && state.pact_turns > 0 {
            self.log.push("Nichtangriffspakt bereits aktiv".to_string());
            return false;
        }
        if self.credits < cost {
            self.log.push("Nicht genuegend Credits".to_string());
            return false;
        }
        // Annahmeregel (deterministisch): Der Ki ueberlaesst sie sich,
        // wenn sie nicht ueberlegen ist (max. 2 Schiffe mehr als der
        // Spieler). Handelsabkommen schliessen beide immer ab.
        if kind == 0 {
            let ai_fleets = self
                .fleets
                .iter()
                .filter(|f| f.owner == faction)
                .map(|f| f.ship_count())
                .sum::<usize>();
            let player_fleets = self
                .fleets
                .iter()
                .filter(|f| f.owner == Faction::Player)
                .map(|f| f.ship_count())
                .sum::<usize>();
            if ai_fleets > player_fleets + 2 {
                self.log.push(format!("{} lehnt den Pakt ab", faction.label()));
                return false;
            }
        }
        self.credits -= cost;
        match kind {
            0 => self.ai_states[ai].pact_turns = PACT_TURNS,
            _ => self.ai_states[ai].trade = true,
        }
        self.log.push(if kind == 0 {
            format!(
                "{} nimmt den Nichtangriffspakt an ({} Runden)",
                faction.label(),
                PACT_TURNS
            )
        } else {
            format!("{} schliesst ein Handelsabkommen", faction.label())
        });
        self.trim_log();
        true
    }

    /// Diplomatie-Aktion inkl. Save-Logik.
    fn do_diplomacy(&mut self, ai: usize, kind: u8) {
        if self.try_diplomacy(ai, kind) {
            self.record(SaveCommand::Diplomacy { ai: ai as u8, kind });
        }
    }

    /// Einkommen der Kolonien einer KI-Fraktion (Credits + RP; die KI
    /// forscht selbst).
    fn ai_income(&self, f: Faction) -> (i64, i64) {
        let idx = Self::ai_idx(f);
        let mut credits = 0;
        let mut rp = 0;
        for colony in self.colonies.iter().filter(|c| c.owner == f) {
            credits += colony.credits_per_turn(self.ai_states[idx].tech.industrie);
            rp += colony.rp_per_turn();
        }
        // Handelsrouten zu eigenen Systemen.
        credits += self.trade_route_income(f);
        (credits, rp)
    }

    fn next_fleet_id(&self) -> u32 {
        self.fleets.iter().map(|f| f.id).max().unwrap_or(0) + 1
    }

    // ── Befehls-Aufzeichnung (Speichern/Laden) ─────────────────────────

    /// Loggt einen Spieler-Befehl fuer den Spielstand.
    fn record(&mut self, cmd: SaveCommand) {
        self.history.push(cmd);
    }

    fn do_end_turn(&mut self) {
        self.record(SaveCommand::EndTurn);
        self.end_turn();
    }

    fn do_send_fleet(&mut self, fleet_id: u32, target_id: usize) {
        let drive = self.tech.antrieb;
        if self.send_fleet(fleet_id, target_id, drive) {
            self.record(SaveCommand::MoveFleet { fleet: fleet_id, target: target_id });
        }
    }

    fn do_purchase_tech(&mut self, id: TechId) {
        if self.purchase_tech(id) {
            self.record(SaveCommand::Research { tech: id });
        }
    }

    /// Bevölkerungsmischung anpassen (+ im Spielstand mitloggen).
    fn do_adjust_colony(&mut self, colony_idx: usize, field: usize, delta: i32) {
        colony_adjust(self, colony_idx, field, delta);
        self.record(SaveCommand::AdjustColony { colony: colony_idx, field, delta });
    }

    /// Bau-Reihung: Fgt ein Item ein und loggt den Befehl (falls erfolgreich).
    fn do_colony_add_build(&mut self, colony_idx: usize, item: BuildItem) {
        if colony_add_build(self, colony_idx, item.clone()) {
            self.record(SaveCommand::QueueBuild { colony: colony_idx, item });
        }
    }

    /// Bau-Warteschlange: Eintrag abbrechen (nur wenn es ihn gibt).
    fn cancel_queue_item(&mut self, colony_idx: usize, index: usize) {
        let Some(colony) = self.colonies.get(colony_idx) else {
            return;
        };
        let Some(entry) = colony.queue.get(index) else {
            return;
        };
        let label = entry.item.label().to_string();
        self.record(SaveCommand::CancelQueue { colony: colony_idx, index });
        if let Some(colony) = self.colonies.get_mut(colony_idx) {
            colony.queue.remove(index);
        }
        self.log.push(format!("{} abgebrochen", label));
        self.trim_log();
    }

    /// Serialisiert den Spielstand: Header + Seed + Befehle.
    fn to_save_string(&self) -> String {
        let mut out = String::from("G4X13;");
        out.push_str(&self.seed.to_string());
        out.push(';');
        let cmds: Vec<String> = self.history.iter().map(|c| c.encode()).collect();
        out.push_str(&cmds.join(";"));
        out
    }

    /// Prüft Sieg/Niederlage anhand der System-Verteilung.
    fn check_outcome(&mut self) {
        if self.outcome.is_some() {
            return;
        }
        let total = self.galaxy.systems.len();
        let player_systems = self
            .galaxy
            .systems
            .iter()
            .filter(|s| s.owner == Some(Faction::Player))
            .count();
        if player_systems == 0 {
            self.outcome = Some(GameOutcome::Defeat);
            self.log.push("Niederlage - alle Systeme verloren!".to_string());
        } else if player_systems == total {
            self.outcome = Some(GameOutcome::Victory);
            self.log.push("Sieg - die gesamte Galaxie gehoert dir!".to_string());
        }
        self.trim_log();
    }

    fn trim_log(&mut self) {
        if self.log.len() > 24 {
            self.log.drain(0..self.log.len() - 24);
        }
    }

    // ── Runde beenden ────────────────────────────────────────────────────

    fn end_turn(&mut self) {
        // 1. Einkommen (Spieler + KI)
        let (inc_c, inc_r) = self.total_income();
        self.credits += inc_c;
        self.rp += inc_r;
        for f in [Faction::Ai, Faction::Ai2, Faction::Ai3] {
            let idx = Self::ai_idx(f);
            let (inc_c, inc_r) = self.ai_income(f);
            self.ai_states[idx].credits += inc_c;
            self.ai_states[idx].rp += inc_r;
        }
        // Nichtangriffspakte laufen aus.
        for st in self.ai_states.iter_mut() {
            if st.pact_turns > 0 {
                st.pact_turns -= 1;
            }
        }

        // 2. Kolonien verarbeiten (Wachstum + Bau-Warteschlange)
        self.process_colonies();

        // 2b. Schiffe reparieren, wenn sie an eigenen Systemen docken.
        self.repair_docked_fleets();

        // 2c. Geheimdienst deckt ein unbekanntes System auf.
        self.espionage_step();

        // 3. Flotten bewegen
        let mut arrivals: Vec<(u32, Faction, usize)> = Vec::new();
        for fleet in &mut self.fleets {
            if !fleet.in_transit() {
                continue;
            }
            fleet.turns_left = fleet.turns_left.saturating_sub(1);
            if fleet.turns_left == 0 {
                if let Some(target_id) = fleet.target_id.take() {
                    fleet.system_id = Some(target_id);
                    fleet.origin_id = target_id;
                    arrivals.push((fleet.id, fleet.owner, target_id));
                }
            }
        }

        // 4. Ankünfte verarbeiten. Löst eine Ankunft einen Kampf aus,
        // werden weitere Ankünfte dieser Runde auf die nächste Runde
        // verschoben (turns_left = 1) – so bleiben die Flotten nicht
        // spurlos in der Schwebe hängen.
        let mut combat_started = false;
        for (fleet_id, owner, target_id) in arrivals {
            if combat_started {
                if let Some(f) = self.fleets.iter_mut().find(|f| f.id == fleet_id) {
                    f.turns_left = 1;
                }
                continue;
            }
            if self.process_arrival(fleet_id, owner, target_id) {
                combat_started = true;
            }
        }

        // 4b. Kampf zwischen zwei KI-Fraktionen: sofort (deterministisch)
        // abwickeln - der Spieler ist nicht im Spiel.
        if self.combat.active
            && self
                .combat
                .ships
                .iter()
                .all(|s| s.faction != Faction::Player)
        {
            auto_resolve_combat(self);
            finish_combat(self);
        }

        // 5. KI-Zuege (Wirtschaft + Flottenbewegung), je Fraktion.
        for f in [Faction::Ai, Faction::Ai2, Faction::Ai3] {
            self.ai_turn(f);
        }

        // 6. Zufalls-Ereignisse (MoO2-Feeling), deterministisch per SpielRNG.
        self.random_event_step();

        self.turn += 1;
        self.check_outcome();
        self.trim_log();
    }

    /// Ereignismeldung ins Log schreiben und zusaetzlich als Banner zeigen.
    fn push_event(&mut self, msg: String) {
        self.log.push(msg.clone());
        self.banner = Some((msg, self.turn));
    }

    /// Zufalls-Ereignisse: mit 40% Wahrscheinlichkeit wird pro Runde ein
    /// Ereignis gewuerfelt (Piraten, Forschung, Handel, Asteroiden). Der
    /// SpielRNG stellt die Determinismus-Anforderung fuer Replays sicher.
    fn random_event_step(&mut self) {
        if rng::random_range(0..100u32) >= 40 {
            return;
        }
        match rng::random_range(0..5u8) {
            0 => {
                // Piratenueberfall: eine zufaellige Spielerkolonie verliert Credits.
                let colonies: Vec<usize> = self
                    .colonies
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.owner == Faction::Player)
                    .map(|(i, _)| i)
                    .collect();
                if colonies.is_empty() {
                    return;
                }
                let idx = colonies[rng::random_range(0..colonies.len())];
                let lost = 10.min(self.credits.max(0));
                self.credits -= lost;
                let sys = self.galaxy.systems[self.colonies[idx].system_id].name.clone();
                self.push_event(format!("Piraten ueberfallen {}: -{} BC", sys, lost));
            }
            1 => {
                self.rp += 15;
                self.push_event("Wissenschaftlicher Durchbruch: +15 RP".to_string());
            }
            2 => {
                self.credits += 20;
                self.push_event("Handelskarawane: +20 BC".to_string());
            }
            3 => {
                self.credits += 10;
                self.rp += 5;
                self.push_event("Asteroidenabbau: +10 BC, +5 RP".to_string());
            }
            _ => {
                // Monster-Invasion (MoO2): eine zufaellige Spielerkolonie
                // wird heimgesucht. Bodenbatterie oder eine freundliche
                // Flotte im System wehren den Angriff ab.
                let colonies: Vec<usize> = self
                    .colonies
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.owner == Faction::Player)
                    .map(|(i, _)| i)
                    .collect();
                if colonies.is_empty() {
                    return;
                }
                let idx = colonies[rng::random_range(0..colonies.len())];
                let sys_id = self.colonies[idx].system_id;
                let sys = self.galaxy.systems[sys_id].name.clone();
                let defended = self.colonies[idx].has_building(BuildingKind::Bodenbatterie)
                    || self
                        .fleets
                        .iter()
                        .any(|f| f.owner == Faction::Player && f.system_id == Some(sys_id));
                if defended {
                    self.push_event(format!("Monster-Invasion an {} abgewehrt!", sys));
                } else {
                    self.colonies[idx].population = (self.colonies[idx].population - 2).max(1);
                    let loss = if self.colonies[idx].buildings.is_empty() {
                        "-2 Bev.".to_string()
                    } else {
                        let pos = rng::random_range(0..self.colonies[idx].buildings.len());
                        let destroyed = self.colonies[idx].buildings.remove(pos);
                        format!("-2 Bev., {} zerstoert", destroyed.label())
                    };
                    self.push_event(format!(
                        "Monster haben {} heimgesucht! ({})",
                        sys, loss
                    ));
                }
            }
        }
    }

    /// MoO2-Treue: Schiffe reparieren, waehrend sie an eigenen Systemen
    /// docken (+10 Huelle pro Schiff und Runde, bis zur maximalen Huelle).
    fn repair_docked_fleets(&mut self) {
        for fleet in &mut self.fleets {
            let Some(sid) = fleet.system_id else { continue };
            let own = self.galaxy.systems.get(sid).and_then(|s| s.owner) == Some(fleet.owner);
            if !own {
                continue;
            }
            for ship in fleet.ships.iter_mut() {
                if ship.alive() && ship.hull < ship.max_hull() {
                    ship.hull = (ship.hull + 10).min(ship.max_hull());
                }
            }
        }
    }

    fn process_colonies(&mut self) {
        let mut applied: Vec<(usize, BuildItem)> = Vec::new();
        for i in 0..self.colonies.len() {
            let owner = self.colonies[i].owner;
            let colony = &mut self.colonies[i];
            // Bevoelkerungswachstum (Nahrung >= 2)
            if colony.farming >= 2 && colony.population < colony.size.population_cap() {
                colony.population += 1;
                colony.farming += 1;
            }
            // Bau-Warteschlange: Kosten werden aus dem Ressourcen-Pool der
            // Fraktion bei Fertigstellung abgebucht.
            if !colony.queue.is_empty() {
                let cost = colony.queue[0].item.cost();
                let credits = if owner == Faction::Player {
                    &mut self.credits
                } else {
                    let idx = Self::ai_idx(owner);
                    &mut self.ai_states[idx].credits
                };
                if *credits >= cost {
                    colony.queue[0].turns_left -= 1;
                    if colony.queue[0].turns_left == 0 {
                        let item = colony.queue.remove(0).item;
                        *credits -= cost;
                        applied.push((i, item));
                    }
                }
            }
        }
        for (i, item) in applied {
            self.apply_build_item(i, item);
        }
    }

    fn apply_build_item(&mut self, colony_idx: usize, item: BuildItem) {
        let system_id = self.colonies[colony_idx].system_id;
        let owner = self.colonies[colony_idx].owner;
        let system_name = self.galaxy.systems[system_id].name.clone();
        match item {
            BuildItem::Building(kind) => {
                self.colonies[colony_idx].buildings.push(kind);
                self.log.push(format!("{} errichtet in {}", kind.label(), system_name));
                // Sensorarray (Spieler): Systemgebiet beim Fertigstellen
                // aufleuchten lassen.
                if kind == BuildingKind::Sensorarray && owner == Faction::Player {
                    self.reveal_around(system_id, SENSOR_RADIUS_LOCAL);
                }
            }
            BuildItem::Ship(kind) => {
                let fleet_id = self
                    .fleets
                    .iter()
                    .find(|f| f.owner == owner && f.system_id == Some(system_id))
                    .map(|f| f.id);
                if let Some(fid) = fleet_id {
                    if let Some(fleet) = self.fleets.iter_mut().find(|f| f.id == fid) {
                        fleet.ships.push(Ship::new(kind));
                    }
                } else {
                    let id = self.next_fleet_id();
                    let fleet = Fleet::docked(id, owner, system_id, vec![Ship::new(kind)]);
                    self.fleets.push(fleet);
                }
                self.log.push(format!("{} gebaut in {}", kind.label(), system_name));
            }
        }
    }

    /// Verarbeitet eine Flottenankunft. Gibt true zurück, wenn ein Kampf ausgelöst wurde.
    /// Geheimdienst: Je Kolonie mit Geheimdienst wird pro Runde ein
    /// unbekanntes System aufgedeckt (deterministisch via SpielRNG).
    fn espionage_step(&mut self) {
        let has_spy = self
            .colonies
            .iter()
            .any(|c| c.owner == Faction::Player && c.has_building(BuildingKind::Geheimdienst));
        if !has_spy {
            return;
        }
        let unknown: Vec<usize> = (0..self.galaxy.systems.len())
            .filter(|i| !self.is_explored(*i))
            .collect();
        if unknown.is_empty() {
            return;
        }
        let pick = unknown[rng::random_range(0..unknown.len())];
        self.explored[pick] = true;
        let name = self.galaxy.systems[pick].name.clone();
        self.log
            .push(format!("Geheimdienst: System {} aufgedeckt", name));
        self.trim_log();
    }

    /// Technologie-Zustand einer Fraktion (Spieler oder KI).
    fn tech_state(&self, faction: Faction) -> &TechState {
        match faction {
            Faction::Player => &self.tech,
            Faction::Ai => &self.ai_states[0].tech,
            Faction::Ai2 => &self.ai_states[1].tech,
            Faction::Ai3 => &self.ai_states[2].tech,
        }
    }

    /// Panzerung-Technologie: +10% Huelle pro Stufe (im Taktikkampf).
    fn apply_armor_bonus(&mut self) {
        let levels: Vec<i32> = self
            .combat
            .ships
            .iter()
            .map(|s| self.tech_state(s.faction).panzerung as i32)
            .collect();
        for (s, level) in self.combat.ships.iter_mut().zip(levels) {
            if level > 0 {
                let bonus = s.max_hull * level / 10;
                s.hull += bonus;
                s.max_hull += bonus;
            }
        }
    }

    fn process_arrival(&mut self, fleet_id: u32, owner: Faction, target_id: usize) -> bool {
        // Spieler-Sensoren: Ankunft beleuchtet das Zielsystem – Scouts mit
        // erhoehter Sensorreichweite, andere nur lokal.
        if owner == Faction::Player {
            let has_scout = self
                .fleets
                .iter()
                .find(|f| f.id == fleet_id)
                .map(|f| {
                    f.ships
                        .iter()
                        .any(|s| s.alive() && s.kind == ShipKind::Scout)
                })
                .unwrap_or(false);
            let radius = if has_scout {
                SENSOR_RADIUS_SCOUT
            } else {
                SENSOR_RADIUS_LOCAL
            };
            self.reveal_around(target_id, radius);
        }
        // KI-Sensoren: Ankunft beleuchtet das KI-Wissen (umgehrter Fog).
        if owner != Faction::Player {
            let has_scout = self
                .fleets
                .iter()
                .find(|f| f.id == fleet_id)
                .map(|f| {
                    f.ships
                        .iter()
                        .any(|s| s.alive() && s.kind == ShipKind::Scout)
                })
                .unwrap_or(false);
            let radius = if has_scout {
                SENSOR_RADIUS_SCOUT
            } else {
                SENSOR_RADIUS_LOCAL
            };
            self.reveal_around_ai(target_id, radius, owner);
        }
        let target_name = self.galaxy.systems[target_id].name.clone();
        let target_owner = self.galaxy.systems[target_id].owner;
        if target_owner == Some(owner) {
            self.log.push(format!("{}-Flotte erreicht {}", owner.label(), target_name));
            return false;
        }
        // Neutrales (unbewohntes) System: nur ein Kolonieschiff kann dort
        // eine Kolonie gruenden.
        if target_owner.is_none() {
            self.handle_neutral_arrival(fleet_id, owner, target_id);
            return false;
        }
        // Invasion!
        let mut defender_id = target_owner.and_then(|def_owner| {
            self.fleets
                .iter()
                .find(|f| f.owner == def_owner && f.system_id == Some(target_id))
                .map(|f| f.id)
        });
        // Planetenverteidigung (MoO2-Treue): Eine bewohnte Kolonie stellt
        // ohne Verteidigungsflotte eine Garnison (1-2 Zerstoerer, je nach
        // Bodenbatterie). Damit faellt kein bewohntes System kampflos in
        // gegnerische Haende.
        if defender_id.is_none() {
            if let Some(def_owner) = target_owner {
                let has_colony = self
                    .colonies
                    .iter()
                    .any(|c| c.system_id == target_id && c.owner == def_owner);
                if has_colony {
                    let battery = self.colonies.iter().any(|c| {
                        c.system_id == target_id
                            && c.owner == def_owner
                            && c.has_building(BuildingKind::Bodenbatterie)
                    });
                    let mut ships = vec![Ship::new(ShipKind::Zerstoerer)];
                    if battery {
                        ships.push(Ship::new(ShipKind::Zerstoerer));
                    }
                    let garrison = Fleet::docked(
                        self.next_fleet_id(),
                        def_owner,
                        target_id,
                        ships,
                    );
                    self.fleets.push(garrison);
                    defender_id = self.fleets.iter().rev().next().map(|f| f.id);
                    self.log
                        .push(format!("Garnison in {} verteidigt das System", target_name));
                }
            }
        }
        if let Some(def_id) = defender_id {
            let arriving = self.fleets.iter().find(|f| f.id == fleet_id).cloned();
            let defending = self.fleets.iter().find(|f| f.id == def_id).cloned();
            if let (Some(a), Some(d)) = (arriving, defending) {
                // Bodenbatterie des Verteidigers: +15 Schilde (MoO2-Treue).
                let bonus = if self.colonies.iter().any(
                    |c| {
                        c.system_id == target_id
                            && c.owner == d.owner
                            && c.has_building(BuildingKind::Bodenbatterie)
                    },
                ) {
                    15
                } else {
                    0
                };
                self.combat.activate(target_id, &a, &d, bonus);
                self.apply_armor_bonus();
                self.screen = Screen::Combat;
                self.log.push(format!("Kampf ausgeloest in {}", target_name));
                return true;
            }
        }
        // Kein Verteidiger -> System erobern
        self.galaxy.systems[target_id].owner = Some(owner);
        if owner == Faction::Player {
            // Eroberung: gegnerische Kolonie im System zerstoeren, eigene anlegen.
            self.colonies.retain(|c| c.system_id != target_id);
            self.colonies
                .push(Colony::new(&self.galaxy.systems[target_id], Faction::Player));
            self.log.push(format!("System {} erobert!", target_name));
        } else {
            self.colonies.retain(|c| c.system_id != target_id);
            self.log.push(format!("System {} verloren!", target_name));
        }
        false
    }

    /// Ankunft in einem neutralen System: ein Kolonieschiff gruendet eine
    /// Kolonie (und wird dabei verbraucht), sonst passiert nichts.
    fn handle_neutral_arrival(&mut self, fleet_id: u32, owner: Faction, target_id: usize) {
        let target_name = self.galaxy.systems[target_id].name.clone();
        let has_colony_ship = self
            .fleets
            .iter()
            .find(|f| f.id == fleet_id)
            .map(|f| {
                f.ships
                    .iter()
                    .any(|s| s.alive() && s.kind == ShipKind::Kolonieschiff)
            })
            .unwrap_or(false);
        if !has_colony_ship {
            self.log.push(format!(
                "{} ist unbewohnt - ein Kolonieschiff wird benoetigt",
                target_name
            ));
            return;
        }
        // Ein Kolonieschiff wird fuer die Gruendung verbraucht.
        let mut used = false;
        if let Some(fleet) = self.fleets.iter_mut().find(|f| f.id == fleet_id) {
            fleet.ships.retain(|s| {
                if !used && s.alive() && s.kind == ShipKind::Kolonieschiff {
                    used = true;
                    false
                } else {
                    true
                }
            });
        }
        // Leere Flotten nach der Kolonisation entfernen.
        self.fleets.retain(|f| f.ship_count() > 0 || f.in_transit());
        self.galaxy.systems[target_id].owner = Some(owner);
        self.colonies
            .push(Colony::new(&self.galaxy.systems[target_id], owner));
        self.log.push(format!(
            "Kolonie gegrundet in {} (Kolonieschiff aufgebraucht)",
            target_name
        ));
    }

    /// KI-Wirtschaft: Fuellt die Bau-Warteschlange der KI-Kolonien.
    /// Prioritaet: Kolonieschiff (falls keine Flotte eins hat, damit die
    /// KI neutrale Systeme kolonisieren kann), dann Schlachtschiff bei
    /// grosser Flotte, sonst Zerstoerer, sonst Scout.
    fn ai_economy(&mut self, faction: Faction) {
        let idx = Self::ai_idx(faction);
        let ai_ships: usize = self
            .fleets
            .iter()
            .filter(|f| f.owner == faction)
            .flat_map(|f| f.ships.iter())
            .filter(|s| s.alive())
            .count();
        let ai_has_colony_ship = self
            .fleets
            .iter()
            .filter(|f| f.owner == faction)
            .any(|f| f.ships.iter().any(|s| s.alive() && s.kind == ShipKind::Kolonieschiff));
        let ai_colony_indices: Vec<usize> = self
            .colonies
            .iter()
            .enumerate()
            .filter(|(_, c)| c.owner == faction)
            .map(|(i, _)| i)
            .collect();
        // Verhindert, dass mehrere Kolonien gleichzeitig ein Kolonieschiff
        // in die Warteschlange stellen.
        let mut colony_ship_planned = ai_has_colony_ship;
        // Handelszentrum: nur einmal bauen (gebaut oder in Warteschlange).
        let mut trade_center_planned = self.colonies.iter().any(|c| {
            c.owner == faction
                && (c.has_building(BuildingKind::Handelszentrum)
                    || c.queue.iter().any(|q| {
                        matches!(q.item, BuildItem::Building(BuildingKind::Handelszentrum))
                    }))
        });
        // Bodenbatterie: Verteidigung, ebenfalls nur einmal.
        let mut battery_planned = self.colonies.iter().any(|c| {
            c.owner == faction
                && (c.has_building(BuildingKind::Bodenbatterie)
                    || c.queue
                        .iter()
                        .any(|q| matches!(q.item, BuildItem::Building(BuildingKind::Bodenbatterie))))
        });
        for ci in ai_colony_indices {
            if !self.colonies[ci].queue.is_empty() {
                continue;
            }
            let item = if !colony_ship_planned
                && self.ai_states[idx].credits >= ShipKind::Kolonieschiff.cost()
            {
                colony_ship_planned = true;
                BuildItem::Ship(ShipKind::Kolonieschiff)
            } else if self.ai_states[idx].credits >= ShipKind::Schlachtschiff.cost() && ai_ships >= 6 {
                BuildItem::Ship(ShipKind::Schlachtschiff)
            } else if !trade_center_planned
                && self.ai_states[idx].credits >= BuildingKind::Handelszentrum.cost() + 40
            {
                trade_center_planned = true;
                BuildItem::Building(BuildingKind::Handelszentrum)
            } else if !battery_planned
                && self.ai_states[idx].credits >= BuildingKind::Bodenbatterie.cost() + 60
            {
                battery_planned = true;
                BuildItem::Building(BuildingKind::Bodenbatterie)
            } else if self.ai_states[idx].credits >= ShipKind::Kreuzer.cost() && ai_ships < 8 {
                BuildItem::Ship(ShipKind::Kreuzer)
            } else if self.ai_states[idx].credits >= ShipKind::Bomber.cost() && ai_ships < 8 {
                BuildItem::Ship(ShipKind::Bomber)
            } else if self.ai_states[idx].credits >= ShipKind::Zerstoerer.cost() && ai_ships < 8 {
                BuildItem::Ship(ShipKind::Zerstoerer)
            } else if self.ai_states[idx].credits >= ShipKind::Jaeger.cost() && ai_ships < 10 {
                BuildItem::Ship(ShipKind::Jaeger)
            } else if self.ai_states[idx].credits >= ShipKind::Scout.cost() && ai_ships < 12 {
                BuildItem::Ship(ShipKind::Scout)
            } else {
                continue;
            };
            self.colonies[ci].add_to_queue(item.clone());
            self.log.push(format!("{} baut: {}", faction.label(), item.label()));
        }
    }

    fn ai_turn(&mut self, faction: Faction) {
        // Zuerst wirtschaften und forschen, dann Flotten bewegen.
        let idx = Self::ai_idx(faction);
        self.ai_economy(faction);
        self.ai_research(faction);
        let ai_fleets: Vec<u32> = self
            .fleets
            .iter()
            .filter(|f| f.owner == faction && !f.in_transit())
            .map(|f| f.id)
            .collect();
        for fid in ai_fleets {
            let Some(origin) = self
                .fleets
                .iter()
                .find(|f| f.id == fid)
                .map(|f| f.system_id.unwrap_or(f.origin_id))
            else {
                continue;
            };
            let has_colony_ship = self
                .fleets
                .iter()
                .find(|f| f.id == fid)
                .map(|f| {
                    f.ships
                        .iter()
                        .any(|s| s.alive() && s.kind == ShipKind::Kolonieschiff)
                })
                .unwrap_or(false);
            // Flotten mit Kolonieschiff kolonisieren das naechste neutrale
            // System; andere Flotten greifen die naechsten *bekannten*
            // Spielersysteme ANGREIFEN (umgehrter Fog of War: die KI sieht
            // den Gegner nur ueber ihre eigenen Sensoren). Fraktionen
            // kaempfen auch gegeneinander (MoO2-Treue): Ziel ist jedes
            // bekannte, fremd-eigene System.
            let candidates: Vec<usize> = if has_colony_ship {
                self.galaxy
                    .systems
                    .iter()
                    .filter(|s| s.owner.is_none())
                    .map(|s| s.id)
                    .collect()
            } else {
                self.galaxy
                    .systems
                    .iter()
                    .filter(|s| {
                        s.owner.is_some()
                            && s.owner != Some(faction)
                            && self.ai_states[idx].known[s.id]
                            // Nichtangriffspakt: Spielersysteme sind tabu.
                            && !(self.ai_states[idx].pact_turns > 0
                                && s.owner == Some(Faction::Player))
                    })
                    .map(|s| s.id)
                    .collect()
            };
            if candidates.is_empty() {
                continue;
            }
            let nearest = candidates.iter().copied().min_by(|&a, &b| {
                self.galaxy
                    .distance(origin, a)
                    .partial_cmp(&self.galaxy.distance(origin, b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if let Some(target) = nearest {
                self.send_fleet(fid, target, self.ai_states[idx].tech.antrieb);
            }
        }
    }

    /// KI-Forschung: Prioritaet Antrieb, dann Industrie (je 1 Tech pro
    /// Runde). RP werden aus dem KI-Pool abgebucht.
    fn ai_research(&mut self, faction: Faction) {
        let idx = Self::ai_idx(faction);
        let order = [
            TechId::AntriebStufe1,
            TechId::AntriebStufe2,
            TechId::IndustrieStufe1,
            TechId::IndustrieStufe2,
            TechId::PanzerungStufe1,
            TechId::PanzerungStufe2,
        ];
        for id in order {
            let category = id.category();
            let current = self.ai_states[idx].tech.level(category);
            if current >= id.level() {
                continue;
            }
            if current + 1 < id.level() {
                // Voraussetzungen noch nicht erforscht: aufhoeren.
                return;
            }
            if self.ai_states[idx].rp < id.cost() {
                return;
            }
            self.ai_states[idx].rp -= id.cost();
            self.ai_states[idx].tech.set_level(category, current + 1);
            self.log.push(format!("{} erforscht: {}", faction.label(), id.name()));
            return;
        }
    }

    fn transit_turns(&self, fleet_id: u32, target_id: usize, drive_level: u8) -> u32 {
        let Some(fleet) = self.fleets.iter().find(|f| f.id == fleet_id) else {
            return 0;
        };
        let origin = fleet.system_id.unwrap_or(fleet.origin_id);
        let dist = self.galaxy.distance(origin, target_id);
        let base_turns = (dist * 3.0).ceil().max(1.0) as u32;
        base_turns.saturating_sub(drive_level as u32).max(1).min(3)
    }

    fn send_fleet(&mut self, fleet_id: u32, target_id: usize, drive_level: u8) -> bool {
        let (origin, in_transit) = {
            let Some(fleet) = self.fleets.iter().find(|f| f.id == fleet_id) else {
                return false;
            };
            (fleet.system_id.unwrap_or(fleet.origin_id), fleet.in_transit())
        };
        if in_transit {
            self.log.push("Flotte bereits unterwegs".to_string());
            return false;
        }
        if origin == target_id {
            return false;
        }
        let turns = self.transit_turns(fleet_id, target_id, drive_level);
        if let Some(fleet) = self.fleets.iter_mut().find(|f| f.id == fleet_id) {
            fleet.origin_id = origin;
            fleet.target_id = Some(target_id);
            fleet.system_id = None;
            fleet.turns_left = turns;
            fleet.total_turns = turns;
        }
        let target_name = self.galaxy.systems[target_id].name.clone();
        self.log.push(format!(
            "Flotte #{} faehrt nach {} ({} Runden)",
            fleet_id, target_name, turns
        ));
        true
    }

    fn purchase_tech(&mut self, id: TechId) -> bool {
        let category = id.category();
        let level = id.level();
        let current = self.tech.level(category);
        if current >= level {
            self.log.push("Bereits erforscht".to_string());
            return false;
        }
        if current < level - 1 {
            self.log.push("Vorausbedingung nicht erfuellt".to_string());
            return false;
        }
        let cost = id.cost();
        if self.rp < cost {
            self.log.push("Nicht genuegend RP".to_string());
            return false;
        }
        self.rp -= cost;
        self.tech.set_level(category, current + 1);
        self.log.push(format!("Technologie erforscht: {}", id.name()));
        true
    }
}

// ---------------------------------------------------------------------------
// Kolonie-Panel: Layout (geteilt zwischen Zeichnen und Klicks)
// ---------------------------------------------------------------------------

struct ColonyPanelLayout {
    cx: f32,
    cw: f32,
    y0: f32,
    dist_row_y: [f32; 3],
    minus: [(f32, f32); 3],
    plus: [(f32, f32); 3],
    income_y: f32,
    queue_y: f32,
    queue_start_y: f32,
    build_header_y: f32,
    build_rects: Vec<(f32, f32, f32, f32, BuildItem)>,
    close: Button,
}

fn colony_panel_layout(game: &GameState) -> Option<ColonyPanelLayout> {
    let sys_id = game.selected_system?;
    let system = game.galaxy.systems.get(sys_id)?;
    if system.owner != Some(Faction::Player) {
        return None;
    }
    if !game.colonies.iter().any(|c| c.system_id == sys_id) {
        return None;
    }
    let sw = screen_width();
    let panel_x = sw - RIGHT_PANEL_W;
    let cx = panel_x + 14.0;
    let cw = RIGHT_PANEL_W - 28.0;
    let y0 = TOP_BAR_H + 10.0;

    let mut dist_row_y = [0.0; 3];
    let mut minus = [(0.0, 0.0); 3];
    let mut plus = [(0.0, 0.0); 3];
    for field in 0..3 {
        let row_y = y0 + 58.0 + field as f32 * 30.0;
        dist_row_y[field] = row_y;
        minus[field] = (cx + cw - 64.0, row_y + 13.0);
        plus[field] = (cx + cw - 26.0, row_y + 13.0);
    }

    let income_y = y0 + 152.0;
    let queue_y = y0 + 196.0;
    let queue_start_y = y0 + 224.0;
    let build_header_y = y0 + 350.0;
    let build_start_y = y0 + 376.0;
    let items = vec![
        BuildItem::Building(BuildingKind::Fabrik),
        BuildItem::Building(BuildingKind::Forschungslabor),
        BuildItem::Building(BuildingKind::Sensorarray),
        BuildItem::Building(BuildingKind::Bodenbatterie),
        BuildItem::Building(BuildingKind::Handelszentrum),
        BuildItem::Building(BuildingKind::Geheimdienst),
        BuildItem::Ship(ShipKind::Scout),
        BuildItem::Ship(ShipKind::Kolonieschiff),
        BuildItem::Ship(ShipKind::Zerstoerer),
        BuildItem::Ship(ShipKind::Kreuzer),
        BuildItem::Ship(ShipKind::Schlachtschiff),
        BuildItem::Ship(ShipKind::Bomber),
        BuildItem::Ship(ShipKind::Jaeger),
    ];
    let mut build_rects = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        build_rects.push((cx, build_start_y + i as f32 * 24.0, cw, 22.0, item));
    }
    let close = Button::new(cx, build_start_y + 11.0 * 24.0 + 6.0, cw, 30.0, "Schliessen");

    Some(ColonyPanelLayout {
        cx,
        cw,
        y0,
        dist_row_y,
        minus,
        plus,
        income_y,
        queue_y,
        queue_start_y,
        build_header_y,
        build_rects,
        close,
    })
}

// ---------------------------------------------------------------------------
// Klicks
// ---------------------------------------------------------------------------

fn fleet_at(game: &GameState, mx: f32, my: f32) -> Option<u32> {
    for fleet in &game.fleets {
        if let Some((nx, ny)) = fleet.normalized_pos(&game.galaxy.systems) {
            let (fx, fy) = game.fleet_pos(nx, ny);
            let dx = mx - fx;
            let dy = my - fy;
            if dx * dx + dy * dy <= 14.0 * 14.0 {
                return Some(fleet.id);
            }
        }
    }
    None
}

fn system_at(game: &GameState, mx: f32, my: f32) -> Option<usize> {
    for system in &game.galaxy.systems {
        let (sx, sy) = game.system_pos(system);
        let dx = mx - sx;
        let dy = my - sy;
        if dx * dx + dy * dy <= SYSTEM_CLICK_RADIUS * SYSTEM_CLICK_RADIUS {
            return Some(system.id);
        }
    }
    None
}

fn handle_click(game: &mut GameState, mx: f32, my: f32) {
    // Endzustand: nur Neustart-Button akzeptieren
    if let Some(outcome) = game.outcome {
        let sw = screen_width();
        let sh = screen_height();
        let btn = Button::new(sw / 2.0 - 110.0, sh / 2.0 + 20.0, 220.0, 44.0, "Neues Spiel");
        if btn.contains(mx, my) {
            *game = GameState::new();
        }
        let _ = outcome;
        return;
    }

    // Ereignis-Banner: Klick schliesst es fruehzeitig.
    if let Some((bx, by, bw, bh)) = event_banner_rect(game) {
        if mx >= bx && mx <= bx + bw && my >= by && my <= by + bh {
            game.banner = None;
            return;
        }
    }

    match game.screen {
        Screen::TechTree => {
            tech_tree_click(game, mx, my);
            return;
        }
        Screen::Combat => {
            combat_click(game, mx, my);
            return;
        }
        Screen::Diplomacy => {
            diplomacy_click(game, mx, my);
            return;
        }
        Screen::Galaxy => {}
    }

    let sw = screen_width();

    // Top-Bar-Button: Technologie
    let tech_btn = Button::new(sw - 160.0, 7.0, 150.0, 32.0, "Technologie");
    if tech_btn.contains(mx, my) {
        game.screen = Screen::TechTree;
        return;
    }
    // Top-Bar-Button: Diplomatie
    let diplo_btn = Button::new(sw - 330.0, 7.0, 154.0, 32.0, "Diplomatie");
    if diplo_btn.contains(mx, my) {
        game.screen = Screen::Diplomacy;
        return;
    }

    // Runde beenden
    let (_, my_, mw, mh) = game.map_rect();
    let end_btn = Button::new(mw - 190.0, my_ + mh - 54.0, 170.0, 40.0, "Runde beenden");
    if end_btn.contains(mx, my) {
        game.do_end_turn();
        return;
    }

    // Kolonie-Panel
    let panel_x = sw - RIGHT_PANEL_W;
    if game.colony_open && mx >= panel_x {
        colony_panel_click(game, mx, my);
        return;
    }

    // Flotte anklicken
    if let Some(fid) = fleet_at(game, mx, my) {
        let owner = game.fleets.iter().find(|f| f.id == fid).map(|f| f.owner);
        if owner == Some(Faction::Player) {
            game.selected_fleet = Some(fid);
        } else {
            game.selected_fleet = None;
        }
        return;
    }

    // System anklicken
    if let Some(sys_id) = system_at(game, mx, my) {
        if let Some(fid) = game.selected_fleet {
            game.do_send_fleet(fid, sys_id);
            game.selected_fleet = None;
            game.colony_open = false;
            return;
        }
        game.selected_system = Some(sys_id);
        let owner = game.galaxy.systems[sys_id].owner;
        game.colony_open = owner == Some(Faction::Player);
        return;
    }

    // Leere Fläche
    game.selected_fleet = None;
    game.colony_open = false;
}

fn colony_adjust(game: &mut GameState, colony_idx: usize, field: usize, delta: i32) {
    let Some(colony) = game.colonies.get_mut(colony_idx) else {
        return;
    };
    {
        match field {
            0 => colony.farming += delta,
            1 => colony.production += delta,
            2 => colony.science += delta,
            _ => return,
        }
        colony.farming = colony.farming.max(0);
        colony.production = colony.production.max(0);
        colony.science = colony.science.max(0);

        if delta > 0 {
            // Verschiebe 1 Bevölkerung von dem größten anderen Feld
            while colony.total_alloc() > colony.population {
                let mut fields = [
                    (0usize, colony.farming),
                    (1, colony.production),
                    (2, colony.science),
                ];
                fields.sort_by(|a, b| b.1.cmp(&a.1));
                let Some(&(fidx, _)) = fields.iter().find(|(i, _)| *i != field) else {
                    break;
                };
                match fidx {
                    0 => colony.farming -= 1,
                    1 => colony.production -= 1,
                    2 => colony.science -= 1,
                    _ => break,
                }
            }
        }
    }
}

/// Reiht ein Bau-Item ein. Gibt true zurück, wenn es in die
/// Warteschlange passt.
fn colony_add_build(game: &mut GameState, colony_idx: usize, item: BuildItem) -> bool {
    let added = game
        .colonies
        .get_mut(colony_idx)
        .map(|c| c.add_to_queue(item.clone()))
        .unwrap_or(false);
    if added {
        game.log.push(format!("{} in Warteschlange", item.label()));
    } else {
        game.log.push("Warteschlange voll oder bereits erbaut".to_string());
    }
    game.trim_log();
    added
}

fn colony_panel_click(game: &mut GameState, mx: f32, my: f32) {
    let Some(layout) = colony_panel_layout(game) else { return };
    let Some(sys_id) = game.selected_system else { return };
    let Some(colony_idx) = game.colonies.iter().position(|c| c.system_id == sys_id) else {
        return;
    };

    // Schließen
    if layout.close.contains(mx, my) {
        game.colony_open = false;
        return;
    }

    // +/- Buttons
    for field in 0..3 {
        let (mx_, my_) = layout.minus[field];
        if (mx - mx_).powi(2) + (my - my_).powi(2) <= 100.0 {
            game.do_adjust_colony(colony_idx, field, -1);
            return;
        }
        let (px_, py_) = layout.plus[field];
        if (mx - px_).powi(2) + (my - py_).powi(2) <= 100.0 {
            game.do_adjust_colony(colony_idx, field, 1);
            return;
        }
    }

    // Warteschlange: Klick auf einen Eintrag bricht ihn ab.
    let cancel_hit = {
        let colony = &game.colonies[colony_idx];
        colony
            .queue
            .iter()
            .enumerate()
            .find(|(i, _)| {
                let qy = layout.queue_start_y + *i as f32 * 24.0;
                mx >= layout.cx + 4.0
                    && mx <= layout.cx + layout.cw - 4.0
                    && my >= qy
                    && my <= qy + 20.0
            })
            .map(|(i, _)| i)
    };
    if let Some(i) = cancel_hit {
        game.cancel_queue_item(colony_idx, i);
        return;
    }

    // Bau-Buttons
    for (bx, by, bw, bh, item) in &layout.build_rects {
        if mx >= *bx && mx <= *bx + *bw && my >= *by && my <= *by + *bh {
            game.do_colony_add_build(colony_idx, item.clone());
            return;
        }
    }
}

// ── Technologie-Baum ─────────────────────────────────────────────────────

fn tech_categories() -> [TechCategory; 4] {
    [
        TechCategory::Antrieb,
        TechCategory::Waffen,
        TechCategory::Industrie,
        TechCategory::Panzerung,
    ]
}

fn tech_id_for(category: TechCategory, stage: u8) -> TechId {
    match (category, stage) {
        (TechCategory::Antrieb, 1) => TechId::AntriebStufe1,
        (TechCategory::Antrieb, 2) => TechId::AntriebStufe2,
        (TechCategory::Waffen, 1) => TechId::WaffenStufe1,
        (TechCategory::Waffen, 2) => TechId::WaffenStufe2,
        (TechCategory::Industrie, 1) => TechId::IndustrieStufe1,
        (TechCategory::Industrie, 2) => TechId::IndustrieStufe2,
        (TechCategory::Panzerung, 1) => TechId::PanzerungStufe1,
        (TechCategory::Panzerung, 2) => TechId::PanzerungStufe2,
        _ => TechId::AntriebStufe1,
    }
}

fn tech_tree_rects(sw: f32) -> Vec<(TechId, f32, f32, f32, f32)> {
    let categories = tech_categories();
    let col_w = (sw - 60.0) / 4.0;
    let mut out = Vec::new();
    for (i, cat) in categories.iter().enumerate() {
        let cx = 30.0 + i as f32 * col_w;
        let cy = 70.0;
        for stage in 1..=2u8 {
            let by = cy + 52.0 + (stage - 1) as f32 * 96.0;
            out.push((tech_id_for(*cat, stage), cx + 4.0, by, col_w - 20.0, 86.0));
        }
    }
    out
}

fn tech_tree_click(game: &mut GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let close = Button::new(sw - 120.0, 10.0, 100.0, 32.0, "Schliessen");
    if close.contains(mx, my) {
        game.screen = Screen::Galaxy;
        return;
    }
    for (tech_id, bx, by, bw, bh) in tech_tree_rects(sw) {
        if mx >= bx && mx <= bx + bw && my >= by && my <= by + bh {
            game.do_purchase_tech(tech_id);
            return;
        }
    }
}

// ── Kampf ────────────────────────────────────────────────────────────────

fn combat_weapon_rects(sw: f32, sh: f32) -> [(f32, f32, f32, f32, WeaponKind); 2] {
    let bw = 110.0;
    let bh = 34.0;
    let y = sh - 104.0;
    [
        (sw - 320.0, y, bw, bh, WeaponKind::Laser),
        (sw - 200.0, y, bw, bh, WeaponKind::Raketen),
    ]
}

fn combat_click(game: &mut GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let sh = screen_height();

    if game.combat.is_over() {
        let btn = Button::new(sw / 2.0 - 110.0, sh / 2.0 + 20.0, 220.0, 44.0, "Zurueck zur Galaxie");
        if btn.contains(mx, my) {
            game.record(SaveCommand::CombatFinish);
            finish_combat(game);
        }
        return;
    }

    // Waffen-Wahl (Spieler)
    if game.combat.current_is_player() {
        for (wx, wy, ww, wh, weapon) in combat_weapon_rects(sw, sh) {
            if mx >= wx && mx < wx + ww && my >= wy && my < wy + wh {
                game.combat.selected_weapon = weapon;
                game.record(SaveCommand::CombatWeapon { weapon });
                return;
            }
        }
    }

    // Auto-Schlacht (Spieler): Restkampf deterministisch abwickeln.
    if !game.combat.is_over() && game.combat.current_is_player() {
        let auto_btn = Button::new(sw - 600.0, sh - 60.0, 180.0, 42.0, "Auto-Schlacht");
        if auto_btn.contains(mx, my) {
            game.record(SaveCommand::CombatAuto);
            auto_resolve_combat(game);
            return;
        }
    }

    // Ruezug (Spieler): Flotte zieht sich zurueck.
    if !game.combat.is_over() && game.combat.current_is_player() {
        let retreat_btn = Button::new(sw - 400.0, sh - 60.0, 180.0, 42.0, "Zurueichen");
        if retreat_btn.contains(mx, my) {
            game.record(SaveCommand::CombatRetreat);
            retreat_combat(game);
            return;
        }
    }

    let btn = Button::new(sw - 200.0, sh - 60.0, 180.0, 42.0, "Ende Runde");
    if btn.contains(mx, my) {
        game.combat.end_turn();
        return;
    }

    let grid_w = GRID_W as f32 * COMBAT_TILE;
    let grid_h = GRID_H as f32 * COMBAT_TILE;
    let gx = (sw - grid_w) / 2.0;
    let gy = 60.0;
    if mx >= gx && mx < gx + grid_w && my >= gy && my < gy + grid_h {
        let tx = ((mx - gx) / COMBAT_TILE) as u32;
        let ty = ((my - gy) / COMBAT_TILE) as u32;
        if game.combat.current_is_player() {
            let target_idx = game
                .combat
                .ships
                .iter()
                .position(|s| s.alive() && s.x == tx && s.y == ty);
            if let Some(ti) = target_idx {
                if game.combat.targetable_ships().contains(&ti) {
                    let weapon = game.combat.selected_weapon;
                    game.combat.fire_at(ti, game.tech.waffen, weapon);
                    game.combat.end_turn();
                    game.record(SaveCommand::CombatFire { target: ti });
                    return;
                }
            }
            if game.combat.move_current(tx, ty) {
                game.combat.end_turn();
                game.record(SaveCommand::CombatMove { x: tx, y: ty });
                return;
            }
        }
    }
}

fn ai_action(game: &mut GameState) {
    if game.combat.is_over() {
        return;
    }
    let Some(idx) = game.combat.current_ship_idx() else { return };
    let ship_x = game.combat.ships[idx].x;
    let ship_y = game.combat.ships[idx].y;

    let targets = game.combat.targetable_ships();
    if !targets.is_empty() {
        let target = targets
            .iter()
            .copied()
            .min_by_key(|&t| game.combat.ships[t].hull + game.combat.ships[t].shields)
            .unwrap();
        // Taktik: Beschossene Ziele mit Schildern nimmt die KI mit
        // Raketen (durchdringen Schilde + AOE), sonst Laser. Leerer
        // Raketen-Vorrat erwuenscht zwangslaeufig Laser.
        let has_missiles = game.combat.ships[idx].missiles > 0;
        let weapon = if game.combat.ships[target].shields > 0 && has_missiles {
            WeaponKind::Raketen
        } else {
            WeaponKind::Laser
        };
        game.combat.fire_at(target, 0, weapon);
        game.combat.end_turn();
        return;
    }

    // Gegner = alle Schiffe der fremden Fraktion (KI kaempft gegen den
    // Spieler; generisch gehalten fuer spaetere Fraktionskombis).
    let me = game.combat.ships[idx].faction;
    let player_ships: Vec<(u32, u32)> = game
        .combat
        .ships
        .iter()
        .filter(|s| s.alive() && s.faction != me)
        .map(|s| (s.x, s.y))
        .collect();
    if player_ships.is_empty() {
        game.combat.end_turn();
        return;
    }
    let mut best: Option<(u32, u32)> = None;
    let mut best_dist = u32::MAX;
    for (tx, ty) in game.combat.reachable_tiles() {
        let d = player_ships
            .iter()
            .map(|(px, py)| {
                (tx as i32 - *px as i32).unsigned_abs() + (ty as i32 - *py as i32).unsigned_abs()
            })
            .min()
            .unwrap_or(u32::MAX);
        if d < best_dist {
            best_dist = d;
            best = Some((tx, ty));
        }
    }
    if let Some((tx, ty)) = best {
        let _ = (ship_x, ship_y);
        game.combat.move_current(tx, ty);
    }
    game.combat.end_turn();
}

/// Laesst den restlichen Taktikkampf automatisch (deterministisch) bis
/// zum Ende ablaufen - beide Seiten mit derselben einfachen Taktik.
fn auto_resolve_combat(game: &mut GameState) {
    if game.combat.is_over() {
        return;
    }
    // Safeguard: maximal 500 Halbzuege, dann notfalls beenden.
    for _ in 0..500 {
        if game.combat.is_over() {
            return;
        }
        if game.combat.current_ship().is_none() {
            return;
        }
        ai_action(game);
    }
}

/// Der Spieler bricht den Kampf ab: Die eigenen Schiffe kehren in ihr
/// Heimatsystem zurueck; der Systemeigentuemer bleibt unveraendert.
fn retreat_combat(game: &mut GameState) {
    if game.combat.is_over() || !game.combat.current_is_player() {
        return;
    }
    let system_id = game.combat.system_id;
    let player_fleet_id = game.combat.player_fleet_id;
    let enemy_fleet_id = game.combat.enemy_fleet_id;
    // Ruezug-Ziel:heimatische Kolonie (Rueckzug ins Mutterhaus), notfalls
    // das aktuelle System.
    let retreat_home = game
        .colonies
        .iter()
        .find(|c| c.owner == Faction::Player)
        .map(|c| c.system_id);
    let surviving_player: Vec<CombatShip> = game
        .combat
        .ships
        .iter()
        .filter(|s| s.alive() && s.faction == Faction::Player)
        .cloned()
        .collect();
    let surviving_enemy: Vec<CombatShip> = game
        .combat
        .ships
        .iter()
        .filter(|s| s.alive() && s.faction == Faction::Ai)
        .cloned()
        .collect();
    if let Some(fleet) = game.fleets.iter_mut().find(|f| f.id == player_fleet_id) {
        fleet.ships = surviving_player
            .iter()
            .map(|s| Ship {
                kind: s.kind,
                hull: s.hull,
                shields: s.shields,
            })
            .collect();
        fleet.system_id = retreat_home.or(Some(fleet.origin_id));
        fleet.target_id = None;
        fleet.turns_left = 0;
    }
    if let Some(fleet) = game.fleets.iter_mut().find(|f| f.id == enemy_fleet_id) {
        fleet.ships = surviving_enemy
            .iter()
            .map(|s| Ship {
                kind: s.kind,
                hull: s.hull,
                shields: s.shields,
            })
            .collect();
        // Der Verteidiger haelt seine Position im System.
    }
    game.fleets.retain(|f| f.ship_count() > 0 || f.in_transit());
    game.combat.deactivate();
    game.screen = Screen::Galaxy;
    game.selected_fleet = None;
    game.selected_system = Some(system_id);
    game.log
        .push("Kampf abgebrochen - Flotte zieht sich zurueck.".to_string());
    game.trim_log();
}

fn finish_combat(game: &mut GameState) {
    let Some(result) = game.combat.result else { return };
    let system_id = game.combat.system_id;
    let player_fleet_id = game.combat.player_fleet_id;
    let enemy_fleet_id = game.combat.enemy_fleet_id;
    let side_a = game.combat.side_a_faction;
    let side_b = game.combat.side_b_faction;
    // Sieger/-verlierer generisch ermitteln (KI kaempft gegen KI tauscht
    // nur die Seiten).
    let (winner, _loser, winner_fleet, loser_fleet) = match result {
        CombatResult::SideAWon => (side_a, side_b, player_fleet_id, enemy_fleet_id),
        CombatResult::SideBWon => (side_b, side_a, enemy_fleet_id, player_fleet_id),
    };
    let surviving_winner: Vec<CombatShip> = game
        .combat
        .ships
        .iter()
        .filter(|s| s.alive() && s.faction == winner)
        .cloned()
        .collect();

    if let Some(sys) = game.galaxy.systems.get_mut(system_id) {
        sys.owner = Some(winner);
    }
    // Eroberung: gegnerische Kolonie im System zerstoeren. Der Sieger
    // legt nur der Spieler automatisch eine Kolonie an (MoO2: Eroberer
    // braucht ein Kolonieschiff).
    game.colonies.retain(|c| c.system_id != system_id);
    if winner == Faction::Player {
        game.colonies
            .push(Colony::new(&game.galaxy.systems[system_id], Faction::Player));
    }
    game.fleets.retain(|f| f.id != loser_fleet);
    if let Some(fleet) = game.fleets.iter_mut().find(|f| f.id == winner_fleet) {
        fleet.ships = surviving_winner
            .iter()
            .map(|s| Ship {
                kind: s.kind,
                hull: s.hull,
                shields: s.shields,
            })
            .collect();
        fleet.system_id = Some(system_id);
        fleet.origin_id = system_id;
        fleet.target_id = None;
        fleet.turns_left = 0;
    }
    game.log.push(format!(
        "System {} erobert von {}!",
        game.galaxy.systems[system_id].name,
        winner.label()
    ));
    game.combat.deactivate();
    game.screen = Screen::Galaxy;
    game.selected_fleet = None;
    game.selected_system = Some(system_id);
    game.colony_open = winner == Faction::Player;
    game.check_outcome();
    game.trim_log();
}

// ---------------------------------------------------------------------------
// Zeichnen
// ---------------------------------------------------------------------------

/// Hotkey-Tab: wechselt die Auswahl der Reihe nach zu den eigenen
/// Kolonien und oeffnet jeweils das Kolonie-Panel.
fn cycle_player_colony(game: &mut GameState) {
    let ids: Vec<usize> = game
        .colonies
        .iter()
        .filter(|c| c.owner == Faction::Player)
        .map(|c| c.system_id)
        .collect();
    if ids.is_empty() {
        return;
    }
    let next = match game.selected_system {
        Some(sel) => ids.iter().position(|s| *s == sel).map(|p| (p + 1) % ids.len()),
        None => None,
    };
    let next = next.unwrap_or(0);
    game.selected_fleet = None;
    game.selected_system = Some(ids[next]);
    game.colony_open = true;
}

fn draw(game: &GameState, mx: f32, my: f32) {
    clear_background(Color::new(0.02, 0.03, 0.07, 1.0));
    draw_background_stars(game);
    match game.screen {
        Screen::Galaxy => draw_galaxy(game, mx, my),
        Screen::TechTree => draw_tech_tree(game, mx, my),
        Screen::Combat => draw_combat(game, mx, my),
        Screen::Diplomacy => draw_diplomacy(game, mx, my),
    }
    draw_event_banner(game);
    if let Some(outcome) = game.outcome {
        draw_outcome_overlay(game, outcome, mx, my);
    }
}

/// True, wenn der aktuelle Ereignis-Banner bereits abgelaufen ist.
fn banner_expired(game: &GameState) -> bool {
    match &game.banner {
        Some((_, t)) => game.turn.saturating_sub(*t) >= 3,
        None => true,
    }
}

/// Banner-Geometrie des Ereignis-Hinweises (None, falls keiner aktiv ist).
fn event_banner_rect(game: &GameState) -> Option<(f32, f32, f32, f32)> {
    if banner_expired(game) {
        return None;
    }
    let sw = screen_width();
    let bw = 380.0f32.min(sw - 40.0);
    let bh = 80.0;
    let bx = sw / 2.0 - bw / 2.0;
    let by = TOP_BAR_H + 10.0;
    Some((bx, by, bw, bh))
}

/// Ereignis-Banner: zeigt die letzte Zufalls-Ereignis-Meldung gut sichtbar
/// (MoO2-Feeling) fuer zwei Runden; ein Klick schliesst sie fruehzeitig.
fn draw_event_banner(game: &GameState) {
    let Some((msg, _)) = &game.banner else {
        return;
    };
    let Some((bx, by, bw, bh)) = event_banner_rect(game) else {
        return;
    };
    draw_panel(bx, by, bw, bh);
    draw_text_shadow(bx + 16.0, by + 10.0, 17.0, "EREIGNIS", GOLD);
    draw_text_shadow(bx + 16.0, by + 36.0, 14.0, msg, TEXT);
    draw_centered_text(
        "Klicken zum Schliessen",
        bx + bw / 2.0,
        by + bh - 13.0,
        10.0,
        TEXT_DIM,
    );
}

fn draw_outcome_overlay(game: &GameState, outcome: GameOutcome, mx: f32, my: f32) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.78));
    // Zentraler Panel-Rahmen
    let pw = 420.0;
    let ph = 230.0;
    draw_panel(sw / 2.0 - pw / 2.0, sh / 2.0 - 130.0, pw, ph);
    let (title, color) = match outcome {
        GameOutcome::Victory => ("SIEG!", GOLD),
        GameOutcome::Defeat => ("NIEDERLAGE", RED),
    };
    draw_centered_text(title, sw / 2.0, sh / 2.0 - 62.0, 40.0, color);
    let subtitle = match outcome {
        GameOutcome::Victory => "Die gesamte Galaxie gehoert dir.",
        GameOutcome::Defeat => "Alle Spielersysteme sind verloren.",
    };
    draw_centered_text(subtitle, sw / 2.0, sh / 2.0 + 2.0, 15.0, TEXT);
    let btn = Button::new(sw / 2.0 - 110.0, sh / 2.0 + 34.0, 220.0, 44.0, "Neues Spiel");
    draw_button(&btn, (mx, my));
    let hint = format!("Runde {}", game.turn);
    draw_centered_text(
        &hint,
        sw / 2.0,
        sh / 2.0 + 96.0,
        13.0,
        TEXT_DIM,
    );
}

fn draw_background_stars(game: &GameState) {
    let sw = screen_width();
    let sh = screen_height();
    // Nebel: drei weiche Schichten pro Nebel (hinten gezeichnet).
    let nebula_colors = [
        Color::new(0.42, 0.24, 0.62, 1.0),
        Color::new(0.18, 0.34, 0.62, 1.0),
        Color::new(0.18, 0.50, 0.48, 1.0),
        Color::new(0.55, 0.24, 0.40, 1.0),
    ];
    for (nx, ny, nr, ci) in &game.nebulae {
        let x = *nx * sw;
        let y = *ny * sh;
        let r = *nr * sh.min(sw);
        let c = nebula_colors[*ci as usize % nebula_colors.len()];
        draw_circle(x, y, r, Color::new(c.r, c.g, c.b, 0.045));
        draw_circle(x, y, r * 0.65, Color::new(c.r, c.g, c.b, 0.06));
        draw_circle(x, y, r * 0.35, Color::new(c.r, c.g, c.b, 0.08));
    }
    for (i, (nx, ny, r)) in game.background_stars.iter().enumerate() {
        let x = *nx * sw;
        let y = *ny * sh;
        // Sanftes Funkeln: Phase pro Stern, Alpha oszilliert.
        let tw =
            (0.75 + 0.25 * (get_time() * 1.4 + i as f64 * 0.9).sin()) as f32;
        draw_circle(x, y, *r, Color::new(0.9, 0.95, 1.0, 0.5 * tw));
    }
}

fn draw_galaxy(game: &GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let (_, my_, mw, mh) = game.map_rect();

    // Top-Bar (MoO2-Look: Stahlblau + Gold-Akzente)
    draw_rectangle(0.0, 0.0, sw, TOP_BAR_H, Color::new(0.05, 0.08, 0.14, 0.98));
    draw_line(0.0, 1.0, sw, 1.0, 1.0, Color::new(0.35, 0.48, 0.68, 0.6));
    draw_line(0.0, TOP_BAR_H - 1.5, sw, TOP_BAR_H - 1.5, 1.5, GOLD_DIM);
    draw_text_shadow(14.0, 30.0, 19.0, "GALACTIC 4X", GOLD);
    // Trennlinie nach dem Titel
    draw_line(196.0, 9.0, 196.0, TOP_BAR_H - 9.0, 1.0, Color::new(0.35, 0.48, 0.68, 0.5));
    let tech_btn = Button::new(sw - 168.0, 8.0, 154.0, 30.0, "Technologie");
    draw_button(&tech_btn, (mx, my));
    let diplo_btn = Button::new(sw - 330.0, 8.0, 154.0, 30.0, "Diplomatie");
    draw_button(&diplo_btn, (mx, my));

    // Statistik-Gruppen: kleines Label + grosser Wert
    let (inc_c, inc_r) = game.total_income();
    let player_sys = game
        .galaxy
        .systems
        .iter()
        .filter(|s| s.owner == Some(Faction::Player))
        .count();
    let ai_sys = game
        .galaxy
        .systems
        .iter()
        .filter(|s| s.owner == Some(Faction::Ai))
        .count();
    let ai2_sys = game
        .galaxy
        .systems
        .iter()
        .filter(|s| s.owner == Some(Faction::Ai2))
        .count();
    let ai3_sys = game
        .galaxy
        .systems
        .iter()
        .filter(|s| s.owner == Some(Faction::Ai3))
        .count();
    let stats: [(&str, String, Color); 5] = [
        ("RUNDE", game.turn.to_string(), TEXT),
        (
            "CREDITS",
            format!("{}  (+{})", game.credits, inc_c),
            GOLD,
        ),
        (
            "FORSCHUNG",
            format!("{}  (+{})", game.rp, inc_r),
            CYAN,
        ),
        (
            "SYSTEME",
            format!("{} / {}", player_sys, game.galaxy.systems.len()),
            TEXT,
        ),
        (
            "FEINDE",
            format!("KI {} / KI2 {} / KI3 {}", ai_sys, ai2_sys, ai3_sys),
            Color::new(0.95, 0.55, 0.45, 1.0),
        ),
    ];
    let mut stat_x = 216.0;
    for (label, value, color) in stats {
        draw_text(label, stat_x, 18.0, 9.5, TEXT_DIM);
        draw_text_shadow(stat_x, 37.0, 14.5, &value, color);
        stat_x += text_width(&value, 14.5) + 46.0;
    }

    // Sternenkarten-Rahmen mit goldenen Ecken
    let (map_x, map_y, map_w, map_h) = game.map_rect();
    let fx = map_x + 10.0;
    let fy = map_y + 10.0;
    let fw = map_w - 20.0;
    let fh = map_h - 20.0;
    draw_rectangle_lines(fx, fy, fw, fh, 1.0, Color::new(0.25, 0.35, 0.52, 0.5));
    let tick = 14.0;
    for (tx, ty, dx, dy) in [
        (fx, fy, 1.0, 1.0),
        (fx + fw, fy, -1.0, 1.0),
        (fx, fy + fh, 1.0, -1.0),
        (fx + fw, fy + fh, -1.0, -1.0),
    ] {
        draw_line(tx, ty, tx + tick * dx, ty, 2.0, GOLD_DIM);
        draw_line(tx, ty, tx, ty + tick * dy, 2.0, GOLD_DIM);
    }

    // Verbindungen (zweischichtig: weicher Glow + klare Linie) mit
    // wanderndem Lichtpuls - belebt die Sternbahnen wie in MoO2.
    for (idx, (a, b)) in game.galaxy.connections.iter().enumerate() {
        let (ax, ay) = game.system_pos(&game.galaxy.systems[*a]);
        let (bx, by) = game.system_pos(&game.galaxy.systems[*b]);
        draw_line(ax, ay, bx, by, 3.5, Color::new(0.28, 0.40, 0.60, 0.10));
        draw_line(ax, ay, bx, by, 1.0, Color::new(0.36, 0.52, 0.75, 0.5));
        let phase = ((get_time() * 0.22 + idx as f64 * 0.41) % 1.0) as f32;
        let lpx = ax + (bx - ax) * phase;
        let lpy = ay + (by - ay) * phase;
        draw_circle(lpx, lpy, 2.0, Color::new(0.60, 0.80, 1.0, 0.45));
    }

    // Reichweitenkreise fuer die ausgewaehlte Flotte
    draw_range_circles(game);

    // Systeme
    let pulse = (1.0 + 0.07 * get_time().sin()) as f32;
    for system in &game.galaxy.systems {
        let (sx, sy) = game.system_pos(system);
        if !game.is_explored(system.id) {
            // Unbekanntes System: dunkler Punkt + Fragezeichen
            draw_circle(sx, sy, 3.0, Color::new(0.40, 0.45, 0.55, 0.8));
            draw_text(
                "?",
                sx - 3.5,
                sy - 10.0,
                13.0,
                Color::new(0.45, 0.52, 0.62, 0.9),
            );
            continue;
        }
        if let Some(owner) = system.owner {
            draw_circle_lines(sx, sy, STAR_GLOW_RADIUS + 5.0, 2.0, owner.color());
        } else {
            // Neutrales System: grauer Ring
            draw_circle_lines(
                sx,
                sy,
                STAR_GLOW_RADIUS + 5.0,
                1.5,
                Color::new(0.55, 0.60, 0.68, 0.7),
            );
        }
        if game.selected_system == Some(system.id) {
            draw_circle_lines(
                sx,
                sy,
                (STAR_GLOW_RADIUS + 10.0) * pulse,
                2.5,
                GOLD,
            );
        }
        if game.selected_system == Some(system.id) {
            // Umlaufbahnen des gewaehlten Systems einzeichnen.
            for i in 0..system.planets.len() {
                let pr = STAR_GLOW_RADIUS + 8.0 + i as f32 * 4.0;
                draw_circle_lines(
                    sx,
                    sy,
                    pr,
                    1.0,
                    Color::new(0.85, 0.75, 0.4, 0.22),
                );
            }
        }
        for (i, planet) in system.planets.iter().enumerate() {
            let sel = game.selected_system == Some(system.id);
            let mut angle = i as f32 * 2.4 + 0.6;
            if sel {
                // Gewaehltes System: Planeten laufen langsam um den Stern.
                angle += get_time() as f32 * 0.35 * (1.0 + i as f32 * 0.25);
            }
            let pr = STAR_GLOW_RADIUS + 8.0 + i as f32 * 4.0;
            let px = sx + angle.cos() * pr;
            let py = sy + angle.sin() * pr;
            // Jeder dritte Planet bekommt einen Ring (deterministisch
            // ueber den Planetennamen gehasht).
            let ring_hash: u32 = planet.name.bytes().map(|b| b as u32).sum();
            let has_ring = ring_hash % 3 == 0;
            if has_ring {
                draw_ellipse_lines(
                    px,
                    py,
                    7.5,
                    2.6,
                    12.0,
                    1.0,
                    Color::new(0.9, 0.8, 0.5, 0.55),
                );
            }
            draw_circle(px, py, 4.2, planet.biome.color());
            // Lichtreflex: kleiner weisser Punkt oben links.
            draw_circle(
                px - 1.4,
                py - 1.4,
                1.5,
                Color::new(1.0, 1.0, 1.0, 0.45),
            );
        }
        // Stern: Glow (zwei Schichten) + heisser Kern, leicht funkelnd.
        let twinkle =
            (0.8 + 0.2 * (get_time() * 1.6 + system.id as f64 * 1.7).sin()) as f32;
        draw_circle(sx, sy, STAR_GLOW_RADIUS, Color::new(1.0, 1.0, 1.0, 0.10 * twinkle));
        draw_circle(
            sx,
            sy,
            STAR_GLOW_RADIUS * 0.62,
            Color::new(1.0, 1.0, 1.0, 0.10 * twinkle),
        );
        draw_circle(sx, sy, STAR_RADIUS, system.star_color.color());
        draw_circle(sx, sy, 3.5, Color::new(1.0, 1.0, 1.0, 0.85 * twinkle));
        let name_w = text_width(&system.name, 13.0);
        draw_text_shadow(
            sx - name_w / 2.0,
            sy + STAR_GLOW_RADIUS + 24.0,
            13.0,
            &system.name,
            TEXT,
        );
    }

    // Flotten
    for fleet in &game.fleets {
        // Feindflotten nur an bekannten Standorten zeichnen.
        if !game.fleet_known(fleet) {
            continue;
        }
        if let Some((nx, ny)) = fleet.normalized_pos(&game.galaxy.systems) {
            let (fx, fy) = game.fleet_pos(nx, ny);
            let color = fleet.owner.color();
            let rot = fleet_rotation(fleet, &game.galaxy.systems);
            // Gestrichelte Route, waehrend die Flotte unterwegs ist.
            if fleet.in_transit() {
                if let (Some(o), Some(t)) = (
                    game.galaxy.systems.get(fleet.origin_id),
                    fleet.target_id.and_then(|tid| game.galaxy.systems.get(tid)),
                ) {
                    let (ox, oy) = game.system_pos(o);
                    let (tx2, ty2) = game.system_pos(t);
                    let dx = tx2 - ox;
                    let dy = ty2 - oy;
                    let len = (dx * dx + dy * dy).sqrt();
                    let steps = ((len / 16.0) as i32).max(1);
                    for k in (0..steps).step_by(2) {
                        let f0 = k as f32 / steps as f32;
                        let f1 = (k + 1) as f32 / steps as f32;
                        draw_line(
                            ox + dx * f0,
                            oy + dy * f0,
                            ox + dx * f1,
                            oy + dy * f1,
                            1.5,
                            Color::new(color.r, color.g, color.b, 0.35),
                        );
                    }
                }
            }
            // Antriebsgluehen: pulsierender Kreis hinter der Flotte.
            if fleet.in_transit() {
                let ex = fx - rot.cos() * 11.0;
                let ey = fy - rot.sin() * 11.0;
                let throb = (0.55 + 0.45 * (get_time() * 9.0).sin()) as f32;
                draw_circle(
                    ex,
                    ey,
                    4.5,
                    Color::new(color.r, color.g, color.b, 0.30 * throb),
                );
                draw_circle(
                    ex,
                    ey,
                    2.2,
                    Color::new(1.0, 1.0, 1.0, 0.35 * throb),
                );
            }
            let pts = triangle_points(fx, fy, 9.0, rot);
            draw_triangle(pts[0], pts[1], pts[2], color);
            draw_triangle_lines(pts[0], pts[1], pts[2], 1.5, WHITE);
            draw_text(&format!("{}", fleet.ship_count()), fx - 6.0, fy - 10.0, 11.0, WHITE);
            if game.selected_fleet == Some(fleet.id) {
                draw_circle_lines(
                    fx,
                    fy,
                    15.0 * ((1.0 + 0.07 * get_time().sin()) as f32),
                    2.0,
                    GOLD,
                );
            }
        }
    }

    // System-Infopanel (MoO2: Sektor-Details bei Auswahl)
    if let Some(sid) = game.selected_system {
        if let Some(system) = game.galaxy.systems.get(sid) {
            if game.is_explored(sid) {
                let px = map_x + 18.0;
                let py = my_ + mh - 208.0;
                let pw = 252.0;
                draw_panel(px, py, pw, 192.0);
                draw_text_shadow(px + 12.0, py + 24.0, 15.0, &system.name, GOLD);
                let owner_label = match system.owner {
                    Some(f) => f.label(),
                    None => "Neutral",
                };
                draw_kv_row(px + 12.0, py + 46.0, "Herrscher", owner_label);
                draw_kv_row(px + 12.0, py + 66.0, "Stern", system.star_color.label());
                draw_kv_row(
                    px + 12.0,
                    py + 86.0,
                    "Planeten",
                    &format!("{}", system.planets.len()),
                );
                for (i, planet) in system.planets.iter().take(3).enumerate() {
                    let ry = py + 110.0 + i as f32 * 17.0;
                    draw_circle(
                        px + 18.0,
                        ry - 4.0,
                        4.0,
                        planet.biome.color(),
                    );
                    draw_text(
                        &format!("{} ({} {})", planet.name, planet.size.label(), planet.wealth.label()),
                        px + 28.0,
                        ry,
                        11.0,
                        Color::new(0.75, 0.82, 0.92, 1.0),
                    );
                }
                // Gebaeude der Kolonie (falls vorhanden)
                if let Some(colony) = game.colonies.iter().find(|c| c.system_id == sid) {
                    if !colony.buildings.is_empty() {
                        let labels: Vec<&str> =
                            colony.buildings.iter().map(|b| b.label()).collect();
                        let shown: Vec<&str> = labels.iter().take(3).copied().collect();
                        let suffix = if labels.len() > 3 { "..." } else { "" };
                        draw_kv_row(
                            px + 12.0,
                            py + 168.0,
                            "Gebaeude",
                            &format!("{}{}", shown.join(", "), suffix),
                        );
                    }
                }
            }
        }
    }

    // Flotten-Infopanel (bei Auswahl): Wer ist unterwegs, welche Schiffe
    // mit welchem Hull-Zustand.
    if let Some(fid) = game.selected_fleet {
        if let Some(fleet) = game.fleets.iter().find(|f| f.id == fid) {
            let alive: Vec<_> = fleet.ships.iter().filter(|s| s.alive()).collect();
            let pw = 236.0;
            let px = map_x + map_w - pw - 18.0;
            let ph = 58.0 + alive.len() as f32 * 20.0;
            let py = my_ + mh - 24.0 - ph;
            draw_panel(px, py, pw, ph);
            draw_text_shadow(px + 12.0, py + 22.0, 14.0, &format!("Flotte #{}", fleet.id), GOLD);
            let owner_label = fleet.owner.label();
            let ow = text_width(owner_label, 12.0);
            draw_text(owner_label, px + pw - ow - 12.0, py + 22.0, 12.0, fleet.owner.color());
            let mut sy = py + 42.0;
            for ship in alive {
                draw_text(&ship.kind.label(), px + 12.0, sy, 11.0, TEXT);
                draw_bar(
                    px + 118.0,
                    sy - 9.0,
                    64.0,
                    5.0,
                    ship.hull as f32 / ship.max_hull() as f32,
                    Color::new(0.3, 0.9, 0.4, 1.0),
                );
                draw_text(
                    &format!("{}/{}", ship.hull, ship.max_hull()),
                    px + 190.0,
                    sy,
                    10.5,
                    TEXT_DIM,
                );
                sy += 20.0;
            }
        }
    }

    // Flotten-Hinweis
    if game.selected_fleet.is_some() {
        let hint = "Ziel waehlen: klicke ein System";
        let hw = text_width(hint, 13.0);
        draw_text_shadow(mw / 2.0 - hw / 2.0, my_ + 24.0, 13.0, hint, GOLD);
    }

    // Runde beenden
    let end_btn = Button::new(mw - 190.0, my_ + mh - 54.0, 170.0, 40.0, "Runde beenden");
    draw_button(&end_btn, (mx, my));

    // Hinweis Speichern/Laden + Hotkeys
    #[cfg(not(target_arch = "wasm32"))]
    draw_text(
        "Speichern/Laden: F5 / F9    Hotkeys: E Runde, T Tech, D Diplomatie, Tab Kolonie",
        14.0,
        my_ + mh - 12.0,
        11.0,
        Color::new(0.55, 0.65, 0.80, 1.0),
    );
    #[cfg(target_arch = "wasm32")]
    draw_text(
        "Speichern/Laden: STRG+S / STRG+L    Hotkeys: E Runde, T Tech, D Diplomatie, Tab Kolonie",
        14.0,
        my_ + mh - 12.0,
        11.0,
        Color::new(0.55, 0.65, 0.80, 1.0),
    );

    // Rechtspanel
    if game.colony_open && game.selected_system.is_some() {
        draw_colony_panel(game, mx, my);
    } else {
        draw_info_panel(game, mx, my);
    }
}

/// Flaechiger Kreis um die ausgewaehlte, angedockte Flotte + Ringe um erreichbare Systeme.
fn draw_range_circles(game: &GameState) {
    let Some(fid) = game.selected_fleet else { return };
    let Some(fleet) = game.fleets.iter().find(|f| f.id == fid) else { return };
    if fleet.in_transit() {
        return;
    }
    let Some(origin) = fleet.system_id else { return };
    let Some(origin_sys) = game.galaxy.systems.get(origin) else { return };
    let (ox, oy) = game.system_pos(origin_sys);
    let drive = game.tech.antrieb;

    // Erreichbare Systeme (max. 3 Runden)
    let mut reachable: Vec<(usize, u32, f32)> = Vec::new(); // (sys_id, turns, pixel_dist)
    for system in &game.galaxy.systems {
        if system.id == origin {
            continue;
        }
        let turns = game.transit_turns(fid, system.id, drive);
        if turns <= 3 {
            let (sx, sy) = game.system_pos(system);
            let pixel_dist = (sx - ox).hypot(sy - oy);
            reachable.push((system.id, turns, pixel_dist));
        }
    }
    if reachable.is_empty() {
        return;
    }

    // Reichweitenkreis um den Ursprung
    let max_r = reachable.iter().map(|(_, _, d)| *d).fold(0.0_f32, f32::max);
    draw_circle_lines(
        ox,
        oy,
        max_r,
        2.0,
        Color::new(0.3, 0.9, 0.7, 0.35),
    );

    // Ringe um erreichbare Systeme
    for (sys_id, turns, _) in reachable {
        let Some(sys) = game.galaxy.systems.get(sys_id) else { continue };
        let (sx, sy) = game.system_pos(sys);
        draw_circle_lines(
            sx,
            sy,
            STAR_GLOW_RADIUS + 16.0,
            2.0,
            Color::new(0.3, 0.9, 0.7, 0.75),
        );
        draw_text(
            &format!("{}", turns),
            sx - 6.0,
            sy - STAR_GLOW_RADIUS - 20.0,
            12.0,
            Color::new(0.6, 1.0, 0.85, 1.0),
        );
    }
}

fn fleet_rotation(fleet: &Fleet, systems: &[StarSystem]) -> f32 {
    if let Some(tid) = fleet.target_id {
        if let (Some(origin), Some(target)) = (systems.get(fleet.origin_id), systems.get(tid)) {
            return (target.ny - origin.ny).atan2(target.nx - origin.nx);
        }
    }
    0.0
}

fn triangle_points(cx: f32, cy: f32, r: f32, rot: f32) -> [Vec2; 3] {
    [
        vec2(cx + r * rot.cos(), cy + r * rot.sin()),
        vec2(cx + r * 0.7 * (rot + 2.4).cos(), cy + r * 0.7 * (rot + 2.4).sin()),
        vec2(cx + r * 0.7 * (rot - 2.4).cos(), cy + r * 0.7 * (rot - 2.4).sin()),
    ]
}

fn draw_info_panel(game: &GameState, _mx: f32, _my: f32) {
    let sw = screen_width();
    let sh = screen_height();
    let px = sw - RIGHT_PANEL_W;
    draw_panel(px, TOP_BAR_H, RIGHT_PANEL_W, sh - TOP_BAR_H);

    let Some(sys_id) = game.selected_system else {
        draw_text("Kein System ausgewaehlt", px + 14.0, TOP_BAR_H + 34.0, 14.0, Color::new(0.6, 0.7, 0.85, 1.0));
        draw_text("Klicke ein System auf der Karte", px + 14.0, TOP_BAR_H + 56.0, 12.0, Color::new(0.5, 0.6, 0.75, 1.0));
        draw_log_panel(game, px, sh);
        return;
    };
    if !game.is_explored(sys_id) {
        draw_section_header(
            px + 12.0,
            TOP_BAR_H + 12.0,
            RIGHT_PANEL_W - 24.0,
            "Unbekanntes System",
        );
        draw_text(
            "Die Sensoren haben dieses System nicht erreicht.",
            px + 14.0,
            TOP_BAR_H + 50.0,
            12.0,
            Color::new(0.6, 0.68, 0.80, 1.0),
        );
        draw_text(
            "Scouts mit Sensorreichweite decken mehr auf.",
            px + 14.0,
            TOP_BAR_H + 68.0,
            11.0,
            Color::new(0.5, 0.58, 0.72, 1.0),
        );
        draw_log_panel(game, px, sh);
        return;
    };
    let system = &game.galaxy.systems[sys_id];
    let mut y = TOP_BAR_H + 12.0;

    draw_section_header(px + 12.0, y, RIGHT_PANEL_W - 24.0, &system.name);
    y += 32.0;
    draw_kv_row(px + 12.0, y, "Stern", system.star_color.label());
    y += 22.0;
    draw_kv_row(
        px + 12.0,
        y,
        "Eigentuemer",
        system.owner.map(|o| o.label()).unwrap_or("Frei"),
    );
    y += 22.0;
    draw_kv_row(
        px + 12.0,
        y,
        "Planeten",
        &format!("{}", system.planets.len()),
    );
    y += 26.0;

    draw_section_header(px + 12.0, y, RIGHT_PANEL_W - 24.0, "Planeten");
    y += 28.0;
    for planet in &system.planets {
        draw_text(&format!("• {}", planet.name), px + 16.0, y, 12.0, WHITE);
        draw_text(
            &format!(
                "{} / {} / {}",
                planet.biome.label(),
                planet.size.label(),
                planet.wealth.label()
            ),
            px + 16.0,
            y + 14.0,
            10.5,
            Color::new(0.7, 0.78, 0.9, 1.0),
        );
        y += 32.0;
    }

    let fleets_here: Vec<&Fleet> = game
        .fleets
        .iter()
        .filter(|f| f.system_id == Some(sys_id))
        .collect();
    if !fleets_here.is_empty() {
        draw_section_header(px + 12.0, y, RIGHT_PANEL_W - 24.0, "Flotten");
        y += 28.0;
        for fleet in fleets_here {
            draw_text(
                &format!("Flotte #{} ({})", fleet.id, fleet.owner.label()),
                px + 16.0,
                y,
                12.0,
                fleet.owner.color(),
            );
            y += 16.0;
            for ship in &fleet.ships {
                draw_text(
                    &format!(
                        "  {}  H:{}/{} S:{}/{} A:{}",
                        ship.kind.label(),
                        ship.hull,
                        ship.max_hull(),
                        ship.shields,
                        ship.max_shields(),
                        ship.kind.attack()
                    ),
                    px + 20.0,
                    y,
                    10.5,
                    Color::new(0.72, 0.80, 0.92, 1.0),
                );
                y += 13.0;
            }
            y += 6.0;
        }
    }

    draw_log_panel(game, px, sh);
}

/// Layout der Diplomatie-Ansicht: (px, y) je Fraktion + Button-Rechtecke.
fn diplomacy_layout() -> (f32, f32, f32) {
    let sw = screen_width();
    let pw = 620.0;
    (sw / 2.0 - pw / 2.0, 96.0, pw)
}

fn diplomacy_row_y(i: usize) -> f32 {
    diplomacy_layout().1 + i as f32 * 140.0
}

fn draw_diplomacy(game: &GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.025, 0.04, 0.085, 0.97));
    draw_text_shadow(30.0, 44.0, 24.0, "DIPLOMATIE", GOLD);
    let credits_label = format!("Credits: {}", game.credits);
    draw_text_shadow(sw - 220.0, 42.0, 15.0, &credits_label, GOLD);
    let close = Button::new(sw - 120.0, 8.0, 100.0, 30.0, "Schliessen");
    draw_button(&close, (mx, my));

    let (px, _, pw) = diplomacy_layout();
    for (i, st) in game.ai_states.iter().enumerate() {
        let f = GameState::faction_of_ai(i);
        let y = diplomacy_row_y(i);
        draw_panel(px, y, pw, 124.0);
        // Fraktionsfarbe + Name
        draw_rectangle(px + 16.0, y + 16.0, 10.0, 10.0, f.color());
        draw_text_shadow(px + 34.0, y + 26.0, 16.0, f.label(), TEXT);
        // Status
        let pact_status = if st.pact_turns > 0 {
            format!("Nichtangriffspakt: noch {} Runden", st.pact_turns)
        } else {
            "Kein Nichtangriffspakt".to_string()
        };
        draw_text(&pact_status, px + 18.0, y + 50.0, 12.0, TEXT_DIM);
        let trade_status = if st.trade {
            "Handelsabkommen: aktiv (+15% Einkommen)".to_string()
        } else {
            "Kein Handelsabkommen".to_string()
        };
        draw_text(&trade_status, px + 18.0, y + 68.0, 12.0, TEXT_DIM);
        // Angebots-Buttons
        let pact_btn = Button::new(px + 18.0, y + 82.0, 280.0, 30.0, "Nichtangriffspakt - 80 BC");
        let hover = pact_btn.contains(mx, my);
        let (bg_top, bg_bottom, border) = if hover {
            (
                Color::new(0.27, 0.41, 0.60, 1.0),
                Color::new(0.18, 0.28, 0.44, 1.0),
                GOLD,
            )
        } else {
            (
                Color::new(0.16, 0.23, 0.36, 1.0),
                Color::new(0.10, 0.15, 0.26, 1.0),
                PANEL_BORDER,
            )
        };
        draw_button(&pact_btn, (mx, my));
        let trade_btn = Button::new(px + 314.0, y + 82.0, 280.0, 30.0, "Handelsabkommen - 120 BC");
        draw_button(&trade_btn, (mx, my));
        let _ = (bg_top, bg_bottom, border);
    }
    draw_text(
        "ESC oder Klick ausserhalb schliesst das Fenster",
        px,
        sh - 40.0,
        11.0,
        TEXT_DIM,
    );
}

fn diplomacy_click(game: &mut GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let close = Button::new(sw - 120.0, 8.0, 100.0, 30.0, "Schliessen");
    if close.contains(mx, my) {
        game.screen = Screen::Galaxy;
        return;
    }
    let (px, _, pw) = diplomacy_layout();
    for i in 0..game.ai_states.len() {
        let y = diplomacy_row_y(i);
        if my < y || my > y + 124.0 || mx < px || mx > px + pw {
            continue;
        }
        let pact_btn = Button::new(px + 18.0, y + 82.0, 280.0, 30.0, "Nichtangriffspakt - 80 BC");
        if pact_btn.contains(mx, my) {
            game.do_diplomacy(i, 0);
            return;
        }
        let trade_btn = Button::new(px + 314.0, y + 82.0, 280.0, 30.0, "Handelsabkommen - 120 BC");
        if trade_btn.contains(mx, my) {
            game.do_diplomacy(i, 1);
            return;
        }
    }
    // Klick ausserhalb: schliessen
    game.screen = Screen::Galaxy;
}

fn draw_log_panel(game: &GameState, px: f32, sh: f32) {
    let y = sh - 196.0;
    // Fraktionen-Uebersicht direkt ueber dem Protokoll
    let fy = y - 84.0;
    draw_section_header(px + 12.0, fy, RIGHT_PANEL_W - 24.0, "FRAKTIONEN");
    for (i, f) in ALL_FACTIONS.iter().enumerate() {
        let sys = game.galaxy.systems.iter().filter(|s| s.owner == Some(*f)).count();
        let colonies = game.colonies.iter().filter(|c| c.owner == *f).count();
        let fleets = game.fleets.iter().filter(|fl| fl.owner == *f).count();
        let ly = fy + 24.0 + i as f32 * 16.0;
        draw_rectangle(px + 14.0, ly - 8.0, 8.0, 8.0, f.color());
        draw_text(
            &format!("{}: {} Sy. | {} Kol. | {} Fl.", f.label(), sys, colonies, fleets),
            px + 28.0,
            ly,
            10.5,
            TEXT,
        );
    }
    draw_section_header(px + 12.0, y, RIGHT_PANEL_W - 24.0, "PROTOKOLL");
    for (i, msg) in game.log.iter().rev().take(8).enumerate() {
        draw_text(
            msg,
            px + 14.0,
            y + 24.0 + i as f32 * 16.0,
            10.5,
            Color::new(0.72, 0.80, 0.92, 1.0),
        );
    }
}

fn draw_colony_panel(game: &GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let sh = screen_height();
    let px = sw - RIGHT_PANEL_W;
    draw_panel(px, TOP_BAR_H, RIGHT_PANEL_W, sh - TOP_BAR_H);

    let Some(layout) = colony_panel_layout(game) else {
        draw_text("Keine Kolonie", px + 14.0, TOP_BAR_H + 34.0, 14.0, WHITE);
        return;
    };
    let sys_id = game.selected_system.unwrap();
    let system = &game.galaxy.systems[sys_id];
    let colony_idx = game
        .colonies
        .iter()
        .position(|c| c.system_id == sys_id)
        .unwrap();
    let colony = &game.colonies[colony_idx];

    let y0 = layout.y0;
    draw_section_header(
        layout.cx,
        y0,
        layout.cw,
        &format!("Kolonie - {}", system.name),
    );

    // Bevölkerung
    draw_text(
        &format!("Bevoelkerung: {}", colony.population),
        layout.cx,
        y0 + 46.0,
        14.0,
        WHITE,
    );
    if !colony.is_balanced() {
        draw_text(
            "Nicht balanciert!",
            layout.cx + layout.cw - 112.0,
            y0 + 46.0,
            12.0,
            Color::new(1.0, 0.45, 0.4, 1.0),
        );
    }

    // Verteilung
    let labels = ["Nahrung", "Industrie", "Forschung"];
    let values = [colony.farming, colony.production, colony.science];
    for field in 0..3 {
        let row_y = layout.dist_row_y[field];
        draw_text(
            labels[field],
            layout.cx,
            row_y + 16.0,
            13.0,
            Color::new(0.75, 0.82, 0.92, 1.0),
        );
        draw_text(
            &values[field].to_string(),
            layout.cx + layout.cw - 92.0,
            row_y + 17.0,
            15.0,
            WHITE,
        );
        draw_circle_button(
            layout.minus[field].0,
            layout.minus[field].1,
            10.0,
            "-",
            (mx, my),
        );
        draw_circle_button(
            layout.plus[field].0,
            layout.plus[field].1,
            10.0,
            "+",
            (mx, my),
        );
    }

    // Einkommen
    let inc_c = colony.credits_per_turn(game.tech.industrie);
    let inc_r = colony.rp_per_turn();
    draw_kv_row(layout.cx, layout.income_y, "Credits/Runde", &format!("+{}", inc_c));
    draw_kv_row(layout.cx, layout.income_y + 20.0, "RP/Runde", &format!("+{}", inc_r));

    // Warteschlange
    draw_section_header(layout.cx, layout.queue_y, layout.cw, "Warteschlange (Klick = abbrechen)");
    let mut qy = layout.queue_start_y;
    if colony.queue.is_empty() {
        draw_text("Leer", layout.cx + 4.0, qy + 14.0, 12.0, Color::new(0.5, 0.6, 0.75, 1.0));
    } else {
        for item in &colony.queue {
            let total = item.item.duration() as f32;
            let progress = 1.0 - item.turns_left as f32 / total;
            draw_text(
                &format!("{} ({} R.)", item.item.label(), item.turns_left),
                layout.cx + 4.0,
                qy + 12.0,
                11.5,
                WHITE,
            );
            draw_bar(
                layout.cx + 4.0,
                qy + 15.0,
                layout.cw - 8.0,
                5.0,
                progress,
                Color::new(0.35, 0.80, 0.45, 1.0),
            );
            qy += 24.0;
        }
    }

    // Bauen (MoO2-Knopf-Look: Verlauf + Bevel + Gold-Rahmen bei Hover)
    draw_section_header(layout.cx, layout.build_header_y, layout.cw, "Bauen");
    for (bx, by, bw, bh, item) in &layout.build_rects {
        let hover = mx >= *bx && mx <= *bx + *bw && my >= *by && my <= *by + *bh;
        let (bg_top, bg_bottom) = if hover {
            (
                Color::new(0.27, 0.41, 0.60, 1.0),
                Color::new(0.18, 0.28, 0.44, 1.0),
            )
        } else {
            (
                Color::new(0.16, 0.23, 0.36, 1.0),
                Color::new(0.10, 0.15, 0.26, 1.0),
            )
        };
        draw_rectangle(*bx, *by, *bw, *bh * 0.5, bg_top);
        draw_rectangle(*bx, *by + *bh * 0.5, *bw, *bh * 0.5, bg_bottom);
        let border = if hover { GOLD } else { PANEL_BORDER };
        draw_rectangle_lines(*bx, *by, *bw, *bh, 1.0, border);
        let label = item.label();
        draw_text_shadow(bx + 10.0, by + 16.0, 11.5, label, TEXT);
        let cost_text = format!("{} BC", item.cost());
        let cost_w = text_width(&cost_text, 10.5);
        draw_text_shadow(
            bx + bw - cost_w - 10.0,
            by + 16.0,
            10.5,
            &cost_text,
            GOLD_DIM,
        );
    }

    // Schließen
    draw_button(&layout.close, (mx, my));
}

fn draw_tech_tree(game: &GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.025, 0.04, 0.085, 0.97));

    draw_text_shadow(30.0, 44.0, 24.0, "TECHNOLOGIEBAUM", GOLD);
    let rp_label = format!("RP: {}", game.rp);
    draw_text_shadow(sw - 150.0, 42.0, 15.0, &rp_label, CYAN);
    let close = Button::new(sw - 120.0, 8.0, 100.0, 30.0, "Schliessen");
    draw_button(&close, (mx, my));

    let categories = tech_categories();
    let col_w = (sw - 60.0) / 4.0;
    // Verbinder-Linien zwischen den Stufen (zuerst zeichnen, damit die
    // Knospen darueber liegen)
    for i in 0..categories.len() {
        let cx = 30.0 + i as f32 * col_w;
        let mid_x = cx + 4.0 + (col_w - 20.0) / 2.0;
        draw_line(
            mid_x,
            70.0 + 52.0 + 86.0,
            mid_x,
            70.0 + 52.0 + 96.0,
            2.0,
            Color::new(0.40, 0.53, 0.74, 0.8),
        );
    }
    for (i, cat) in categories.iter().enumerate() {
        let cx = 30.0 + i as f32 * col_w;
        let cy = 70.0;
        draw_section_header(cx, cy, col_w - 12.0, cat.label());
        draw_text(
            cat.description(),
            cx + 8.0,
            cy + 40.0,
            12.0,
            TEXT_DIM,
        );
        let level = game.tech.level(*cat);
        for stage in 1..=2u8 {
            let tech_id = tech_id_for(*cat, stage);
            let by = cy + 52.0 + (stage - 1) as f32 * 96.0;
            let btn = Button::new(cx + 4.0, by, col_w - 20.0, 86.0, tech_id.name());
            let purchased = level >= stage;
            let available = level == stage - 1;
            let hover = available && btn.contains(mx, my);
            let (bg_top, bg_bottom, border) = if purchased {
                (
                    Color::new(0.16, 0.36, 0.24, 1.0),
                    Color::new(0.11, 0.26, 0.17, 1.0),
                    GREEN,
                )
            } else if available {
                if hover {
                    (
                        Color::new(0.27, 0.41, 0.60, 1.0),
                        Color::new(0.18, 0.28, 0.44, 1.0),
                        GOLD,
                    )
                } else {
                    (
                        Color::new(0.16, 0.23, 0.36, 1.0),
                        Color::new(0.10, 0.15, 0.26, 1.0),
                        PANEL_BORDER,
                    )
                }
            } else {
                (
                    Color::new(0.09, 0.12, 0.19, 1.0),
                    Color::new(0.07, 0.09, 0.15, 1.0),
                    Color::new(0.28, 0.33, 0.43, 1.0),
                )
            };
            draw_rectangle(btn.x, btn.y, btn.w, btn.h * 0.5, bg_top);
            draw_rectangle(btn.x, btn.y + btn.h * 0.5, btn.w, btn.h * 0.5, bg_bottom);
            draw_rectangle_lines(btn.x, btn.y, btn.w, btn.h, 1.0, border);
            let name_color = if purchased {
                GREEN
            } else if available {
                TEXT
            } else {
                TEXT_DIM
            };
            draw_text_shadow(
                btn.x + 12.0,
                btn.y + 22.0,
                15.0,
                tech_id.name(),
                name_color,
            );
            draw_text(
                tech_id.description(),
                btn.x + 12.0,
                btn.y + 40.0,
                12.0,
                TEXT_DIM,
            );
            let (status, status_color) = if purchased {
                ("Erforscht".to_string(), GREEN)
            } else if available {
                (format!("{} RP - klicken", tech_id.cost()), GOLD)
            } else {
                ("Gesperrt".to_string(), TEXT_DIM)
            };
            draw_text_shadow(
                btn.x + 12.0,
                btn.y + 62.0,
                12.0,
                &status,
                status_color,
            );
        }
    }
}

/// Prozedurales Schiff-Sprite je Schiffsklasse. Alle Sprites zeigen in
/// Richtung +x (Bug); `facing = -1` spiegelt sie (KI-Flotten).
fn draw_ship_sprite(cx: f32, cy: f32, s: f32, kind: ShipKind, color: Color, facing: f32) {
    let dark = Color::new(color.r * 0.40, color.g * 0.40, color.b * 0.40, 1.0);
    let mx = |dx: f32| cx + dx * facing;
    match kind {
        ShipKind::Scout => {
            // Raute mit kantigem Bug
            let p0 = Vec2::new(mx(s), cy);
            let p1 = Vec2::new(cx, cy - s * 0.65);
            let p2 = Vec2::new(mx(-s * 0.8), cy);
            let p3 = Vec2::new(cx, cy + s * 0.65);
            draw_triangle(p0, p1, p2, color);
            draw_triangle(p0, p2, p3, color);
            draw_line(p0.x, p0.y, p1.x, p1.y, 1.0, WHITE);
            draw_line(p1.x, p1.y, p2.x, p2.y, 1.0, WHITE);
            draw_line(p2.x, p2.y, p3.x, p3.y, 1.0, WHITE);
            draw_line(p3.x, p3.y, p0.x, p0.y, 1.0, WHITE);
        }
        ShipKind::Kolonieschiff => {
            // Breiter Rumpf + Kuppel (Modul)
            draw_rectangle(cx - s * 0.95, cy - s * 0.42, s * 1.9, s * 0.84, dark);
            draw_rectangle(cx - s * 0.95, cy - s * 0.42, s * 1.9, s * 0.42, color);
            draw_circle(mx(-s * 0.15), cy - s * 0.42, s * 0.34, Color::new(0.75, 0.85, 1.0, 1.0));
            draw_rectangle_lines(
                cx - s * 0.95,
                cy - s * 0.42,
                s * 1.9,
                s * 0.84,
                1.0,
                WHITE,
            );
        }
        ShipKind::Zerstoerer => {
            // Pfeil/Keil mit Antriebsgluehen
            let tip = Vec2::new(mx(s), cy);
            let b1 = Vec2::new(mx(-s * 0.7), cy - s * 0.7);
            let b2 = Vec2::new(mx(-s * 0.7), cy + s * 0.7);
            draw_triangle(tip, b1, b2, color);
            draw_line(tip.x, tip.y, b1.x, b1.y, 1.2, WHITE);
            draw_line(b1.x, b1.y, b2.x, b2.y, 1.2, WHITE);
            draw_line(b2.x, b2.y, tip.x, tip.y, 1.2, WHITE);
            // Antriebsgluehen hinten
            draw_circle(mx(-s * 0.85), cy, s * 0.22, Color::new(0.4, 0.8, 1.0, 0.8));
        }
        ShipKind::Kreuzer => {
            // Schlanger Rumpf mit zwei Nebengeruesten + kantiger Bug
            draw_rectangle(cx - s * 1.0, cy - s * 0.22, s * 2.0, s * 0.44, dark);
            draw_rectangle(cx - s * 1.0, cy - s * 0.62, s * 1.3, s * 0.26, color);
            draw_rectangle(cx - s * 1.0, cy + s * 0.36, s * 1.3, s * 0.26, color);
            // Bug
            let tip = Vec2::new(mx(s * 1.3), cy);
            let t1 = Vec2::new(mx(s * 0.6), cy - s * 0.3);
            let t2 = Vec2::new(mx(s * 0.6), cy + s * 0.3);
            draw_triangle(tip, t1, t2, color);
            draw_line(tip.x, tip.y, t1.x, t1.y, 1.0, WHITE);
            draw_line(tip.x, tip.y, t2.x, t2.y, 1.0, WHITE);
            // Umriss + Brueckenlicht + Antriebe
            draw_rectangle_lines(cx - s * 1.0, cy - s * 0.62, s * 1.3, s * 0.26, 1.0, WHITE);
            draw_rectangle_lines(cx - s * 1.0, cy + s * 0.36, s * 1.3, s * 0.26, 1.0, WHITE);
            draw_circle(cx - s * 0.2, cy, s * 0.12, GOLD);
            draw_circle(mx(-s * 1.1), cy, s * 0.18, Color::new(0.4, 0.8, 1.0, 0.8));
        }
        ShipKind::Schlachtschiff => {
            // Langgestreckter Rumpf + Aufbruch + Brueckenlicht
            draw_rectangle(cx - s * 1.1, cy - s * 0.5, s * 2.2, s, dark);
            draw_rectangle(cx - s * 1.1, cy - s * 0.5, s * 2.2, s * 0.5, color);
            // Bugspitze
            let tip = Vec2::new(mx(s * 1.45), cy);
            let t1 = Vec2::new(mx(s * 1.1), cy - s * 0.5);
            let t2 = Vec2::new(mx(s * 1.1), cy + s * 0.5);
            draw_triangle(tip, t1, t2, color);
            draw_line(tip.x, tip.y, t1.x, t1.y, 1.2, WHITE);
            draw_line(tip.x, tip.y, t2.x, t2.y, 1.2, WHITE);
            // Aufbruch
            draw_rectangle(cx - s * 0.35, cy - s * 0.78, s * 0.7, s * 0.32, color);
            draw_rectangle_lines(cx - s * 0.35, cy - s * 0.78, s * 0.7, s * 0.32, 1.0, WHITE);
            draw_rectangle_lines(cx - s * 1.1, cy - s * 0.5, s * 2.2, s, 1.0, WHITE);
            // Brueckenlicht
            draw_circle(cx - s * 0.0, cy - s * 0.62, s * 0.10, GOLD);
            // Antriebe
            draw_circle(mx(-s * 1.2), cy - s * 0.2, s * 0.16, Color::new(0.4, 0.8, 1.0, 0.8));
            draw_circle(mx(-s * 1.2), cy + s * 0.2, s * 0.16, Color::new(0.4, 0.8, 1.0, 0.8));
        }
        ShipKind::Bomber => {
            // Kompakter Rumpf mit Bombenschacht + spitzen Fluegeln
            let p0 = Vec2::new(mx(s * 1.15), cy);
            let p1 = Vec2::new(cx - s * 0.2, cy - s * 0.85);
            let p2 = Vec2::new(cx - s * 0.9, cy - s * 0.3);
            let p3 = Vec2::new(cx - s * 0.9, cy + s * 0.3);
            let p4 = Vec2::new(cx - s * 0.2, cy + s * 0.85);
            draw_triangle(p0, p1, p2, dark);
            draw_triangle(p0, p4, p3, dark);
            draw_triangle(p0, p2, p3, color);
            draw_line(p0.x, p0.y, p1.x, p1.y, 1.0, WHITE);
            draw_line(p0.x, p0.y, p4.x, p4.y, 1.0, WHITE);
            // Bombenschacht
            draw_rectangle(cx - s * 0.35, cy - s * 0.18, s * 0.5, s * 0.36, dark);
            draw_rectangle_lines(cx - s * 0.35, cy - s * 0.18, s * 0.5, s * 0.36, 1.0, WHITE);
            // Cockpit
            draw_circle(cx + s * 0.45, cy, s * 0.12, Color::new(1.0, 0.85, 0.4, 0.9));
            // Antriebe
            draw_circle(mx(-s * 0.95), cy - s * 0.18, s * 0.14, Color::new(1.0, 0.6, 0.3, 0.8));
            draw_circle(mx(-s * 0.95), cy + s * 0.18, s * 0.14, Color::new(1.0, 0.6, 0.3, 0.8));
        }
        ShipKind::Jaeger => {
            // Schmaler Pfeil mit grossen Fluegeln (Schnelljaeger)
            let tip = Vec2::new(mx(s * 1.2), cy);
            let wing1 = Vec2::new(cx - s * 0.9, cy - s * 0.9);
            let wing2 = Vec2::new(cx - s * 0.9, cy + s * 0.9);
            let tail = Vec2::new(cx - s * 0.3, cy);
            draw_triangle(tip, wing1, tail, color);
            draw_triangle(tip, wing2, tail, dark);
            draw_line(tip.x, tip.y, wing1.x, wing1.y, 1.0, WHITE);
            draw_line(tip.x, tip.y, wing2.x, wing2.y, 1.0, WHITE);
            // Cockpit
            draw_circle(cx + s * 0.25, cy, s * 0.14, Color::new(0.5, 0.9, 1.0, 0.9));
            // Antriebe
            draw_circle(mx(-s * 0.85), cy - s * 0.12, s * 0.12, Color::new(0.4, 0.8, 1.0, 0.8));
            draw_circle(mx(-s * 0.85), cy + s * 0.12, s * 0.12, Color::new(0.4, 0.8, 1.0, 0.8));
        }
    }
}

fn draw_combat(game: &GameState, mx: f32, my: f32) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.02, 0.03, 0.06, 0.97));

    draw_text_shadow(24.0, 34.0, 20.0, "TAKTISCHER KAMPF", GOLD);
    draw_text(
        &format!("Runde {}", game.combat.round),
        sw - 140.0,
        32.0,
        14.0,
        TEXT_DIM,
    );

    let grid_w = GRID_W as f32 * COMBAT_TILE;
    let grid_h = GRID_H as f32 * COMBAT_TILE;
    let gx = (sw - grid_w) / 2.0;
    let gy = 60.0;

    // Gitter (Rahmen + Felder im Wechsel)
    draw_rectangle(gx - 3.0, gy - 3.0, grid_w + 6.0, grid_h + 6.0, Color::new(0.05, 0.08, 0.14, 1.0));
    draw_rectangle_lines(gx - 3.0, gy - 3.0, grid_w + 6.0, grid_h + 6.0, 1.5, PANEL_BORDER);
    for y in 0..GRID_H {
        for x in 0..GRID_W {
            let x_px = gx + x as f32 * COMBAT_TILE;
            let y_px = gy + y as f32 * COMBAT_TILE;
            let color = if (x + y) % 2 == 0 {
                Color::new(0.09, 0.11, 0.18, 1.0)
            } else {
                Color::new(0.11, 0.14, 0.21, 1.0)
            };
            draw_rectangle(x_px, y_px, COMBAT_TILE, COMBAT_TILE, color);
        }
    }
    // Duenne Gitterlinien
    for x in 0..=GRID_W {
        let x_px = gx + x as f32 * COMBAT_TILE;
        draw_line(x_px, gy, x_px, gy + grid_h, 1.0, Color::new(0.30, 0.42, 0.62, 0.25));
    }
    for y in 0..=GRID_H {
        let y_px = gy + y as f32 * COMBAT_TILE;
        draw_line(gx, y_px, gx + grid_w, y_px, 1.0, Color::new(0.30, 0.42, 0.62, 0.25));
    }

    // Erreichbare Felder
    let reachable = game.combat.reachable_tiles();
    for (rx, ry) in reachable {
        let x_px = gx + rx as f32 * COMBAT_TILE;
        let y_px = gy + ry as f32 * COMBAT_TILE;
        draw_rectangle(
            x_px,
            y_px,
            COMBAT_TILE,
            COMBAT_TILE,
            Color::new(0.20, 0.45, 0.35, 0.55),
        );
    }

    // Zielbare Gegner
    let targetable = game.combat.targetable_ships();
    for &ti in &targetable {
        let s = &game.combat.ships[ti];
        let x_px = gx + s.x as f32 * COMBAT_TILE;
        let y_px = gy + s.y as f32 * COMBAT_TILE;
        draw_rectangle_lines(
            x_px,
            y_px,
            COMBAT_TILE,
            COMBAT_TILE,
            2.5,
            Color::new(1.0, 0.4, 0.3, 1.0),
        );
    }

    // Schadensvorschau ueber dem schwebenden feindlichen Ziel
    if !game.combat.is_over() && game.combat.current_is_player() {
        if mx >= gx && mx < gx + grid_w && my >= gy && my < gy + grid_h {
            let tx = ((mx - gx) / COMBAT_TILE) as u32;
            let ty = ((my - gy) / COMBAT_TILE) as u32;
            let hovered = game
                .combat
                .ships
                .iter()
                .position(|s| s.alive() && s.x == tx && s.y == ty);
            if let Some(ti) = hovered {
                if targetable.contains(&ti) {
                    let dmg = game.combat.preview_damage(ti, game.tech.waffen);
                    let x_px = gx + tx as f32 * COMBAT_TILE;
                    let y_px = gy + ty as f32 * COMBAT_TILE;
                    draw_text(
                        &format!("-{}", dmg),
                        x_px + COMBAT_TILE / 2.0 - 11.0,
                        y_px - 4.0,
                        14.0,
                        Color::new(1.0, 0.55, 0.35, 1.0),
                    );
                }
            }
        }
    }

    // Schiffe (prozedurale Sprites je Schiffsklasse + Actor-Ring + Effekte)
    for (i, s) in game.combat.ships.iter().enumerate() {
        let x_px = gx + s.x as f32 * COMBAT_TILE;
        let y_px = gy + s.y as f32 * COMBAT_TILE;
        let cx = x_px + COMBAT_TILE / 2.0;
        let cy = y_px + COMBAT_TILE / 2.0;
        let r = COMBAT_TILE * 0.35;
        if !s.alive() {
            // Explosion: zwei Runden lang sichtbar (Schrumpfung + Verblassung)
            if s.death_round > 0 {
                let age = game.combat.round.saturating_sub(s.death_round) as f32;
                if age <= 1.5 {
                    let er = COMBAT_TILE * (0.30 - age * 0.10).max(0.05);
                    let a = (0.6 - age * 0.25).max(0.05);
                    draw_circle(cx, cy, er, Color::new(1.0, 0.45, 0.15, a));
                    draw_circle(cx, cy, er * 0.55, Color::new(1.0, 0.90, 0.50, a));
                }
            }
            continue;
        }
        // Schattenwurf unter dem Schiff
        draw_circle(cx + 2.0, cy + 3.0, r * 0.85, Color::new(0.0, 0.0, 0.0, 0.45));
        let facing = if s.faction == Faction::Player { 1.0 } else { -1.0 };
        draw_ship_sprite(cx, cy, COMBAT_TILE * 0.30, s.kind, s.faction.color(), facing);
        // Treffer-Blitz: gelbweisser Overlay, solange der Pulse laeuft
        if game.combat.hit_pulse > 0 {
            if let Some((_, tgt, _)) = game.combat.last_hit {
                if tgt == i {
                    let a = game.combat.hit_pulse as f32 / 3.0;
                    draw_circle(
                        cx,
                        cy,
                        r * (1.0 + 0.3 * (1.0 - a)),
                        Color::new(1.0, 0.95, 0.7, 0.55 * a),
                    );
                }
            }
        }
        if game.combat.current_ship_idx() == Some(i) {
            let pulse = (1.0 + 0.06 * get_time().sin()) as f32;
            draw_circle_lines(cx, cy, (r + 4.0) * pulse, 3.0, GOLD);
        }
        draw_bar(
            x_px + 6.0,
            y_px + COMBAT_TILE - 12.0,
            COMBAT_TILE - 12.0,
            4.0,
            s.shields as f32 / s.max_shields as f32,
            Color::new(0.4, 0.7, 1.0, 1.0),
        );
        draw_bar(
            x_px + 6.0,
            y_px + COMBAT_TILE - 6.0,
            COMBAT_TILE - 12.0,
            4.0,
            s.hull as f32 / s.max_hull as f32,
            Color::new(0.3, 0.9, 0.4, 1.0),
        );
    }

    // Waffen-Blitz: Linie vom Schuetzen zum Ziel (solange der Pulse laeuft)
    if game.combat.hit_pulse > 0 {
        if let Some((src, tgt, _)) = game.combat.last_hit {
            if let (Some(a_ship), Some(b_ship)) =
                (game.combat.ships.get(src), game.combat.ships.get(tgt))
            {
                let ax = gx + a_ship.x as f32 * COMBAT_TILE + COMBAT_TILE / 2.0;
                let ay = gy + a_ship.y as f32 * COMBAT_TILE + COMBAT_TILE / 2.0;
                let bx = gx + b_ship.x as f32 * COMBAT_TILE + COMBAT_TILE / 2.0;
                let by = gy + b_ship.y as f32 * COMBAT_TILE + COMBAT_TILE / 2.0;
                let a = game.combat.hit_pulse as f32 / 3.0;
                let beam = if game.combat.selected_weapon == WeaponKind::Laser {
                    Color::new(1.0, 0.90, 0.35, 0.75 * a)
                } else {
                    Color::new(1.0, 0.50, 0.30, 0.75 * a)
                };
                draw_line(ax, ay, bx, by, 2.5, beam);
                draw_circle(bx, by, 5.0, Color::new(1.0, 0.90, 0.60, 0.8 * a));
            }
        }
    }

    // Initiative-Leiste
    let order_y = gy + grid_h + 12.0;
    draw_text(
        "Initiative:",
        gx,
        order_y + 14.0,
        13.0,
        Color::new(0.7, 0.8, 0.9, 1.0),
    );
    let mut ox = gx + 84.0;
    for (k, &idx) in game.combat.turn_order.iter().enumerate() {
        let s = &game.combat.ships[idx];
        if !s.alive() {
            continue;
        }
        let is_current = k == game.combat.current_idx;
        let label = format!("{} {}", if is_current { ">" } else { "" }, s.kind.label());
        let color = if is_current {
            GOLD
        } else {
            s.faction.color()
        };
        draw_text(&label, ox, order_y + 14.0, 12.0, color);
        ox += 96.0;
    }

    // Log
    let log_y = order_y + 28.0;
    draw_section_header(gx, log_y, grid_w, "KAMPF-PROTOKOLL");
    for (i, msg) in game.combat.log.iter().rev().take(6).enumerate() {
        draw_text(
            msg,
            gx + 6.0,
            log_y + 36.0 + i as f32 * 16.0,
            11.0,
            Color::new(0.75, 0.82, 0.92, 1.0),
        );
    }

    // Waffen-Wahl (Spieler)
    if !game.combat.is_over() && game.combat.current_is_player() {
        let missiles_left = game.combat.current_ship().map(|s| s.missiles).unwrap_or(0);
        for (wx, wy, ww, wh, weapon) in combat_weapon_rects(sw, sh) {
            let selected = game.combat.selected_weapon == weapon;
            let btn = Button::new(wx, wy, ww, wh, weapon.label());
            draw_button(&btn, (mx, my));
            if weapon == WeaponKind::Raketen {
                // Raketen-Vorrat des aktuellen Schiffes anzeigen.
                let stock_color = if missiles_left == 0 {
                    Color::new(0.9, 0.4, 0.35, 1.0)
                } else {
                    GOLD_DIM
                };
                let stock = format!("x{}", missiles_left);
                let stock_w = text_width(&stock, 12.0);
                draw_text_shadow(
                    wx + ww - stock_w - 8.0,
                    wy + wh / 2.0 - 7.0,
                    12.0,
                    &stock,
                    stock_color,
                );
            }
            draw_button(&btn, (mx, my));
            // Auswahl-Rahmen + Indikator
            if selected {
                draw_rectangle_lines(
                    wx - 1.0,
                    wy - 1.0,
                    ww + 2.0,
                    wh + 2.0,
                    2.0,
                    Color::new(1.0, 0.95, 0.4, 1.0),
                );
                draw_circle(wx + ww - 12.0, wy + wh / 2.0, 5.0, Color::new(1.0, 0.95, 0.4, 1.0));
            }
            draw_text(
                weapon.description(),
                wx,
                wy + wh + 12.0,
                10.0,
                Color::new(0.65, 0.75, 0.85, 1.0),
            );
        }
    }

    // Auto-Schlacht (Spieler)
    if !game.combat.is_over() && game.combat.current_is_player() {
        let auto_btn = Button::new(sw - 600.0, sh - 60.0, 180.0, 42.0, "Auto-Schlacht");
        draw_button(&auto_btn, (mx, my));
    }

    // Ruezug (Spieler)
    if !game.combat.is_over() && game.combat.current_is_player() {
        let retreat_btn = Button::new(sw - 400.0, sh - 60.0, 180.0, 42.0, "Zurueichen");
        draw_button(&retreat_btn, (mx, my));
    }

    // Ende Runde
    if !game.combat.is_over() {
        let btn = Button::new(sw - 200.0, sh - 60.0, 180.0, 42.0, "Ende Runde");
        draw_button(&btn, (mx, my));
    }

    // Ergebnis-Overlay
    if game.combat.is_over() {
        let won = game.combat.result == Some(CombatResult::SideAWon);
        let msg = if won {
            "SIEG! System erobert"
        } else {
            "NIEDERLAGE! Flotte verloren"
        };
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.6));
        draw_centered_text(
            msg,
            sw / 2.0,
            sh / 2.0 - 20.0,
            34.0,
            if won {
                Color::new(0.4, 1.0, 0.5, 1.0)
            } else {
                Color::new(1.0, 0.4, 0.3, 1.0)
            },
        );
        let btn = Button::new(sw / 2.0 - 110.0, sh / 2.0 + 20.0, 220.0, 44.0, "Zurueck zur Galaxie");
        draw_button(&btn, (mx, my));
    }
}

// ---------------------------------------------------------------------------
// Speichern/Laden: deterministischer Replay (Seed + Befehlsverlauf)
// ---------------------------------------------------------------------------

/// Ein vom Spieler ausgefuehrter Befehl. Der Spielstand besteht aus dem
/// Galaxie-Seed plus dieser Befehlsliste; beim Laden werden die Befehle
/// deterministisch abgespielt (Galaxie, KI und Kampf sind zufallsfrei).
#[derive(Clone, Debug, PartialEq, Eq)]
enum SaveCommand {
    EndTurn,
    MoveFleet { fleet: u32, target: usize },
    QueueBuild { colony: usize, item: BuildItem },
    AdjustColony { colony: usize, field: usize, delta: i32 },
    Research { tech: TechId },
    CombatWeapon { weapon: WeaponKind },
    CombatFire { target: usize },
    CombatMove { x: u32, y: u32 },
    CombatRetreat,
    CombatAuto,
    CombatFinish,
    /// Bau-Warteschlange: Eintrag abbrechen.
    CancelQueue { colony: usize, index: usize },
    /// Diplomatie: 0 = Nichtangriffspakt, 1 = Handelsabkommen.
    Diplomacy { ai: u8, kind: u8 },
}

fn ship_kind_code(kind: ShipKind) -> u8 {
    match kind {
        ShipKind::Scout => 0,
        ShipKind::Kolonieschiff => 1,
        ShipKind::Zerstoerer => 2,
        ShipKind::Kreuzer => 4,
        ShipKind::Schlachtschiff => 3,
        ShipKind::Bomber => 10,
        ShipKind::Jaeger => 11,
    }
}

fn ship_kind_from_code(code: u8) -> Option<ShipKind> {
    match code {
        0 => Some(ShipKind::Scout),
        1 => Some(ShipKind::Kolonieschiff),
        2 => Some(ShipKind::Zerstoerer),
        3 => Some(ShipKind::Schlachtschiff),
        4 => Some(ShipKind::Kreuzer),
        10 => Some(ShipKind::Bomber),
        11 => Some(ShipKind::Jaeger),
        _ => None,
    }
}

impl SaveCommand {
    /// Kompakte Text-Kodierung (ASCII, mit ';' als Trenner).
    fn encode(&self) -> String {
        match self {
            SaveCommand::EndTurn => "E".to_string(),
            SaveCommand::MoveFleet { fleet, target } => format!("M{}:{}", fleet, target),
            SaveCommand::QueueBuild { colony, item } => {
                let code = match item {
                    BuildItem::Building(BuildingKind::Fabrik) => 5,
                    BuildItem::Building(BuildingKind::Forschungslabor) => 6,
                    BuildItem::Building(BuildingKind::Sensorarray) => 7,
                    BuildItem::Building(BuildingKind::Bodenbatterie) => 8,
                    BuildItem::Building(BuildingKind::Handelszentrum) => 9,
                    BuildItem::Building(BuildingKind::Geheimdienst) => 12,
                    BuildItem::Ship(kind) => ship_kind_code(*kind),
                };
                format!("B{}:{}", colony, code)
            }
            SaveCommand::AdjustColony { colony, field, delta } => {
                format!("A{}:{}:{}", colony, field, delta)
            }
            SaveCommand::Research { tech } => {
                let idx = TechId::all().iter().position(|t| t == tech).unwrap_or(0);
                format!("T{}", idx)
            }
            SaveCommand::CombatWeapon { weapon } => {
                let w = match weapon {
                    WeaponKind::Laser => 0,
                    WeaponKind::Raketen => 1,
                };
                format!("W{}", w)
            }
            SaveCommand::CombatFire { target } => format!("F{}", target),
            SaveCommand::CombatMove { x, y } => format!("V{}:{}", x, y),
            SaveCommand::CombatRetreat => "Q".to_string(),
            SaveCommand::CombatAuto => "S".to_string(),
            SaveCommand::CombatFinish => "Z".to_string(),
            SaveCommand::CancelQueue { colony, index } => {
                format!("X{}:{}", colony, index)
            }
            SaveCommand::Diplomacy { ai, kind } => format!("D{}:{}", ai, kind),
        }
    }

    /// Dekodiert eine kodierte Zeile; None bei ungueltiger Eingabe.
    fn decode(s: &str) -> Option<Self> {
        let mut chars = s.chars();
        let tag = chars.next()?;
        let rest = &s[tag.len_utf8()..];
        let pair = || -> Option<(u32, u32)> {
            let (a, b) = rest.split_once(':')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        };
        match tag {
            'E' => Some(SaveCommand::EndTurn),
            'M' => {
                let (fleet, target) = pair()?;
                Some(SaveCommand::MoveFleet { fleet, target: target as usize })
            }
            'B' => {
                let (colony, code) = pair()?;
                let item = match code {
                    5 => BuildItem::Building(BuildingKind::Fabrik),
                    6 => BuildItem::Building(BuildingKind::Forschungslabor),
                    7 => BuildItem::Building(BuildingKind::Sensorarray),
                    8 => BuildItem::Building(BuildingKind::Bodenbatterie),
                    9 => BuildItem::Building(BuildingKind::Handelszentrum),
                    12 => BuildItem::Building(BuildingKind::Geheimdienst),
                    c => BuildItem::Ship(ship_kind_from_code(c as u8)?),
                };
                Some(SaveCommand::QueueBuild { colony: colony as usize, item })
            }
            'A' => {
                // Kodierung: "A<kolonie>:<feld>:<delta>" (delta mit Vorzeichen)
                let mut it = rest.split(':');
                let colony: usize = it.next()?.parse().ok()?;
                let field: usize = it.next()?.parse().ok()?;
                let delta: i32 = it.next()?.parse().ok()?;
                Some(SaveCommand::AdjustColony { colony, field, delta })
            }
            'T' => {
                let idx: usize = rest.parse().ok()?;
                let tech = TechId::all().into_iter().nth(idx)?;
                Some(SaveCommand::Research { tech })
            }
            'W' => {
                let w: u8 = rest.parse().ok()?;
                let weapon = match w {
                    0 => WeaponKind::Laser,
                    1 => WeaponKind::Raketen,
                    _ => return None,
                };
                Some(SaveCommand::CombatWeapon { weapon })
            }
            'F' => {
                let target: usize = rest.parse().ok()?;
                Some(SaveCommand::CombatFire { target })
            }
            'V' => {
                let (x, y) = pair()?;
                Some(SaveCommand::CombatMove { x, y })
            }
            'Q' => Some(SaveCommand::CombatRetreat),
            'S' => Some(SaveCommand::CombatAuto),
            'Z' => Some(SaveCommand::CombatFinish),
            'X' => {
                let (colony, index) = pair()?;
                Some(SaveCommand::CancelQueue {
                    colony: colony as usize,
                    index: index as usize,
                })
            }
            'D' => {
                let (ai, kind) = pair()?;
                Some(SaveCommand::Diplomacy {
                    ai: ai as u8,
                    kind: kind as u8,
                })
            }
            _ => None,
        }
    }
}

/// Spielt einen gespeicherten Spielstand ab. Gibt None zurück, wenn die
/// Daten ungueltig sind.
fn replay_save(data: &str) -> Option<GameState> {
    let mut parts = data.split(';');
    if parts.next()? != "G4X13" {
        return None;
    }
    let seed: u64 = parts.next()?.parse().ok()?;
    let mut game = GameState::new_with_seed(seed);
    for part in parts {
        if part.is_empty() {
            continue;
        }
        let cmd = SaveCommand::decode(part)?;
        // Beim Replay zaehlt der Befehl ebenfalls zur Historie, damit
        // der abgespielte Spielstand erneut gespeichert werden kann.
        game.record(cmd.clone());
        apply_save_command(&mut game, cmd);
    }
    Some(game)
}

/// Wendet einen Befehl auf den (wiederhergestellten) Spielstand an.
fn apply_save_command(game: &mut GameState, cmd: SaveCommand) {
    match cmd {
        SaveCommand::EndTurn => game.end_turn(),
        SaveCommand::MoveFleet { fleet, target } => {
            let drive = game.tech.antrieb;
            game.send_fleet(fleet, target, drive);
        }
        SaveCommand::QueueBuild { colony, item } => {
            colony_add_build(game, colony, item);
        }
        SaveCommand::AdjustColony { colony, field, delta } => {
            colony_adjust(game, colony, field, delta);
        }
        SaveCommand::Research { tech } => {
            game.purchase_tech(tech);
        }
        SaveCommand::CombatWeapon { weapon } => game.combat.selected_weapon = weapon,
        SaveCommand::CombatFire { target } => {
            let weapon = game.combat.selected_weapon;
            game.combat.fire_at(target, game.tech.waffen, weapon);
            game.combat.end_turn();
        }
        SaveCommand::CombatMove { x, y } => {
            if game.combat.move_current(x, y) {
                game.combat.end_turn();
            }
        }
        SaveCommand::CombatRetreat => retreat_combat(game),
        SaveCommand::CombatAuto => auto_resolve_combat(game),
        SaveCommand::CombatFinish => finish_combat(game),
        SaveCommand::CancelQueue { colony, index } => {
            game.cancel_queue_item(colony, index)
        }
        SaveCommand::Diplomacy { ai, kind } => {
            game.try_diplomacy(ai as usize, kind);
        }
    }
    // KI-Aktionen im Kampf laufen automatisch (wie im Hauptloop).
    run_ai_combat(game);
}

/// Bruecke fuer das Web-Target: `glue.js` (STRG+S/STRG+L) holt hier den
/// aktuellen Spielstand ab bzw. legt einen geladenen ab (localStorage).
pub mod save {
    use std::sync::{Mutex, OnceLock};

    struct Store {
        data: Vec<u8>,
        pending: Option<Vec<u8>>,
    }

    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

    fn store() -> &'static Mutex<Store> {
        STORE.get_or_init(|| Mutex::new(Store { data: Vec::new(), pending: None }))
    }

    /// Veroeffentlicht den aktuellen Spielstand (pro Frame aufgerufen).
    pub fn publish(data: &str) {
        store().lock().unwrap().data = data.as_bytes().to_vec();
    }

    /// Laenge des aktuell veroeffentlichten Spielstands in Bytes.
    pub fn latest_len() -> usize {
        store().lock().unwrap().data.len()
    }

    /// Kopiert den aktuellen Spielstand in einen vom JS bereitgestellten Puffer.
    pub fn copy_latest(ptr: *mut u8, len: usize) {
        let store = store().lock().unwrap();
        let n = len.min(store.data.len());
        // SAFETY: ptr/len stellt glue.js bereit und passt zu latest_len().
        unsafe { std::ptr::copy_nonoverlapping(store.data.as_ptr(), ptr, n) };
    }

    /// Markiert einen von JS gelieferten Spielstand als "naechster Frame laden".
    pub fn set_pending(ptr: *const u8, len: usize) {
        // SAFETY: ptr/len stellt glue.js bereit (TextEncoder-Puffer).
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
        store().lock().unwrap().pending = Some(bytes);
    }

    /// Holt (und entfernt) einen ausstehenden Spielstand.
    pub fn take_pending() -> Option<Vec<u8>> {
        store().lock().unwrap().pending.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_is_none_at_start() {
        let game = GameState::new();
        assert!(game.outcome.is_none());
    }

    #[test]
    fn outcome_defeat_when_no_player_systems() {
        let mut game = GameState::new();
        for sys in &mut game.galaxy.systems {
            if sys.owner == Some(Faction::Player) {
                sys.owner = Some(Faction::Ai);
            }
        }
        game.check_outcome();
        assert_eq!(game.outcome, Some(GameOutcome::Defeat));
    }

    #[test]
    fn outcome_victory_when_player_owns_everything() {
        let mut game = GameState::new();
        for sys in &mut game.galaxy.systems {
            sys.owner = Some(Faction::Player);
        }
        game.check_outcome();
        assert_eq!(game.outcome, Some(GameOutcome::Victory));
    }

    #[test]
    fn victory_not_triggered_while_neutral_systems_remain() {
        let mut game = GameState::new();
        // Alle KI-Systeme erobern, neutrale bleiben frei.
        for sys in &mut game.galaxy.systems {
            if sys.owner == Some(Faction::Ai) {
                sys.owner = Some(Faction::Player);
            }
        }
        game.check_outcome();
        assert_eq!(game.outcome, None);
    }

    #[test]
    fn colony_ship_founds_colony_at_neutral_system() {
        let mut game = GameState::new();
        let neutral = game
            .galaxy
            .systems
            .iter()
            .find(|s| s.owner.is_none())
            .map(|s| s.id)
            .expect("es muss neutrale Systeme geben");
        game.send_fleet(1, neutral, 0);
        // Transit sofort abschliessen: Flotte kommt diese Runde an.
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        assert_eq!(game.galaxy.systems[neutral].owner, Some(Faction::Player));
        assert!(game.colonies.iter().any(|c| c.system_id == neutral));
        // Kolonieschiff ist fuer die Gruendung verbraucht.
        if let Some(fleet) = game.fleets.iter().find(|f| f.id == 1) {
            assert!(!fleet.ships.iter().any(|s| s.kind == ShipKind::Kolonieschiff));
        }
        // Kein Kampf in einem neutralen System.
        assert_ne!(game.screen, Screen::Combat);
    }

    #[test]
    fn neutral_system_not_claimed_without_colony_ship() {
        let mut game = GameState::new();
        let neutral = game
            .galaxy
            .systems
            .iter()
            .find(|s| s.owner.is_none())
            .map(|s| s.id)
            .unwrap();
        // Kolonieschiff aus der Startflotte entfernen.
        game.fleets[0]
            .ships
            .retain(|s| s.kind != ShipKind::Kolonieschiff);
        game.send_fleet(1, neutral, 0);
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        // System bleibt neutral, Flotte dockt aber an.
        assert_eq!(game.galaxy.systems[neutral].owner, None);
        assert!(!game.colonies.iter().any(|c| c.system_id == neutral));
        assert!(!game.fleets[0].in_transit());
    }

    /// Das am weitesten entfernte unbekannte System (deterministisch).
    fn distant_unexplored(game: &GameState) -> usize {
        let start = game.galaxy.player_start();
        game.galaxy
            .systems
            .iter()
            .filter(|s| !game.is_explored(s.id))
            .map(|s| s.id)
            .max_by(|&a, &b| {
                game.galaxy
                    .distance(a, start)
                    .partial_cmp(&game.galaxy.distance(b, start))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .expect("es muss unbekannte Systeme geben")
    }

    fn explored_count(game: &GameState) -> usize {
        game.explored.iter().filter(|&&e| e).count()
    }

    #[test]
    fn initial_knowledge_covers_start_and_neighbors() {
        let game = GameState::new();
        let start = game.galaxy.player_start();
        assert!(game.is_explored(start));
        for (a, b) in &game.galaxy.connections {
            if *a == start {
                assert!(game.is_explored(*b), "Direkter Nachbar {} muss bekannt sein", b);
            }
            if *b == start {
                assert!(game.is_explored(*a), "Direkter Nachbar {} muss bekannt sein", a);
            }
        }
        assert!(
            game.explored.iter().any(|&e| !e),
            "mindestens ein System bleibt unbekannt"
        );
    }

    #[test]
    fn non_scout_arrival_reveals_only_target_system() {
        let mut game = GameState::new();
        let target = distant_unexplored(&game);
        let before = explored_count(&game);
        // Ohne Scout: Sensorreichweite liegt unter dem minimalen
        // Systemabstand (0.17) -> nur das Zielsystem wird bekannt.
        game.fleets[0]
            .ships
            .retain(|s| s.kind != ShipKind::Scout);
        game.send_fleet(1, target, 0);
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        assert!(game.is_explored(target));
        assert_eq!(explored_count(&game), before + 1);
    }

    #[test]
    fn scout_arrival_reveals_wider_area() {
        let mut game = GameState::new();
        let target = distant_unexplored(&game);
        let before = explored_count(&game);
        // Startflotte traegt einen Scout -> Sensorreichweite 0.32.
        game.send_fleet(1, target, 0);
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        assert!(game.is_explored(target));
        let after = explored_count(&game);
        assert!(after > before, "Ankunft muss mindestens das Zielsystem beleuchten");
        // Wenn ein anderes System innerhalb der Scout-Reichweite liegt,
        // muss es zusaetzlich aufgeschlossen sein.
        let nearest_other = game
            .galaxy
            .systems
            .iter()
            .filter(|s| s.id != target)
            .map(|s| game.galaxy.distance(target, s.id))
            .fold(f32::MAX, f32::min);
        if nearest_other <= SENSOR_RADIUS_SCOUT {
            assert!(
                after > before + 1,
                "Scout muss weitere Systeme in {:.2} aufschliessen",
                SENSOR_RADIUS_SCOUT
            );
        }
    }

    #[test]
    fn reveal_around_with_large_radius_explores_everything() {
        let mut game = GameState::new();
        let a = game.galaxy.player_start();
        game.reveal_around(a, 2.0);
        assert!(game.explored.iter().all(|&e| e));
    }

    #[test]
    fn ai_fleet_in_unexplored_system_is_hidden() {
        let mut game = GameState::new();
        let ai_start = game.galaxy.ai_start();
        // KI-Start ist weit weg und anfangs unbekannt -> Flotte unsichtbar.
        assert!(!game.is_explored(ai_start));
        let hidden = game
            .fleets
            .iter()
            .filter(|f| f.owner == Faction::Ai)
            .all(|f| !game.fleet_known(f));
        assert!(hidden);
        // Nach dem Aufschliessen ist die KI-Flotte sichtbar.
        game.reveal_around(ai_start, 0.5);
        let visible = game
            .fleets
            .iter()
            .filter(|f| f.owner == Faction::Ai)
            .all(|f| game.fleet_known(f));
        assert!(visible);
    }

    #[test]
    fn ai_only_attacks_known_player_systems() {
        let mut game = GameState::new();
        let player_start = game.galaxy.player_start();
        let ai_start = game.galaxy.ai_start();
        // KI-Wissen strikt auf ihr Startsystem begrenzen: der Spieler ist
        // damit unbekannt und darf nicht angegriffen werden.
        game.ai_states[0].known = vec![false; game.galaxy.systems.len()];
        game.ai_states[0].known[ai_start] = true;
        game.ai_states[0].known[player_start] = false;
        game.ai_turn(Faction::Ai);
        for f in &game.fleets {
            if f.owner == Faction::Ai && !f.in_transit() {
                // Flotte darf bleiben, wo sie ist...
                assert_eq!(f.target_id, None);
            } else if f.owner == Faction::Ai {
                panic!("KI-Flotte lief zu einem unbekannten System");
            }
        }
    }

    #[test]
    fn ai_economy_queues_colony_ship_when_missing() {
        let mut game = GameState::new();
        // KI startet mit eigener Kolonie, hat aber kein Kolonieschiff:
        // Expansion geht vor Ruestung.
        assert!(game.colonies.iter().any(|c| c.owner == Faction::Ai));
        game.ai_states[0].credits = 150;
        game.ai_economy(Faction::Ai);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert_eq!(colony.queue.len(), 1);
        assert_eq!(colony.queue[0].item, BuildItem::Ship(ShipKind::Kolonieschiff));
    }

    #[test]
    fn ai2_starts_with_colony_and_fleet() {
        let game = GameState::new();
        let ai2_start = game.galaxy.ai2_start();
        assert_eq!(game.galaxy.systems[ai2_start].owner, Some(Faction::Ai2));
        assert!(game.colonies.iter().any(|c| c.owner == Faction::Ai2));
        let fleet = game.fleets.iter().find(|f| f.owner == Faction::Ai2);
        assert!(fleet.is_some(), "KI 2 startet mit einer Flotte");
        let fleet = fleet.unwrap();
        assert_eq!(fleet.system_id, Some(ai2_start));
        assert!(fleet.ships.iter().all(|s| s.alive()));
    }

    #[test]
    fn ai_vs_ai_combat_resolves_automatically() {
        let mut game = GameState::new();
        let ai2_start = game.galaxy.ai2_start();
        // KI 2 hat eine Kolonie + Verteidigungsflotte im Startsystem.
        assert!(game.colonies.iter().any(|c| c.system_id == ai2_start));
        // Spieler schickt die KI-Flotte per Hand zu KI 2 (Uebergabe an
        // die Simulation: send_fleet + end_turn).
        let ai_fleet_id = game
            .fleets
            .iter()
            .find(|f| f.owner == Faction::Ai)
            .map(|f| f.id)
            .unwrap();
        // KI-Flotte stoerken, damit sie den Kampf gewinnt/verliert -
        // wichtig ist nur: kein Spieler ist beteiligt.
        game.send_fleet(ai_fleet_id, ai2_start, 0);
        if let Some(f) = game.fleets.iter_mut().find(|f| f.id == ai_fleet_id) {
            f.turns_left = 1;
        }
        game.end_turn();
        // Der Kampf muss automatisch abgewickelt sein (Spieler nicht
        // im Spiel) - kein Kampf-Bildschirm, kein haengender Kampf.
        assert!(!game.combat.active, "KI-vs-KI-Kampf bleibt haengen");
        assert!(game.screen == Screen::Galaxy);
        // Entweder KI oder KI 2 haelt das System; die Logmeldung
        // bestaetigt die Eroberung.
        let owner = game.galaxy.systems[ai2_start].owner;
        assert!(owner == Some(Faction::Ai) || owner == Some(Faction::Ai2));
        assert!(game.log.iter().any(|l| l.contains("erobert von")));
    }

    #[test]
    fn ai2_economy_queues_colony_ship_when_missing() {
        let mut game = GameState::new();
        game.ai_states[1].credits = 150;
        game.ai_economy(Faction::Ai2);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai2).unwrap();
        assert_eq!(colony.queue.len(), 1);
        assert_eq!(colony.queue[0].item, BuildItem::Ship(ShipKind::Kolonieschiff));
        // Die erste KI darf unberuehrt bleiben.
        let other = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert!(other.queue.is_empty());
    }

    #[test]
    fn random_events_fire_and_are_deterministic() {
        // Zwei identisch gesedete Spiele, each in eigener RNG-Sequenz:
        // gleiche Ereignis-Folge (Der globale RNG wird pro Spiel neu
        // gesedet, hier der Reihe nach abspeichern und vergleichen).
        fn run_sequence() -> Vec<(i64, i64)> {
            let mut game = GameState::new_with_seed(42);
            let mut seq = Vec::new();
            for _ in 0..60 {
                game.random_event_step();
                seq.push((game.credits, game.rp));
            }
            seq
        }
        let seq_a = run_sequence();
        let seq_b = run_sequence();
        assert_eq!(seq_a, seq_b, "Ereignis-Folge ist nicht deterministisch");
        let changed = seq_a
            .windows(2)
            .filter(|w| w[0] != w[1])
            .count();
        assert!(changed > 5, "Ereignisse feuern nie ({} von 59)", changed);
        assert!(changed < 54, "Ereignisse feuern immer");
    }

    #[test]
    fn random_events_pirate_raid_reduces_credits() {
        let mut game = GameState::new_with_seed(7);
        game.credits = 100;
        // So lange wuerfeln, bis ein Piratenueberfall kommt (Ereignis 0).
        let mut guard = 0;
        while !game.log.iter().any(|l| l.starts_with("Piraten")) && guard < 200 {
            game.log.clear();
            game.random_event_step();
            guard += 1;
        }
        assert!(game.log.iter().any(|l| l.starts_with("Piraten")));
        assert!(game.credits < 100);
    }

    #[test]
    fn event_banner_shows_last_event_and_expires() {
        let mut game = GameState::new_with_seed(3);
        game.push_event("Test-Ereignis".to_string());
        // Banner ist gesetzt und in den beiden Folgerunden sichtbar.
        assert_eq!(
            game.banner,
            Some(("Test-Ereignis".to_string(), game.turn))
        );
        assert!(!banner_expired(&game));
        game.turn += 2;
        assert!(!banner_expired(&game));
        game.turn += 1;
        assert!(banner_expired(&game));
    }

    #[test]
    fn cycle_player_colony_selects_own_systems() {
        let mut game = GameState::new_with_seed(5);
        // Zweite Spielerkolonie anlegen, damit Tab sinnvoll zyklisiert.
        let other = game
            .galaxy
            .systems
            .iter()
            .enumerate()
            .find(|(_, s)| {
                s.id != game.colonies[0].system_id && !s.planets.is_empty()
            })
            .map(|(i, _)| i)
            .unwrap();
        let system = game.galaxy.systems[other].clone();
        game.colonies.push(Colony::new(&system, Faction::Player));
        cycle_player_colony(&mut game);
        assert_eq!(
            game.selected_system,
            Some(game.colonies[0].system_id)
        );
        assert!(game.colony_open);
        cycle_player_colony(&mut game);
        assert_eq!(game.selected_system, Some(other));
        cycle_player_colony(&mut game);
        // Zurueck zum ersten System.
        assert_eq!(
            game.selected_system,
            Some(game.colonies[0].system_id)
        );
    }

    #[test]
    fn ai3_economy_queues_colony_ship_when_missing() {
        let mut game = GameState::new();
        game.ai_states[2].credits = 150;
        game.ai_economy(Faction::Ai3);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai3).unwrap();
        assert_eq!(colony.queue.len(), 1);
        assert_eq!(colony.queue[0].item, BuildItem::Ship(ShipKind::Kolonieschiff));
        // Andere Fraktionen bleiben unberuehrt.
        let other = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert!(other.queue.is_empty());
    }

    #[test]
    fn ai_economy_prefers_destroyer_with_colony_ship() {
        let mut game = GameState::new();
        // Kolonieschiff vorhanden; knapp bei Credits (kein Handelszentrum
        // finanzierbar) -> naechster Schritt ist der Zerstoerer.
        game.fleets[1].ships.push(Ship::new(ShipKind::Kolonieschiff));
        game.ai_states[0].credits = 145;
        game.ai_economy(Faction::Ai);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert_eq!(colony.queue[0].item, BuildItem::Ship(ShipKind::Zerstoerer));
    }

    #[test]
    fn ai_economy_builds_jaeger_when_only_affordable() {
        let mut game = GameState::new();
        // Kolonieschiff vorhanden; nur Credits fuer einen Jaeger (60) ->
        // alles groessere ist zu teuer.
        game.fleets[1].ships.push(Ship::new(ShipKind::Kolonieschiff));
        game.ai_states[0].credits = 80;
        game.ai_economy(Faction::Ai);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert_eq!(colony.queue[0].item, BuildItem::Ship(ShipKind::Jaeger));
    }

    #[test]
    fn ai_economy_builds_trade_center_when_affordable() {
        let mut game = GameState::new();
        game.fleets[1].ships.push(Ship::new(ShipKind::Kolonieschiff));
        // Genug Credits fuer Handelszentrum (110 + 40 Puffer) -> Wirtschaft
        // geht dem Kriegsbau vor.
        game.ai_states[0].credits = 200;
        game.ai_economy(Faction::Ai);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert_eq!(
            colony.queue[0].item,
            BuildItem::Building(BuildingKind::Handelszentrum)
        );
    }

    #[test]
    fn ai_economy_builds_battery_after_trade_center() {
        let mut game = GameState::new();
        game.fleets[1].ships.push(Ship::new(ShipKind::Kolonieschiff));
        // Runde 1: Handelszentrum.
        game.ai_states[0].credits = 200;
        game.ai_economy(Faction::Ai);
        let idx = game
            .colonies
            .iter()
            .position(|c| c.owner == Faction::Ai)
            .unwrap();
        assert_eq!(
            game.colonies[idx].queue[0].item,
            BuildItem::Building(BuildingKind::Handelszentrum)
        );
        // Runde 2: Handelszentrum gilt als fertig -> Bodenbatterie.
        game.colonies[idx].queue.clear();
        game.colonies[idx].buildings.push(BuildingKind::Handelszentrum);
        game.ai_states[0].credits = 200;
        game.ai_economy(Faction::Ai);
        assert_eq!(
            game.colonies[idx].queue[0].item,
            BuildItem::Building(BuildingKind::Bodenbatterie)
        );
    }

    #[test]
    fn ai_builds_battleship_when_fleet_is_large() {
        let mut game = GameState::new();
        // Kolonieschiff + 6 Zerstoerer, reich an Credits -> Schlachtschiff.
        game.fleets[1].ships = vec![Ship::new(ShipKind::Kolonieschiff)];
        for _ in 0..6 {
            game.fleets[1].ships.push(Ship::new(ShipKind::Zerstoerer));
        }
        game.ai_states[0].credits = 400;
        game.ai_economy(Faction::Ai);
        let colony = game.colonies.iter().find(|c| c.owner == Faction::Ai).unwrap();
        assert_eq!(colony.queue[0].item, BuildItem::Ship(ShipKind::Schlachtschiff));
    }

    #[test]
    fn ai_sends_colony_ship_to_neutral_system() {
        let mut game = GameState::new();
        // KI-Flotte besteht nur aus einem Kolonieschiff.
        game.fleets[1].ships = vec![Ship::new(ShipKind::Kolonieschiff)];
        let ai_start = game.galaxy.ai_start();
        let nearest_neutral = game
            .galaxy
            .systems
            .iter()
            .filter(|s| s.owner.is_none())
            .map(|s| s.id)
            .min_by(|&a, &b| {
                game.galaxy
                    .distance(ai_start, a)
                    .partial_cmp(&game.galaxy.distance(ai_start, b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .expect("neutrale Systeme vorhanden");
        game.ai_turn(Faction::Ai);
        let ai_fleet = game.fleets.iter().find(|f| f.owner == Faction::Ai).unwrap();
        assert_eq!(ai_fleet.target_id, Some(nearest_neutral));
        assert!(ai_fleet.in_transit());
    }

    #[test]
    fn long_game_without_panic() {
        // Grober Langstrecken-Spiltest: viele Runden durchspielen, dabei
        // zufaellige Kommandos (Bauten, Research) mischen - alles muss
        // deterministisch und ohne Panic laufen.
        let mut game = GameState::new();
        for turn in 0..80 {
            game.record(SaveCommand::EndTurn);
            game.end_turn();
            if turn % 5 == 0 {
                let idx = (turn / 5) % game.colonies.len().max(1);
                if game.colonies.get(idx).is_some() {
                    game.record(SaveCommand::QueueBuild {
                        colony: idx,
                        item: BuildItem::Ship(ShipKind::Zerstoerer),
                    });
                    apply_save_command(
                        &mut game,
                        SaveCommand::QueueBuild {
                            colony: idx,
                            item: BuildItem::Ship(ShipKind::Zerstoerer),
                        },
                    );
                }
            }
        }
        // Der Spielverlauf muss reproduzierbar sein.
        let replayed = replay_save(&game.to_save_string()).expect("replay ok");
        assert_eq!(replayed.turn, game.turn);
    }

    #[test]
    fn auto_resolve_combat_runs_to_end() {
        let mut game = GameState::new();
        let ai_start = game.galaxy.ai_start();
        game.fleets.retain(|f| f.owner == Faction::Player);
        // Ueberlegene Streitmacht: Auto-Schlacht muss zum Ende fuehren.
        game.fleets[0].ships.push(Ship::new(ShipKind::Schlachtschiff));
        game.fleets[0].ships.push(Ship::new(ShipKind::Schlachtschiff));
        game.send_fleet(1, ai_start, 0);
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        assert!(game.combat.active);
        game.record(SaveCommand::CombatAuto);
        auto_resolve_combat(&mut game);
        assert!(game.combat.is_over());
        assert!(game.combat.result.is_some());
    }

    #[test]
    fn combat_retreat_sends_fleet_home() {
        let mut game = GameState::new();
        let ai_start = game.galaxy.ai_start();
        game.fleets.retain(|f| f.owner == Faction::Player);
        // Ueberlegene Streitmacht, damit der Kampf deterministisch
        // lang genug laeuft, um den Rueugzug des Spielers zu testen.
        game.fleets[0].ships.push(Ship::new(ShipKind::Schlachtschiff));
        game.fleets[0].ships.push(Ship::new(ShipKind::Schlachtschiff));
        game.send_fleet(1, ai_start, 0);
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        assert!(game.combat.active);
        // Falls die KI im Initiative-Takt gerade am Zug ist: bis zum
        // Spieler-Zug vorspulen, dann ruezug.
        while !game.combat.is_over() {
            let is_ai = game
                .combat
                .current_ship()
                .map(|s| s.faction == Faction::Ai)
                .unwrap_or(false);
            if !is_ai {
                break;
            }
            ai_action(&mut game);
        }
        retreat_combat(&mut game);
        assert!(!game.combat.active);
        assert_eq!(game.screen, Screen::Galaxy);
        // Spielerflotte ist zurueck in der eigenen Mutterkolonie.
        let home = game
            .colonies
            .iter()
            .find(|c| c.owner == Faction::Player)
            .map(|c| c.system_id)
            .unwrap();
        let f = game.fleets.iter().find(|f| f.id == 1).unwrap();
        assert_eq!(f.system_id, Some(home));
        // Systemeigentuemer bleibt unveraendert (kein Eroberungs-Effekt).
        assert_eq!(game.galaxy.systems[ai_start].owner, Some(Faction::Ai));
    }

    #[test]
    fn garrison_defends_colony_without_defender_fleet() {
        let mut game = GameState::new();
        // KI-Verteidigungsflotte entfernen -> Kolonie steht ohne Flotte da.
        let ai_start = game.galaxy.ai_start();
        game.fleets.retain(|f| f.owner != Faction::Ai);
        let player_fleet = game.fleets[0].id;
        game.process_arrival(player_fleet, Faction::Player, ai_start);
        // Garnison wehrt sich: Kampf aktiv, statt kampfloser Eroberung.
        assert!(game.combat.active);
        assert!(game.log.iter().any(|l| l.contains("Garnison")));
        // Die gegnerische Kolonie existiert noch (Kampf laeuft).
        assert!(game
            .colonies
            .iter()
            .any(|c| c.system_id == ai_start && c.owner == Faction::Ai));
    }

    #[test]
    fn ships_repair_at_own_systems() {
        let mut game = GameState::new();
        // Spieler-Flotte dockt im Heimatsystem (eigen) -> repariert.
        game.fleets[0].ships[0].hull = 5;
        // KI-Flotte dockt im KI-System; dort repariert sie ebenfalls.
        game.fleets[1].ships[0].hull = 5;
        game.repair_docked_fleets();
        assert_eq!(game.fleets[0].ships[0].hull, 15);
        assert_eq!(game.fleets[1].ships[0].hull, 15);
        // Nicht am eigenen System: keine Reparatur.
        game.fleets[0].ships[0].hull = 5;
        let ps = game.galaxy.player_start();
        game.galaxy.systems[ps].owner = None;
        game.repair_docked_fleets();
        assert_eq!(game.fleets[0].ships[0].hull, 5);
    }

    #[test]
    fn ai_researches_drive_then_industry() {
        let mut game = GameState::new();
        game.ai_states[0].rp = 500;
        game.ai_research(Faction::Ai);
        assert_eq!(game.ai_states[0].tech.antrieb, 1);
        assert_eq!(game.ai_states[0].tech.industrie, 0);
        game.ai_research(Faction::Ai);
        assert_eq!(game.ai_states[0].tech.antrieb, 2);
        game.ai_research(Faction::Ai);
        assert_eq!(game.ai_states[0].tech.industrie, 1);
        game.ai_research(Faction::Ai);
        assert_eq!(game.ai_states[0].tech.industrie, 2);
        // Nach Industrie folgt die Panzerung.
        game.ai_research(Faction::Ai);
        assert_eq!(game.ai_states[0].tech.panzerung, 1);
    }

    #[test]
    fn purchase_armor_tech() {
        let mut game = GameState::new();
        game.rp = 100;
        assert!(game.purchase_tech(TechId::PanzerungStufe1));
        assert_eq!(game.tech.panzerung, 1);
        // Stufe 2 kostet 90 RP - nicht genug vorhanden.
        assert!(!game.purchase_tech(TechId::PanzerungStufe2));
    }

    #[test]
    fn armor_bonus_applies_in_combat() {
        let mut game = GameState::new();
        let a = game
            .fleets
            .iter()
            .find(|f| f.owner == Faction::Player)
            .unwrap()
            .clone();
        let d = game
            .fleets
            .iter()
            .find(|f| f.owner == Faction::Ai)
            .unwrap()
            .clone();
        // Ohne Panzerung: Huelle unveraendert.
        game.combat.activate(0, &a, &d, 0);
        game.apply_armor_bonus();
        assert!(game
            .combat
            .ships
            .iter()
            .all(|s| s.max_hull == s.kind.hull()));
        game.combat.deactivate();
        // Mit Panzerung II: +20% Huelle (fuer beide Seiten).
        game.tech.panzerung = 2;
        game.ai_states[0].tech.panzerung = 2;
        game.combat.activate(0, &a, &d, 0);
        game.apply_armor_bonus();
        assert!(game
            .combat
            .ships
            .iter()
            .all(|s| s.max_hull == s.kind.hull() * 12 / 10));
    }

    #[test]
    fn ai_income_matches_ai_colonies_only() {
        let game = GameState::new();
        let (expected_c, expected_r): (i64, i64) = game
            .colonies
            .iter()
            .filter(|c| c.owner == Faction::Ai)
            .map(|c| (c.credits_per_turn(0), c.rp_per_turn()))
            .fold((0, 0), |(ac, ar), (c, r)| (ac + c, ar + r));
        let expected_c = expected_c + game.trade_route_income(Faction::Ai);
        let (got_c, got_r) = game.ai_income(Faction::Ai);
        assert_eq!(got_c, expected_c);
        assert_eq!(got_r, expected_r);
        assert!(got_c > 0);
        // Spieler-Einkommen zaehlt KI-Kolonien nicht.
        let player_credits = game.total_income().0;
        let only_player: i64 = game
            .colonies
            .iter()
            .filter(|c| c.owner == Faction::Player)
            .map(|c| c.credits_per_turn(0))
            .sum();
        assert_eq!(
            player_credits,
            only_player + game.trade_route_income(Faction::Player)
        );
    }

    #[test]
    fn trade_routes_add_income_for_connected_systems() {
        let mut game = GameState::new_with_seed(42);
        // Handelsrouten haengen an Verbindungen zu eigenen Systemen.
        let base = game.trade_route_income(Faction::Player);
        // Ein zweites Spielersystem bei einem Nachbarn der Kolonie:
        let start = game.galaxy.player_start();
        let neighbor = game
            .galaxy
            .connections
            .iter()
            .find(|(a, b)| *a == start || *b == start)
            .map(|(a, b)| if *a == start { *b } else { *a })
            .unwrap();
        game.galaxy.systems[neighbor].owner = Some(Faction::Player);
        let after = game.trade_route_income(Faction::Player);
        assert!(after > base, "Handelsrouten bringen keinen Bonus");
    }

    #[test]
    fn arriving_at_colony_without_defender_fights_garrison() {
        let mut game = GameState::new();
        let ai_start = game.galaxy.ai_start();
        // KI-Verteidiger entfernen: Stattdessen stellt die Kolonie eine
        // Garnison (MoO2-Treue) -> Kampf statt kampfloser Eroberung.
        game.fleets.retain(|f| f.owner == Faction::Player);
        game.send_fleet(1, ai_start, 0);
        for f in &mut game.fleets {
            if f.in_transit() {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        assert!(game.combat.active);
        assert_eq!(game.galaxy.systems[ai_start].owner, Some(Faction::Ai));
        assert!(game.log.iter().any(|l| l.contains("Garnison")));
    }

    #[test]
    fn second_arrival_is_deferred_when_combat_starts() {
        let mut game = GameState::new();
        let player_start = game.galaxy.player_start();
        let ai_start = game.galaxy.ai_start();
        // Zweite Spiel-Flotte anlegen und beide zum KI-System schicken.
        let fid2 = game.next_fleet_id();
        game.fleets.push(Fleet::docked(
            fid2,
            Faction::Player,
            player_start,
            vec![Ship::new(ShipKind::Scout)],
        ));
        game.send_fleet(1, ai_start, 0);
        game.send_fleet(fid2, ai_start, 0);
        // Transit sofort abschliessen: beide Flotten kommen diese Runde an.
        for f in &mut game.fleets {
            if f.id == 1 || f.id == fid2 {
                f.turns_left = 1;
            }
        }
        game.end_turn();
        // Kampf muss ausgelöst worden sein.
        assert_eq!(game.screen, Screen::Combat);
        // Keine Flotte darf spurlos verschollen sein:
        // entweder angedockt oder mit verschobener Ankunft (turns_left = 1).
        for f in &game.fleets {
            if f.owner == Faction::Player && (f.id == 1 || f.id == fid2) {
                assert!(
                    f.system_id.is_some() || (f.target_id.is_some() && f.turns_left == 1),
                    "Flotte #{} haengt fest (system={:?}, target={:?}, left={})",
                    f.id,
                    f.system_id,
                    f.target_id,
                    f.turns_left
                );
            }
        }
        // Nach dem naechsten Rundenende sind beide Flotten wieder gelandet.
        game.end_turn();
        for f in &game.fleets {
            if f.owner == Faction::Player && (f.id == 1 || f.id == fid2) {
                assert!(f.system_id.is_some(), "Flotte #{} noch in der Schwebe", f.id);
            }
        }
    }

    #[test]
    fn end_turn_produces_income_and_advances_turn() {
        let mut game = GameState::new();
        let turn_before = game.turn;
        let credits_before = game.credits;
        let rp_before = game.rp;
        game.end_turn();
        assert_eq!(game.turn, turn_before + 1);
        assert!(game.credits > credits_before);
        assert!(game.rp >= rp_before);
    }

    #[test]
    fn save_command_encode_decode_roundtrip() {
        let cmds = vec![
            SaveCommand::EndTurn,
            SaveCommand::MoveFleet { fleet: 3, target: 11 },
            SaveCommand::QueueBuild {
                colony: 0,
                item: BuildItem::Ship(ShipKind::Schlachtschiff),
            },
            SaveCommand::QueueBuild {
                colony: 1,
                item: BuildItem::Building(BuildingKind::Forschungslabor),
            },
            SaveCommand::QueueBuild {
                colony: 2,
                item: BuildItem::Ship(ShipKind::Kreuzer),
            },
            SaveCommand::QueueBuild {
                colony: 2,
                item: BuildItem::Building(BuildingKind::Handelszentrum),
            },
            SaveCommand::AdjustColony { colony: 1, field: 2, delta: -1 },
            SaveCommand::Research { tech: TechId::WaffenStufe2 },
            SaveCommand::CombatWeapon { weapon: WeaponKind::Raketen },
            SaveCommand::CombatFire { target: 4 },
            SaveCommand::CombatMove { x: 2, y: 5 },
            SaveCommand::CombatRetreat,
            SaveCommand::CombatAuto,
            SaveCommand::QueueBuild {
                colony: 0,
                item: BuildItem::Ship(ShipKind::Bomber),
            },
            SaveCommand::CombatFinish,
            SaveCommand::CancelQueue { colony: 1, index: 0 },
            SaveCommand::Diplomacy { ai: 0, kind: 1 },
            SaveCommand::QueueBuild {
                colony: 0,
                item: BuildItem::Building(BuildingKind::Geheimdienst),
            },
        ];
        for cmd in &cmds {
            assert_eq!(&SaveCommand::decode(&cmd.encode()).unwrap(), cmd);
        }
        assert!(SaveCommand::decode("X").is_none());
        assert!(SaveCommand::decode("M1").is_none());
    }

    #[test]
    fn geheimdienst_reveals_unknown_system() {
        let mut game = GameState::new_with_seed(42);
        let idx = game
            .colonies
            .iter()
            .position(|c| c.owner == Faction::Player)
            .unwrap();
        game.colonies[idx].buildings.push(BuildingKind::Geheimdienst);
        let before = game.explored.iter().filter(|&&e| e).count();
        game.end_turn();
        let after = game.explored.iter().filter(|&&e| e).count();
        assert!(after > before, "Geheimdienst deckt nichts auf");
        assert!(game.log.iter().any(|l| l.contains("aufgedeckt")));
    }

    #[test]
    fn diplomacy_trade_boosts_income() {
        // Fixer Seed: GameState::new() wuerde ein zufaelliges Galaxy
        // erzeugen, hier vergleichen wir zwei identische Spielstaende.
        let game = GameState::new_with_seed(42);
        let (c0, r0) = game.total_income();
        // Handelsabkommen ohne Pakt: +15% Credits, RP unveraendert.
        let mut traded = GameState::new_with_seed(42);
        traded.ai_states[0].trade = true;
        let (c1, r1) = traded.total_income();
        assert_eq!(c1, c0 * 115 / 100);
        assert_eq!(r1, r0);
    }

    #[test]
    fn diplomacy_trade_cost_and_duplicate() {
        let mut game = GameState::new();
        game.credits = 200;
        assert!(game.try_diplomacy(0, 1));
        assert!(game.ai_states[0].trade);
        assert_eq!(game.credits, 200 - TRADE_COST);
        // Doppelter Abschluss wird abgelehnt.
        assert!(!game.try_diplomacy(0, 1));
    }

    #[test]
    fn diplomacy_pact_blocks_ai_attacks_on_player() {
        let mut game = GameState::new();
        let player_sys = game.galaxy.player_start();
        // KI kennt das Spielersystem und haelt den Pakt ein.
        game.ai_states[0].known[player_sys] = true;
        game.ai_states[0].pact_turns = PACT_TURNS;
        game.ai_turn(Faction::Ai);
        assert!(!game.combat.active);
        let attacking = game
            .fleets
            .iter()
            .any(|f| f.owner == Faction::Ai && f.target_id == Some(player_sys));
        assert!(!attacking, "KI greift ein geschuetztes System an");
    }

    #[test]
    fn cancel_queue_item_roundtrip() {
        let mut game = GameState::new();
        let idx = game
            .colonies
            .iter()
            .position(|c| c.owner == Faction::Player)
            .unwrap();
        assert!(colony_add_build(&mut game, idx, BuildItem::Ship(ShipKind::Zerstoerer)));
        assert_eq!(game.colonies[idx].queue.len(), 1);
        game.cancel_queue_item(idx, 0);
        assert!(game.colonies[idx].queue.is_empty());
        // Ungueltige Indizes aendern nichts und werden nicht geloggt.
        game.cancel_queue_item(idx, 5);
        // Replay-Pruefung: der Abbruch wird beim Replay erneut ausgefuehrt.
        let save = game.to_save_string();
        let replayed = replay_save(&save).unwrap();
        assert!(replayed.colonies[idx].queue.is_empty());
    }

    #[test]
    fn save_replay_roundtrip_is_identical() {
        let mut game = GameState::new();
        let player_start = game.galaxy.player_start();
        let neighbor = game
            .galaxy
            .connections
            .iter()
            .find(|(a, _)| *a == player_start)
            .map(|(_, b)| *b)
            .or_else(|| {
                game.galaxy
                    .connections
                    .iter()
                    .find(|(_, b)| *b == player_start)
                    .map(|(a, _)| *a)
            })
            .expect("Galaxie hat Verbindungen");

        // Ein paar Befehle ueber die aufzeichnenden Pfade ausfuehren.
        game.do_send_fleet(1, neighbor);
        game.do_colony_add_build(0, BuildItem::Ship(ShipKind::Scout));
        game.do_purchase_tech(TechId::IndustrieStufe1);
        game.do_end_turn();
        for _ in 0..3 {
            game.do_end_turn();
        }

        let data = game.to_save_string();
        let replayed = replay_save(&data).expect("Replay muss klappen");

        // Spielstand-String und spielrelevanter Zustand muessen identisch sein.
        assert_eq!(replayed.to_save_string(), data);
        assert_eq!(replayed.turn, game.turn);
        assert_eq!(replayed.credits, game.credits);
        assert_eq!(replayed.rp, game.rp);
        assert_eq!(replayed.tech, game.tech);
        assert_eq!(replayed.explored, game.explored);
        assert_eq!(replayed.colonies.len(), game.colonies.len());
        assert_eq!(replayed.fleets.len(), game.fleets.len());
        assert_eq!(replayed.log, game.log);
    }

    #[test]
    fn replay_rejects_garbage() {
        assert!(replay_save("nicht einmal ein Spielstand").is_none());
        assert!(replay_save("G4X13;abc;").is_none());
        assert!(replay_save("G4X13;123;X").is_none());
        // Altformate (G4X1..G4X4) werden bewusst abgelehnt: die Bau-Codes
        // und Kampf-Regeln haben sich geaendert.
        assert!(replay_save("G4X1;123;E").is_none());
        assert!(replay_save("G4X2;123;E").is_none());
        assert!(replay_save("G4X3;123;E").is_none());
        assert!(replay_save("G4X4;123;E").is_none());
        assert!(replay_save("G4X5;123;E").is_none());
        assert!(replay_save("G4X6;123;E").is_none());
        assert!(replay_save("G4X7;123;E").is_none());
        assert!(replay_save("G4X8;123;E").is_none());
        assert!(replay_save("G4X9;123;E").is_none());
        assert!(replay_save("G4X10;123;E").is_none());
        assert!(replay_save("G4X11;123;E").is_none());
        assert!(replay_save("G4X12;123;E").is_none());
    }

    #[test]
    fn monster_invasion_repelled_by_battery() {
        let mut game = GameState::new_with_seed(11);
        let idx = game
            .colonies
            .iter()
            .position(|c| c.owner == Faction::Player)
            .unwrap();
        game.colonies[idx].buildings.push(BuildingKind::Bodenbatterie);
        let pop_before = game.colonies[idx].population;
        let mut guard = 0;
        while !game.log.iter().any(|l| l.contains("Monster")) && guard < 300 {
            game.log.clear();
            game.random_event_step();
            guard += 1;
        }
        assert!(game.log.iter().any(|l| l.contains("Monster")));
        assert!(game.log.iter().any(|l| l.contains("abgewehrt")));
        assert_eq!(game.colonies[idx].population, pop_before);
        assert!(game.colonies[idx].has_building(BuildingKind::Bodenbatterie));
    }

    #[test]
    fn monster_invasion_raid_destroys_colony() {
        let mut game = GameState::new_with_seed(11);
        let idx = game
            .colonies
            .iter()
            .position(|c| c.owner == Faction::Player)
            .unwrap();
        // Verteidigung entfernen: keine Flotte im System, keine Batterie.
        game.fleets.retain(|f| f.owner != Faction::Player);
        game.colonies[idx].buildings.clear();
        let pop_before = game.colonies[idx].population;
        let mut guard = 0;
        while !game.log.iter().any(|l| l.contains("Monster")) && guard < 300 {
            game.log.clear();
            game.random_event_step();
            guard += 1;
        }
        assert!(game.log.iter().any(|l| l.contains("Monster")));
        assert!(game.log.iter().any(|l| l.contains("heimgesucht")));
        assert!(game.colonies[idx].population < pop_before);
    }

    #[test]
    fn population_cap_depends_on_planet_size() {
        let mut game = GameState::new_with_seed(11);
        let idx = game
            .colonies
            .iter()
            .position(|c| c.owner == Faction::Player)
            .unwrap();
        // Grossplanet -> Limit 22; ueber das Limit hinaus waechst nichts.
        game.colonies[idx].size = Size::Gross;
        game.colonies[idx].farming = 5;
        game.colonies[idx].population = 21;
        game.colonies[idx].queue.clear();
        for _ in 0..5 {
            game.process_colonies();
        }
        assert_eq!(game.colonies[idx].population, 22);
    }
}

