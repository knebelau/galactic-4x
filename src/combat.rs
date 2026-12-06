//! Taktikkampf: 2D-Gitter, Initiative, Bewegungs- und Waffengrenzen.

use crate::models::*;
use macroquad::prelude::*;

pub const GRID_W: u32 = 12;
pub const GRID_H: u32 = 8;

#[derive(Clone, Debug)]
pub struct CombatShip {
    pub fleet_id: u32,
    pub faction: Faction,
    pub kind: ShipKind,
    pub x: u32,
    pub y: u32,
    pub hull: i32,
    pub max_hull: i32,
    pub shields: i32,
    pub max_shields: i32,
    pub initiative: u32,
    /// Raketen-Vorrat des Schiffes (MoO2: Schiffe tragen begrenzte
    /// Raketen mit; ist er leer, feuert das Schiff Laser).
    pub missiles: u32,
    /// Runde, in der das Schiff zerstört wurde (0 = noch lebend).
    /// Wird von der Explosion-Animation in der Anzeige genutzt.
    pub death_round: u32,
}

impl CombatShip {
    pub fn new(fleet_id: u32, faction: Faction, kind: ShipKind, x: u32, y: u32) -> Self {
        let ship = Ship::new(kind);
        CombatShip {
            fleet_id,
            faction,
            kind,
            x,
            y,
            hull: ship.hull,
            max_hull: ship.max_hull(),
            shields: ship.shields,
            max_shields: ship.max_shields(),
            initiative: kind.initiative(),
            missiles: 6,
            death_round: 0,
        }
    }

    pub fn alive(&self) -> bool {
        self.hull > 0
    }

    pub fn move_range(&self) -> u32 {
        self.kind.move_range()
    }

    pub fn range(&self) -> u32 {
        self.kind.range()
    }

    pub fn attack(&self) -> i32 {
        self.kind.attack()
    }

    pub fn distance(&self, other: &CombatShip) -> u32 {
        let dx = (self.x as i32 - other.x as i32).unsigned_abs();
        let dy = (self.y as i32 - other.y as i32).unsigned_abs();
        dx + dy
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatResult {
    /// Seite A (angreifende Flotte beim Aktivieren) hat gewonnen.
    SideAWon,
    /// Seite B (verteidigende Flotte) hat gewonnen.
    SideBWon,
}

/// Waffentyp des aktuellen Schiffs: Laser (Einzelziel) oder Raketen (AOE).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponKind {
    Laser,
    Raketen,
}

impl WeaponKind {
    pub fn label(self) -> &'static str {
        match self {
            WeaponKind::Laser => "Laser",
            WeaponKind::Raketen => "Raketen",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            WeaponKind::Laser => "Einzelziel, Schilde absorbieren",
            WeaponKind::Raketen => "AOE + durchdringen Schilde (Hull)",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CombatState {
    pub active: bool,
    pub system_id: usize,
    pub arriving_fleet_id: u32,
    pub defending_fleet_id: u32,
    pub player_fleet_id: u32,
    pub enemy_fleet_id: u32,
    /// Faktionen der beiden Seiten (A = Seite der player_fleet_id).
    pub side_a_faction: Faction,
    pub side_b_faction: Faction,
    pub ships: Vec<CombatShip>,
    pub turn_order: Vec<usize>,
    pub current_idx: usize,
    pub round: u32,
    pub log: Vec<String>,
    pub result: Option<CombatResult>,
    /// Letzter Treffer: (Quelle, Ziel, Schaden) – fuer Anzeige.
    pub last_hit: Option<(usize, usize, i32)>,
    /// Aktuell ausgewaehlte Waffe (Spielerwahl).
    pub selected_weapon: WeaponKind,
    /// Treffer-Puls fuer die Anzeige: wird bei jedem Schuss auf 3 gesetzt
    /// und in end_turn() decrementiert (0 = kein Blitz mehr).
    pub hit_pulse: u32,
}

impl CombatState {
    pub fn new() -> Self {
        CombatState {
            active: false,
            system_id: 0,
            arriving_fleet_id: 0,
            defending_fleet_id: 0,
            player_fleet_id: 0,
            enemy_fleet_id: 0,
            side_a_faction: Faction::Player,
            side_b_faction: Faction::Ai,
            ships: Vec::new(),
            turn_order: Vec::new(),
            current_idx: 0,
            round: 0,
            log: Vec::new(),
            result: None,
            last_hit: None,
            selected_weapon: WeaponKind::Laser,
            hit_pulse: 0,
        }
    }

    /// Startet den Kampf zwischen zwei Flotten. `defender_shield_bonus`
    /// (z. B. Bodenbatterie) wird den Verteidiger-Schiffen gutgeschrieben.
    /// Die Faktion jedes Schiffs folgt der Faktion seiner Flotte;
    /// Spieler-Schiffe erscheinen links, KI-Schiffe rechts.
    pub fn activate(
        &mut self,
        system_id: usize,
        arriving: &Fleet,
        defending: &Fleet,
        defender_shield_bonus: i32,
    ) {
        self.active = true;
        self.system_id = system_id;
        self.arriving_fleet_id = arriving.id;
        self.defending_fleet_id = defending.id;
        if arriving.owner == Faction::Player {
            self.player_fleet_id = arriving.id;
            self.enemy_fleet_id = defending.id;
        } else {
            self.player_fleet_id = defending.id;
            self.enemy_fleet_id = arriving.id;
        }
        // Seiten-Faktionen: A = Seite der player_fleet_id, B = die andere.
        self.side_a_faction = if self.player_fleet_id == arriving.id {
            arriving.owner
        } else {
            defending.owner
        };
        self.side_b_faction = if self.enemy_fleet_id == arriving.id {
            arriving.owner
        } else {
            defending.owner
        };
        if self.side_b_faction == self.side_a_faction {
            // Absicherung: zwei gleiche Fraktionen koennen nicht kaempfen.
            self.side_b_faction = match self.side_a_faction {
                Faction::Player => Faction::Ai,
                Faction::Ai => Faction::Ai2,
                Faction::Ai2 => Faction::Ai,
                Faction::Ai3 => Faction::Ai,
            };
        }
        self.ships.clear();
        self.log.clear();
        self.result = None;
        self.last_hit = None;

        let mut player_ships: Vec<(u32, ShipKind)> = Vec::new();
        let mut enemy_ships: Vec<(u32, ShipKind)> = Vec::new();
        for s in arriving.alive_ships() {
            if arriving.owner == self.side_a_faction {
                player_ships.push((arriving.id, s.kind));
            } else {
                enemy_ships.push((arriving.id, s.kind));
            }
        }
        for s in defending.alive_ships() {
            if defending.owner == self.side_a_faction {
                player_ships.push((defending.id, s.kind));
            } else {
                enemy_ships.push((defending.id, s.kind));
            }
        }

        let player_count = player_ships.len();
        let enemy_count = enemy_ships.len();

        for (i, (fleet_id, kind)) in player_ships.iter().enumerate() {
            let y = spread_y(i, player_count, GRID_H);
            self.ships
                .push(CombatShip::new(*fleet_id, self.side_a_faction, *kind, 1, y));
        }
        for (i, (fleet_id, kind)) in enemy_ships.iter().enumerate() {
            let y = spread_y(i, enemy_count, GRID_H);
            self.ships.push(CombatShip::new(
                *fleet_id,
                self.side_b_faction,
                *kind,
                GRID_W - 2,
                y,
            ));
        }

        // Verteidiger-Bonus (Bodenbatterie): Schilde des Verteidigers+
        if defender_shield_bonus > 0 {
            for s in self.ships.iter_mut() {
                if s.fleet_id == defending.id {
                    s.shields += defender_shield_bonus;
                    s.max_shields += defender_shield_bonus;
                }
            }
        }

        self.round = 1;
        self.rebuild_turn_order();
        self.current_idx = 0;
        self.push_log("Kampf ausgeloest - Initiative!".to_string());
    }

    fn rebuild_turn_order(&mut self) {
        let mut order: Vec<usize> = (0..self.ships.len())
            .filter(|&i| self.ships[i].alive())
            .collect();
        order.sort_by(|&a, &b| {
            self.ships[b]
                .initiative
                .cmp(&self.ships[a].initiative)
                .then(a.cmp(&b))
        });
        self.turn_order = order;
    }

    pub fn current_ship_idx(&self) -> Option<usize> {
        self.turn_order.get(self.current_idx).copied().filter(|&i| {
            self.ships.get(i).map(|s| s.alive()).unwrap_or(false)
        })
    }

    pub fn current_ship(&self) -> Option<&CombatShip> {
        self.current_ship_idx().map(|i| &self.ships[i])
    }

    pub fn current_is_player(&self) -> bool {
        self.current_ship()
            .map(|s| s.faction == Faction::Player)
            .unwrap_or(false)
    }

    /// Moegliche Zielfelder fuer das aktuelle Schiff (Bewegung).
    pub fn reachable_tiles(&self) -> Vec<(u32, u32)> {
        let Some(idx) = self.current_ship_idx() else {
            return Vec::new();
        };
        let ship = &self.ships[idx];
        let range = ship.move_range();
        let mut out = Vec::new();
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let manhattan = (ship.x as i32 - x as i32).unsigned_abs()
                    + (ship.y as i32 - y as i32).unsigned_abs();
                if manhattan == 0 || manhattan > range {
                    continue;
                }
                if self.occupied(x, y) {
                    continue;
                }
                out.push((x, y));
            }
        }
        out
    }

    fn occupied(&self, x: u32, y: u32) -> bool {
        self.ships
            .iter()
            .any(|s| s.alive() && s.x == x && s.y == y)
    }

    pub fn move_current(&mut self, x: u32, y: u32) -> bool {
        let Some(idx) = self.current_ship_idx() else {
            return false;
        };
        if !self.reachable_tiles().contains(&(x, y)) {
            return false;
        }
        self.ships[idx].x = x;
        self.ships[idx].y = y;
        self.push_log(format!(
            "{} bewegt sich nach ({}, {})",
            self.ships[idx].kind.label(),
            x,
            y
        ));
        true
    }

    /// Moegliche Ziele fuer das aktuelle Schiff (Schuss).
    pub fn targetable_ships(&self) -> Vec<usize> {
        let Some(idx) = self.current_ship_idx() else {
            return Vec::new();
        };
        let faction = self.ships[idx].faction;
        let range = self.ships[idx].range();
        let mut out = Vec::new();
        for (i, other) in self.ships.iter().enumerate() {
            if !other.alive() {
                continue;
            }
            if other.faction == faction {
                continue;
            }
            let dist = self.ships[idx].distance(other);
            if dist <= range {
                out.push(i);
            }
        }
        out
    }

    /// Vorschau: Rohschaden, den das aktuelle Schiff mit der Waffenstufe
    /// `weapons_level` auf das Ziel anrichtet (0 bei ungueltigem Ziel).
    pub fn preview_damage(&self, target_idx: usize, weapons_level: u8) -> i32 {
        let Some(idx) = self.current_ship_idx() else {
            return 0;
        };
        if !self.targetable_ships().contains(&target_idx) {
            return 0;
        }
        let mult = 1.0 + 0.25 * weapons_level as f64;
        (self.ships[idx].attack() as f64 * mult).round() as i32
    }

    /// Wendet Schaden an (Schilde zuerst, dann Hull).
    fn apply_damage(&mut self, target_idx: usize, dmg: i32) {
        let target = &mut self.ships[target_idx];
        let mut remaining = dmg;
        if target.shields > 0 {
            let absorbed = target.shields.min(remaining);
            target.shields -= absorbed;
            remaining -= absorbed;
        }
        if remaining > 0 {
            target.hull -= remaining;
            if target.hull < 0 {
                target.hull = 0;
            }
            if target.hull == 0 && target.death_round == 0 {
                target.death_round = self.round;
            }
        }
    }

    /// Fuegt Schaden direkt der Huelle zu (Raketen ignorieren Schilde).
    fn damage_hull(&mut self, target_idx: usize, dmg: i32) {
        let target = &mut self.ships[target_idx];
        target.hull = (target.hull - dmg).max(0);
        if target.hull == 0 && target.death_round == 0 {
            target.death_round = self.round;
        }
    }

    /// Feuert auf ein Ziel. Gibt Gesamtschaden zurück (0 bei ungültigem Ziel).
    /// Laser trifft nur das Ziel; Raketen treffen zusätzlich Gegner im 1-Feld-Umfeld.
    pub fn fire_at(
        &mut self,
        target_idx: usize,
        weapons_level: u8,
        weapon: WeaponKind,
    ) -> i32 {
        let Some(idx) = self.current_ship_idx() else {
            return 0;
        };
        if !self.targetable_ships().contains(&target_idx) {
            return 0;
        }
        let weapons_mult = 1.0 + 0.25 * weapons_level as f64;
        let attack = self.ships[idx].attack();
        let dmg = (attack as f64 * weapons_mult).round() as i32;

        // Raketen-Vorrat: ist er leer, wird automatisch auf Laser
        // zurueckgefallen (MoO2-Verhalten).
        let mut weapon = weapon;
        if weapon == WeaponKind::Raketen {
            if self.ships[idx].missiles == 0 {
                self.push_log(format!(
                    "{} hat keine Raketen mehr - schiesst Laser",
                    self.ships[idx].kind.label()
                ));
                weapon = WeaponKind::Laser;
            } else {
                self.ships[idx].missiles -= 1;
            }
        }

        // Laser: Schilde absorbieren zuerst. Raketen: durchdringen die
        // Schilde und treffen direkt auf die Huelle (MoO2-Regel). Ein
        // Bomber ignoriert Schilde immer (unabhaengig von der Waffe).
        let attacker_kind = self.ships[idx].kind;
        let bypass_shields = attacker_kind == ShipKind::Bomber;
        match weapon {            WeaponKind::Laser if !bypass_shields => self.apply_damage(target_idx, dmg),
            _ => self.damage_hull(target_idx, dmg),
        }
        let mut total = dmg;

        // Raketen: Gegner in Manhattan-Distanz <= 1 um das Ziel bekommen 50%
        // (Bomber fliegen single-target, keine AOE).
        if weapon == WeaponKind::Raketen && !bypass_shields {
            let target_faction = self.ships[target_idx].faction;
            let tx = self.ships[target_idx].x;
            let ty = self.ships[target_idx].y;
            let neighbors: Vec<usize> = (0..self.ships.len())
                .filter(|&i| {
                    i != target_idx
                        && self.ships[i].alive()
                        && self.ships[i].faction == target_faction
                        && (self.ships[i].x as i32 - tx as i32).unsigned_abs()
                            + (self.ships[i].y as i32 - ty as i32).unsigned_abs()
                            <= 1
                })
                .collect();
            for i in neighbors {
                let dmg_n = (attack as f64 * weapons_mult * 0.5).round() as i32;
                self.damage_hull(i, dmg_n);
                total += dmg_n;
            }
        }

        self.last_hit = Some((idx, target_idx, dmg));
        self.hit_pulse = 3;
        self.push_log(format!(
            "{} trifft {} mit {} fuer {} Schaden (Hull: {}/{})",
            self.ships[idx].kind.label(),
            self.ships[target_idx].kind.label(),
            weapon.label(),
            dmg,
            self.ships[target_idx].hull,
            self.ships[target_idx].max_hull
        ));
        total
    }

    /// Fährt das aktuelle Schiff durch den Aktions-Zyklus.
    /// Nachdem alle Schiffe gehandelt haben: neue Runde.
    pub fn end_turn(&mut self) {
        self.hit_pulse = self.hit_pulse.saturating_sub(1);
        self.current_idx += 1;
        if self.current_idx >= self.turn_order.len() {
            self.round += 1;
            self.rebuild_turn_order();
            self.current_idx = 0;
            self.push_log(format!("Runde {} beginnt", self.round));
        }
        self.check_result();
    }

    pub fn check_result(&mut self) {
        let side_a_alive = self
            .ships
            .iter()
            .any(|s| s.alive() && s.faction == self.side_a_faction);
        let side_b_alive = self
            .ships
            .iter()
            .any(|s| s.alive() && s.faction == self.side_b_faction);
        if !side_b_alive && side_a_alive {
            self.result = Some(CombatResult::SideAWon);
            self.push_log(format!("Sieger: {}!", self.side_a_faction.label()));
        } else if !side_a_alive && side_b_alive {
            self.result = Some(CombatResult::SideBWon);
            self.push_log(format!("Sieger: {}!", self.side_b_faction.label()));
        }
    }

    pub fn is_over(&self) -> bool {
        self.result.is_some()
    }

    pub fn deactivate(&mut self) {
        self.active = false;
        self.ships.clear();
        self.turn_order.clear();
        self.log.clear();
        self.result = None;
        self.last_hit = None;
    }

    pub fn push_log(&mut self, msg: String) {
        self.log.push(msg);
        if self.log.len() > 40 {
            self.log.remove(0);
        }
    }

    /// Schiffs-Indizes (alive) der Spielerfaction.
    pub fn player_ships_alive(&self) -> usize {
        self.ships
            .iter()
            .filter(|s| s.alive() && s.faction == Faction::Player)
            .count()
    }

    pub fn enemy_ships_alive(&self) -> usize {
        self.ships
            .iter()
            .filter(|s| s.alive() && s.faction == Faction::Ai)
            .count()
    }
}

/// Breitet Elemente gleichmäßig über die Grid-Höhe aus.
fn spread_y(index: usize, total: usize, grid_h: u32) -> u32 {
    if total <= 1 {
        return grid_h / 2;
    }
    let step = grid_h as f32 / (total + 1) as f32;
    (step * (index as f32 + 1.0)).floor() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_fleet(id: u32, owner: Faction, system: usize) -> Fleet {
        Fleet::docked(
            id,
            owner,
            system,
            vec![Ship::new(ShipKind::Zerstoerer), Ship::new(ShipKind::Scout)],
        )
    }

    #[test]
    fn ground_battery_bonus_boosts_defender() {
        let mut cs = CombatState::new();
        let p = make_fleet(1, Faction::Player, 0);
        let e = make_fleet(2, Faction::Ai, 0);
        cs.activate(0, &p, &e, 15);
        // Verteidiger (Flotte 2) bekommt +15 Schilde.
        for s in cs.ships.iter().filter(|s| s.fleet_id == 2) {
            assert_eq!(s.shields, s.kind.shields() + 15);
            assert_eq!(s.max_shields, s.kind.shields() + 15);
        }
        // Angreifer (Flotte 1) bleibt unbeeinflusst.
        for s in cs.ships.iter().filter(|s| s.fleet_id == 1) {
            assert_eq!(s.shields, s.kind.shields());
        }
    }

    #[test]
    fn combat_activates_and_resolves() {
        let mut cs = CombatState::new();
        let p = make_fleet(1, Faction::Player, 0);
        let e = make_fleet(2, Faction::Ai, 0);
        cs.activate(0, &p, &e, 0);
        assert!(cs.active);
        assert_eq!(cs.ships.len(), 4);
        assert_eq!(cs.turn_order.len(), 4);
        assert_eq!(cs.player_fleet_id, 1);
        assert_eq!(cs.enemy_fleet_id, 2);

        // Kampf bis zum Ende laufen lassen (beliebige Aktion)
        let mut guard = 0;
        while !cs.is_over() && guard < 500 {
            let targets = cs.targetable_ships();
            if !targets.is_empty() {
                cs.fire_at(targets[0], 0, WeaponKind::Laser);
            } else {
                let tiles = cs.reachable_tiles();
                if let Some(&(tx, ty)) = tiles.first() {
                    cs.move_current(tx, ty);
                }
            }
            cs.end_turn();
            guard += 1;
        }
        assert!(cs.is_over());
        assert!(cs.result.is_some());
    }

    #[test]
    fn preview_damage_scales_with_weapon_level() {
        let mut cs = CombatState::new();
        cs.ships = vec![
            CombatShip::new(1, Faction::Player, ShipKind::Zerstoerer, 0, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Scout, 3, 4),
        ];
        cs.active = true;
        cs.turn_order = vec![0];
        cs.current_idx = 0;
        cs.round = 1;
        let base = cs.preview_damage(1, 0);
        assert!(base > 0);
        // Waffenstufe 2 = +50% Schaden.
        assert_eq!(cs.preview_damage(1, 2), (base as f64 * 1.5).round() as i32);
        // Ungueltiges Ziel = 0.
        assert_eq!(cs.preview_damage(0, 0), 0);
    }

    #[test]
    fn rockets_bypass_shields() {
        let mut cs = CombatState::new();
        cs.ships = vec![
            CombatShip::new(1, Faction::Player, ShipKind::Zerstoerer, 0, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Zerstoerer, 3, 4),
        ];
        cs.active = true;
        cs.turn_order = vec![0];
        cs.current_idx = 0;
        cs.round = 1;
        let shields_before = cs.ships[1].shields;
        cs.fire_at(1, 0, WeaponKind::Raketen);
        // Schilde bleiben unangetastet, Hull sinkt direkt.
        assert_eq!(cs.ships[1].shields, shields_before);
        assert!(cs.ships[1].hull < cs.ships[1].max_hull);
    }

    #[test]
    fn empty_missile_stock_falls_back_to_laser() {
        let mut cs = CombatState::new();
        cs.ships = vec![
            CombatShip::new(1, Faction::Player, ShipKind::Zerstoerer, 0, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Zerstoerer, 3, 4),
        ];
        cs.active = true;
        cs.turn_order = vec![0];
        cs.current_idx = 0;
        cs.round = 1;
        // Erster Schuss: Rakete wird konsumiert, trifft direkt die Huelle.
        cs.ships[0].missiles = 1;
        cs.fire_at(1, 0, WeaponKind::Raketen);
        assert_eq!(cs.ships[0].missiles, 0);
        let hull_after_first = cs.ships[1].hull;
        assert!(hull_after_first < cs.ships[1].max_hull);
        assert_eq!(cs.ships[1].shields, cs.ships[1].max_shields);
        // Zweiter Schuss: Vorrat leer -> Rueckfall auf Laser, der von den
        // Schilden absorbiert wird (Huelle bleibt unveraendert).
        cs.fire_at(1, 0, WeaponKind::Raketen);
        assert!(cs.ships[1].shields < cs.ships[1].max_shields);
        assert_eq!(cs.ships[1].hull, hull_after_first);
    }

    #[test]
    fn bomber_ignores_shields_and_has_no_aoe() {
        let mut cs = CombatState::new();
        cs.ships = vec![
            CombatShip::new(1, Faction::Player, ShipKind::Bomber, 0, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Zerstoerer, 1, 4),
            CombatShip::new(3, Faction::Ai, ShipKind::Scout, 1, 5),
        ];
        cs.active = true;
        cs.turn_order = vec![0];
        cs.current_idx = 0;
        cs.round = 1;
        let shields_before = cs.ships[1].shields;
        cs.fire_at(1, 0, WeaponKind::Laser);
        // Bomber ignoriert Schilde ...
        assert_eq!(cs.ships[1].shields, shields_before);
        assert!(cs.ships[1].hull < cs.ships[1].max_hull);
        // ... und hat keine AOE: Nachbar bleibt unverletzt.
        assert_eq!(cs.ships[2].hull, cs.ships[2].max_hull);
    }

    #[test]
    fn rockets_hit_neighbors() {
        let mut cs = CombatState::new();
        cs.ships = vec![
            CombatShip::new(1, Faction::Player, ShipKind::Zerstoerer, 0, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Scout, 3, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Scout, 3, 5),
        ];
        cs.active = true;
        cs.turn_order = vec![0]; // nur Spieler schuetzen lassen
        cs.current_idx = 0;
        cs.round = 1;
        let target = 1;
        let dmg = cs.fire_at(target, 0, WeaponKind::Raketen);
        assert!(dmg > 0);
        // Nachbar (Index 2) muss auch getroffen worden sein (50%)
        assert!(cs.ships[2].shields < cs.ships[2].max_shields
            || cs.ships[2].hull < cs.ships[2].max_hull);
    }

    #[test]
    fn laser_does_not_hit_neighbors() {
        let mut cs = CombatState::new();
        cs.ships = vec![
            CombatShip::new(1, Faction::Player, ShipKind::Zerstoerer, 0, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Scout, 3, 4),
            CombatShip::new(2, Faction::Ai, ShipKind::Scout, 3, 5),
        ];
        cs.active = true;
        cs.turn_order = vec![0];
        cs.current_idx = 0;
        cs.round = 1;
        let dmg = cs.fire_at(1, 0, WeaponKind::Laser);
        assert!(dmg > 0);
        assert_eq!(cs.ships[2].shields, cs.ships[2].max_shields);
        assert_eq!(cs.ships[2].hull, cs.ships[2].max_hull);
    }

    #[test]
    fn fire_damages_shields_before_hull() {
        let mut cs = CombatState::new();
        let p = make_fleet(1, Faction::Player, 0);
        let e = make_fleet(2, Faction::Ai, 0);
        cs.activate(0, &p, &e, 0);
        // Bringe ein Spieler-Schiff in Reichweite und schieße
        // (einfach: aktuelles Schiff schießen lassen, wenn Zielbar)
        let targets = cs.targetable_ships();
        if !targets.is_empty() {
            let target_idx = targets[0];
            let shields_before = cs.ships[target_idx].shields;
            let dmg = cs.fire_at(target_idx, 0, WeaponKind::Laser);
            assert!(dmg > 0);
            // Schaden muss durch Schilde absorbiert worden sein (Schilde sinken oder Hull)
            assert!(cs.ships[target_idx].shields < shields_before
                || cs.ships[target_idx].hull < cs.ships[target_idx].max_hull);
        }
    }
}
