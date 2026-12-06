//! Kern-Datenmodelle des 4X-Prototyps.

use macroquad::prelude::*;

// ---------------------------------------------------------------------------
// Sterne & Planeten
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StarColor {
    Gelb,
    Rot,
    Blau,
    Weiss,
}

impl StarColor {
    pub fn label(self) -> &'static str {
        match self {
            StarColor::Gelb => "Gelb",
            StarColor::Rot => "Rot",
            StarColor::Blau => "Blau",
            StarColor::Weiss => "Weiss",
        }
    }

    pub fn color(self) -> Color {
        match self {
            StarColor::Gelb => Color::new(1.00, 0.85, 0.35, 1.0),
            StarColor::Rot => Color::new(1.00, 0.45, 0.28, 1.0),
            StarColor::Blau => Color::new(0.55, 0.78, 1.00, 1.0),
            StarColor::Weiss => Color::new(1.00, 0.98, 0.90, 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    Terranisch,
    Ozean,
    Wueste,
    Vulkanisch,
}

impl Biome {
    pub fn label(self) -> &'static str {
        match self {
            Biome::Terranisch => "Terranisch",
            Biome::Ozean => "Ozean",
            Biome::Wueste => "Wueste",
            Biome::Vulkanisch => "Vulkanisch",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Biome::Terranisch => Color::new(0.35, 0.80, 0.40, 1.0),
            Biome::Ozean => Color::new(0.30, 0.55, 0.95, 1.0),
            Biome::Wueste => Color::new(0.95, 0.70, 0.35, 1.0),
            Biome::Vulkanisch => Color::new(0.90, 0.30, 0.25, 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Klein,
    Mittel,
    Gross,
}

impl Size {
    pub fn label(self) -> &'static str {
        match self {
            Size::Klein => "Klein",
            Size::Mittel => "Mittel",
            Size::Gross => "Gross",
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Size::Klein => 0,
            Size::Mittel => 1,
            Size::Gross => 2,
        }
    }

    /// MoO2-Treue: Die Planetengroesse bestimmt, wie viele Siedler
    /// die Kolonie dauerhaft ernhren kann (Bevoelkerungslimit).
    pub fn population_cap(self) -> i32 {
        match self {
            Size::Klein => 12,
            Size::Mittel => 16,
            Size::Gross => 22,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wealth {
    Arm,
    Normal,
    Reich,
}

impl Wealth {
    pub fn label(self) -> &'static str {
        match self {
            Wealth::Arm => "Arm",
            Wealth::Normal => "Normal",
            Wealth::Reich => "Reich",
        }
    }

    pub fn index(self) -> u8 {
        match self {
            Wealth::Arm => 0,
            Wealth::Normal => 1,
            Wealth::Reich => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planet {
    pub name: String,
    pub biome: Biome,
    pub size: Size,
    pub wealth: Wealth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faction {
    Player,
    Ai,
    /// Zweite KI-Fraktion (MoO2: mehrere Volker in einer Galaxie).
    Ai2,
    /// Dritte KI-Fraktion.
    Ai3,
}

impl Faction {
    pub fn label(self) -> &'static str {
        match self {
            Faction::Player => "Spieler",
            Faction::Ai => "KI",
            Faction::Ai2 => "KI 2",
            Faction::Ai3 => "KI 3",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Faction::Player => Color::new(0.35, 0.95, 0.55, 1.0),
            Faction::Ai => Color::new(0.95, 0.35, 0.30, 1.0),
            Faction::Ai2 => Color::new(0.72, 0.40, 0.95, 1.0),
            Faction::Ai3 => Color::new(1.00, 0.62, 0.15, 1.0),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StarSystem {
    pub id: usize,
    pub name: String,
    /// Normalisierte Position (0..1) auf der Galaxiekarte.
    pub nx: f32,
    pub ny: f32,
    pub star_color: StarColor,
    pub planets: Vec<Planet>,
    pub owner: Option<Faction>,
}

// ---------------------------------------------------------------------------
// Flotten & Schiffe
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShipKind {
    Scout,
    Kolonieschiff,
    Zerstoerer,
    /// Schneller mittelstarker Kreuzer: gute Bewegung, grosse Reichweite.
    Kreuzer,
    /// Schweres Kampfschiff: viel Huelle, starke Waffen, langsam im Bau.
    Schlachtschiff,
    /// Billiger Bomber: ignoriert Schilde (trifft direkt die Huelle),
    /// aber nur ein Ziel und keine AOE.
    Bomber,
    /// Schneller Jaeger: billig, flink, gute Schilde fuer seine Groesse.
    Jaeger,
}

impl ShipKind {
    pub fn label(self) -> &'static str {
        match self {
            ShipKind::Scout => "Scout",
            ShipKind::Kolonieschiff => "Kolonieschiff",
            ShipKind::Zerstoerer => "Zerstoerer",
            ShipKind::Kreuzer => "Kreuzer",
            ShipKind::Schlachtschiff => "Schlachtschiff",
            ShipKind::Bomber => "Bomber",
            ShipKind::Jaeger => "Jaeger",
        }
    }

    pub fn hull(self) -> i32 {
        match self {
            ShipKind::Scout => 20,
            ShipKind::Kolonieschiff => 40,
            ShipKind::Zerstoerer => 60,
            ShipKind::Kreuzer => 100,
            ShipKind::Schlachtschiff => 140,
            ShipKind::Bomber => 60,
            ShipKind::Jaeger => 30,
        }
    }

    pub fn shields(self) -> i32 {
        match self {
            ShipKind::Scout => 10,
            ShipKind::Kolonieschiff => 20,
            ShipKind::Zerstoerer => 40,
            ShipKind::Kreuzer => 30,
            ShipKind::Schlachtschiff => 50,
            ShipKind::Bomber => 10,
            ShipKind::Jaeger => 20,
        }
    }

    pub fn attack(self) -> i32 {
        match self {
            ShipKind::Scout => 5,
            ShipKind::Kolonieschiff => 2,
            ShipKind::Zerstoerer => 12,
            ShipKind::Kreuzer => 17,
            ShipKind::Schlachtschiff => 22,
            ShipKind::Bomber => 24,
            ShipKind::Jaeger => 8,
        }
    }

    pub fn cost(self) -> i64 {
        match self {
            ShipKind::Scout => 40,
            ShipKind::Kolonieschiff => 80,
            ShipKind::Zerstoerer => 140,
            ShipKind::Kreuzer => 220,
            ShipKind::Schlachtschiff => 300,
            ShipKind::Bomber => 160,
            ShipKind::Jaeger => 60,
        }
    }

    pub fn duration(self) -> u32 {
        match self {
            ShipKind::Scout => 1,
            ShipKind::Kolonieschiff => 2,
            ShipKind::Zerstoerer => 3,
            ShipKind::Kreuzer => 3,
            ShipKind::Schlachtschiff => 4,
            ShipKind::Bomber => 3,
            ShipKind::Jaeger => 1,
        }
    }

    pub fn initiative(self) -> u32 {
        match self {
            ShipKind::Scout => 10,
            ShipKind::Kolonieschiff => 6,
            ShipKind::Zerstoerer => 8,
            ShipKind::Kreuzer => 7,
            ShipKind::Schlachtschiff => 6,
            ShipKind::Bomber => 5,
            ShipKind::Jaeger => 9,
        }
    }

    pub fn move_range(self) -> u32 {
        match self {
            ShipKind::Scout => 2,
            ShipKind::Kolonieschiff => 1,
            ShipKind::Zerstoerer => 1,
            ShipKind::Kreuzer => 2,
            ShipKind::Schlachtschiff => 1,
            ShipKind::Bomber => 2,
            ShipKind::Jaeger => 3,
        }
    }

    pub fn range(self) -> u32 {
        match self {
            ShipKind::Scout => 3,
            ShipKind::Kolonieschiff => 2,
            ShipKind::Zerstoerer => 4,
            ShipKind::Kreuzer => 4,
            ShipKind::Schlachtschiff => 5,
            ShipKind::Bomber => 3,
            ShipKind::Jaeger => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Ship {
    pub kind: ShipKind,
    pub hull: i32,
    pub shields: i32,
}

impl Ship {
    pub fn new(kind: ShipKind) -> Self {
        Ship {
            kind,
            hull: kind.hull(),
            shields: kind.shields(),
        }
    }

    pub fn max_hull(&self) -> i32 {
        self.kind.hull()
    }

    pub fn max_shields(&self) -> i32 {
        self.kind.shields()
    }

    pub fn alive(&self) -> bool {
        self.hull > 0
    }
}

#[derive(Clone, Debug)]
pub struct Fleet {
    pub id: u32,
    pub owner: Faction,
    /// System, in dem die Flotte dockt (oder von dem sie zuletzt ausgeflogen ist).
    pub system_id: Option<usize>,
    /// Zielsystem, falls in Transit.
    pub target_id: Option<usize>,
    /// Ursprungssystem des laufenden Legs.
    pub origin_id: usize,
    pub turns_left: u32,
    pub total_turns: u32,
    pub ships: Vec<Ship>,
}

impl Fleet {
    pub fn docked(id: u32, owner: Faction, system_id: usize, ships: Vec<Ship>) -> Self {
        Fleet {
            id,
            owner,
            system_id: Some(system_id),
            target_id: None,
            origin_id: system_id,
            turns_left: 0,
            total_turns: 0,
            ships,
        }
    }

    pub fn in_transit(&self) -> bool {
        self.system_id.is_none() && self.target_id.is_some()
    }

    /// Normierte Position (0..1) der Flotte. `None`, wenn Daten inkonsistent.
    pub fn normalized_pos(&self, systems: &[StarSystem]) -> Option<(f32, f32)> {
        if let Some(sid) = self.system_id {
            return systems.get(sid).map(|s| (s.nx, s.ny));
        }
        if let Some(tid) = self.target_id {
            let origin = systems.get(self.origin_id)?;
            let target = systems.get(tid)?;
            let progress = if self.total_turns == 0 {
                1.0
            } else {
                1.0 - (self.turns_left as f32 / self.total_turns as f32)
            };
            let nx = origin.nx + (target.nx - origin.nx) * progress;
            let ny = origin.ny + (target.ny - origin.ny) * progress;
            return Some((nx, ny));
        }
        None
    }

    pub fn ship_count(&self) -> usize {
        self.ships.iter().filter(|s| s.alive()).count()
    }

    pub fn strength(&self) -> i32 {
        self.ships
            .iter()
            .filter(|s| s.alive())
            .map(|s| s.kind.attack() + s.shields + s.hull)
            .sum()
    }

    pub fn alive_ships(&self) -> Vec<Ship> {
        self.ships.iter().filter(|s| s.alive()).cloned().collect()
    }
}

// ---------------------------------------------------------------------------
// Gebäude & Kolonien
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildingKind {
    Fabrik,
    Forschungslabor,
    Sensorarray,
    Bodenbatterie,
    Handelszentrum,
    Geheimdienst,
}

impl BuildingKind {
    pub fn label(self) -> &'static str {
        match self {
            BuildingKind::Fabrik => "Automatische Fabrik",
            BuildingKind::Forschungslabor => "Forschungslabor",
            BuildingKind::Sensorarray => "Sensorarray",
            BuildingKind::Bodenbatterie => "Bodenbatterie",
            BuildingKind::Handelszentrum => "Handelszentrum",
            BuildingKind::Geheimdienst => "Geheimdienst",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            BuildingKind::Fabrik => "+50% Credits pro Runde",
            BuildingKind::Forschungslabor => "+2 RP pro Runde",
            BuildingKind::Sensorarray => "Beleuchtet das Systemgebiet beim Fertigstellen",
            BuildingKind::Bodenbatterie => "+15 Schilde fuer die Verteidigung im Kampf",
            BuildingKind::Handelszentrum => "+8 Credits pro Runde",
            BuildingKind::Geheimdienst => "Deckt pro Runde ein unbekanntes System auf",
        }
    }

    pub fn cost(self) -> i64 {
        match self {
            BuildingKind::Fabrik => 120,
            BuildingKind::Forschungslabor => 100,
            BuildingKind::Sensorarray => 60,
            BuildingKind::Bodenbatterie => 90,
            BuildingKind::Handelszentrum => 110,
            BuildingKind::Geheimdienst => 100,
        }
    }

    pub fn duration(self) -> u32 {
        match self {
            BuildingKind::Fabrik => 2,
            BuildingKind::Forschungslabor => 2,
            BuildingKind::Sensorarray => 2,
            BuildingKind::Bodenbatterie => 3,
            BuildingKind::Handelszentrum => 2,
            BuildingKind::Geheimdienst => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildItem {
    Building(BuildingKind),
    Ship(ShipKind),
}

impl BuildItem {
    pub fn label(&self) -> &'static str {
        match self {
            BuildItem::Building(kind) => kind.label(),
            BuildItem::Ship(kind) => kind.label(),
        }
    }

    pub fn cost(&self) -> i64 {
        match self {
            BuildItem::Building(kind) => kind.cost(),
            BuildItem::Ship(kind) => kind.cost(),
        }
    }

    pub fn duration(&self) -> u32 {
        match self {
            BuildItem::Building(kind) => kind.duration(),
            BuildItem::Ship(kind) => kind.duration(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct BuildQueueItem {
    pub item: BuildItem,
    pub turns_left: u32,
}

#[derive(Clone, Debug)]
pub struct Colony {
    pub system_id: usize,
    /// Gehoert die Kolonie dem Spieler oder der KI?
    pub owner: Faction,
    pub population: i32,
    pub farming: i32,
    pub production: i32,
    pub science: i32,
    /// Biome + Reichtum + Groesse des ersten Planeten (Spezialisierung).
    pub biome: Biome,
    pub wealth: Wealth,
    pub size: Size,
    pub buildings: Vec<BuildingKind>,
    pub queue: Vec<BuildQueueItem>,
}

impl Colony {
    pub fn new(system: &StarSystem, owner: Faction) -> Self {
        let planet_count = system.planets.len();
        let population = 4 + planet_count as i32;
        let (biome, wealth, size) = match system.planets.first() {
            Some(p) => (p.biome, p.wealth, p.size),
            None => (Biome::Terranisch, Wealth::Normal, Size::Mittel),
        };
        Colony {
            system_id: system.id,
            owner,
            population,
            farming: 1,
            production: (population - 2).max(0),
            science: 1,
            biome,
            wealth,
            size,
            buildings: Vec::new(),
            queue: Vec::new(),
        }
    }

    pub fn total_alloc(&self) -> i32 {
        self.farming + self.production + self.science
    }

    pub fn is_balanced(&self) -> bool {
        self.total_alloc() == self.population
    }

    pub fn has_building(&self, kind: BuildingKind) -> bool {
        self.buildings.contains(&kind)
    }

    pub fn credits_per_turn(&self, industry_level: u8) -> i64 {
        let bonus = 1.0 + 0.25 * industry_level as f64;
        let mut credits = (self.production as f64 * 6.0 * bonus) as i64;
        if self.has_building(BuildingKind::Fabrik) {
            credits = (credits as f64 * 1.5) as i64;
        }
        // Reichtum des Planeten: +15% / +30% Credits.
        let wealth_mult = 1.0 + 0.15 * self.wealth.index() as f64;
        credits = (credits as f64 * wealth_mult) as i64;
        // Biome-Bonus (Spezialisierung).
        credits += match self.biome {
            Biome::Terranisch => 1,
            Biome::Ozean => 2,
            Biome::Wueste => 3,
            Biome::Vulkanisch => 5,
        };
        // Planetengroesse: grossere Planeten arbeiten sich besser.
        credits += match self.size {
            Size::Klein => 0,
            Size::Mittel => 1,
            Size::Gross => 3,
        };
        if self.has_building(BuildingKind::Handelszentrum) {
            credits += 8;
        }
        credits
    }

    pub fn rp_per_turn(&self) -> i64 {
        let mut rp = self.science as i64 * 2;
        if self.has_building(BuildingKind::Forschungslabor) {
            rp += 2;
        }
        // Terranische Planeten: +1 RP (Forschungsparadies).
        if self.biome == Biome::Terranisch {
            rp += 1;
        }
        rp
    }

    pub fn add_to_queue(&mut self, item: BuildItem) -> bool {
        if self.queue.len() >= 5 {
            return false;
        }
        // Gebäude nur einmal bauen (fertig oder bereits in der Warteschlange)
        if let BuildItem::Building(kind) = item {
            if self.has_building(kind) {
                return false;
            }
            if self
                .queue
                .iter()
                .any(|q| matches!(q.item, BuildItem::Building(k) if k == kind))
            {
                return false;
            }
        }
        let turns_left = item.duration();
        self.queue.push(BuildQueueItem { item, turns_left });
        true
    }
}

// ---------------------------------------------------------------------------
// Technologiebaum
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TechCategory {
    Antrieb,
    Waffen,
    Industrie,
    Panzerung,
}

impl TechCategory {
    pub fn label(self) -> &'static str {
        match self {
            TechCategory::Antrieb => "Antrieb",
            TechCategory::Waffen => "Waffen",
            TechCategory::Industrie => "Industrie",
            TechCategory::Panzerung => "Panzerung",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            TechCategory::Antrieb => "Flotten unterwegs schneller",
            TechCategory::Waffen => "Schaden +25%/Stufe",
            TechCategory::Industrie => "Credits +25%/Stufe",
            TechCategory::Panzerung => "Huelle +10%/Stufe (Kampf)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TechId {
    AntriebStufe1,
    AntriebStufe2,
    WaffenStufe1,
    WaffenStufe2,
    IndustrieStufe1,
    IndustrieStufe2,
    PanzerungStufe1,
    PanzerungStufe2,
}

impl TechId {
    pub fn category(self) -> TechCategory {
        match self {
            TechId::AntriebStufe1 | TechId::AntriebStufe2 => TechCategory::Antrieb,
            TechId::WaffenStufe1 | TechId::WaffenStufe2 => TechCategory::Waffen,
            TechId::IndustrieStufe1 | TechId::IndustrieStufe2 => TechCategory::Industrie,
            TechId::PanzerungStufe1 | TechId::PanzerungStufe2 => TechCategory::Panzerung,
        }
    }

    pub fn level(self) -> u8 {
        match self {
            TechId::AntriebStufe1
            | TechId::WaffenStufe1
            | TechId::IndustrieStufe1 => 1,
            TechId::AntriebStufe2
            | TechId::WaffenStufe2
            | TechId::IndustrieStufe2
            | TechId::PanzerungStufe2 => 2,
            TechId::PanzerungStufe1 => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TechId::AntriebStufe1 => "Hyperantrieb I",
            TechId::AntriebStufe2 => "Hyperantrieb II",
            TechId::WaffenStufe1 => "Laserkanonen",
            TechId::WaffenStufe2 => "Plasma-Kanonen",
            TechId::IndustrieStufe1 => "Industrielle Skalierung",
            TechId::IndustrieStufe2 => "Fabrikautomation",
            TechId::PanzerungStufe1 => "Panzerung I",
            TechId::PanzerungStufe2 => "Panzerung II",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            TechId::AntriebStufe1 => "Flotten unterwegs: -1 Runde",
            TechId::AntriebStufe2 => "Flotten unterwegs: -2 Runden",
            TechId::WaffenStufe1 => "+25% Schaden",
            TechId::WaffenStufe2 => "+50% Schaden",
            TechId::IndustrieStufe1 => "+25% Credits",
            TechId::IndustrieStufe2 => "+50% Credits",
            TechId::PanzerungStufe1 => "+10% Huelle",
            TechId::PanzerungStufe2 => "+20% Huelle",
        }
    }

    pub fn cost(self) -> i64 {
        match self {
            TechId::AntriebStufe1
            | TechId::WaffenStufe1
            | TechId::IndustrieStufe1
            | TechId::PanzerungStufe1 => 40,
            TechId::AntriebStufe2
            | TechId::WaffenStufe2
            | TechId::IndustrieStufe2
            | TechId::PanzerungStufe2 => 90,
        }
    }

    pub fn all() -> Vec<TechId> {
        vec![
            TechId::AntriebStufe1,
            TechId::AntriebStufe2,
            TechId::WaffenStufe1,
            TechId::WaffenStufe2,
            TechId::IndustrieStufe1,
            TechId::IndustrieStufe2,
            TechId::PanzerungStufe1,
            TechId::PanzerungStufe2,
        ]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TechState {
    pub antrieb: u8,
    pub waffen: u8,
    pub industrie: u8,
    pub panzerung: u8,
}

impl TechState {
    pub fn level(&self, category: TechCategory) -> u8 {
        match category {
            TechCategory::Antrieb => self.antrieb,
            TechCategory::Waffen => self.waffen,
            TechCategory::Industrie => self.industrie,
            TechCategory::Panzerung => self.panzerung,
        }
    }

    pub fn set_level(&mut self, category: TechCategory, level: u8) {
        match category {
            TechCategory::Antrieb => self.antrieb = level,
            TechCategory::Waffen => self.waffen = level,
            TechCategory::Industrie => self.industrie = level,
            TechCategory::Panzerung => self.panzerung = level,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_system(id: usize, planet_count: usize) -> StarSystem {
        StarSystem {
            id,
            name: format!("S{}", id),
            nx: 0.0,
            ny: 0.0,
            star_color: StarColor::Gelb,
            planets: (0..planet_count)
                .map(|i| Planet {
                    name: format!("P{}", i),
                    biome: Biome::Terranisch,
                    size: Size::Mittel,
                    wealth: Wealth::Normal,
                })
                .collect(),
            owner: None,
        }
    }

    #[test]
    fn colony_balance_and_income() {
        let mut colony = Colony::new(&test_system(0, 2), Faction::Player);
        assert!(colony.is_balanced());
        assert_eq!(colony.total_alloc(), colony.population);
        let credits = colony.credits_per_turn(0);
        let rp = colony.rp_per_turn();
        assert!(credits > 0);
        assert!(rp > 0);
        // Unbalanciert
        colony.production -= 1;
        assert!(!colony.is_balanced());
    }

    #[test]
    fn colony_build_queue_limits() {
        let mut colony = Colony::new(&test_system(0, 1), Faction::Player);
        assert!(colony.add_to_queue(BuildItem::Building(BuildingKind::Fabrik)));
        // doppeltes Gebäude nicht erlaubt
        assert!(!colony.add_to_queue(BuildItem::Building(BuildingKind::Fabrik)));
        // 5er-Limit
        for _ in 0..10 {
            let _ = colony.add_to_queue(BuildItem::Ship(ShipKind::Scout));
        }
        assert!(colony.queue.len() <= 5);
    }

    #[test]
    fn trade_center_boosts_credits() {
        let mut colony = Colony::new(&test_system(0, 2), Faction::Player);
        let without = colony.credits_per_turn(0);
        colony.buildings.push(BuildingKind::Handelszentrum);
        let with = colony.credits_per_turn(0);
        assert_eq!(with, without + 8);
    }

    #[test]
    fn biome_and_wealth_affect_income() {
        let terran = Colony::new(&test_system(0, 2), Faction::Player);
        let mut vulcan = Colony::new(&test_system(1, 2), Faction::Player);
        vulcan.biome = Biome::Vulkanisch;
        vulcan.wealth = Wealth::Reich;
        // Vulkanisch (+5 BC) + Reichtum (+30%) schlaegt Terranisch.
        assert!(vulcan.credits_per_turn(0) > terran.credits_per_turn(0));
        // Terranisch forscht besser (+1 RP).
        assert_eq!(terran.rp_per_turn(), vulcan.rp_per_turn() + 1);
    }

    #[test]
    fn tech_state_tracks_levels() {
        let mut tech = TechState::default();
        assert_eq!(tech.level(TechCategory::Antrieb), 0);
        tech.set_level(TechCategory::Antrieb, 2);
        assert_eq!(tech.level(TechCategory::Antrieb), 2);
        assert_eq!(tech.level(TechCategory::Waffen), 0);
    }

    #[test]
    fn fleet_transit_and_position() {
        let systems = vec![
            StarSystem {
                id: 0,
                name: "A".to_string(),
                nx: 0.0,
                ny: 0.0,
                star_color: StarColor::Gelb,
                planets: vec![],
                owner: None,
            },
            StarSystem {
                id: 1,
                name: "B".to_string(),
                nx: 1.0,
                ny: 1.0,
                star_color: StarColor::Rot,
                planets: vec![],
                owner: None,
            },
        ];
        let mut fleet = Fleet::docked(1, Faction::Player, 0, vec![Ship::new(ShipKind::Scout)]);
        assert_eq!(fleet.normalized_pos(&systems), Some((0.0, 0.0)));
        fleet.origin_id = 0;
        fleet.target_id = Some(1);
        fleet.system_id = None;
        fleet.turns_left = 1;
        fleet.total_turns = 2;
        let pos = fleet.normalized_pos(&systems).unwrap();
        assert!(pos.0 > 0.0 && pos.0 < 1.0);
        assert!(pos.1 > 0.0 && pos.1 < 1.0);
    }
}
