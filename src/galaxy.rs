//! Galaxie-Generierung und -Analyse.
//!
//! Erzeugt 12–15 Sternensysteme mit zufälligen Namen, Positionen,
//! Sternfarben und 1–3 Planeten pro System. Zudem werden Hyperraum-
//! Verbindungen zu den nächsten Nachbarn berechnet.

use crate::models::*;
use crate::rng::random_range;

const STAR_PREFIXES: &[&str] = &[
    "Al", "Be", "Ce", "Da", "Er", "Fa", "Ga", "He", "Io", "Ka", "La", "Me", "Ni", "Or", "Pa",
    "Qu", "Ri", "Sa", "Ta", "Ur", "Va", "Wa", "Xi", "Ya", "Ze",
];

const STAR_SUFFIXES: &[&str] = &[
    "on", "ara", "is", "ex", "os", "ar", "ix", "eth", "ion", "eus", "ath", "aris",
];

const PLANET_LETTERS: &[&str] = &[
    "Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Theta", "Iota", "Kappa", "Lambda",
    "Mu", "Nu", "Xi", "Omicron", "Pi", "Rho", "Sigma", "Tau", "Upsilon", "Phi", "Chi", "Psi",
    "Omega",
];

fn pick<T: Clone>(items: &[T]) -> T {
    items[random_range(0..items.len())].clone()
}

fn random_star_color() -> StarColor {
    match random_range(0..100) {
        0..=44 => StarColor::Gelb,
        45..=64 => StarColor::Rot,
        65..=84 => StarColor::Weiss,
        _ => StarColor::Blau,
    }
}

fn random_biome() -> Biome {
    pick(&[Biome::Terranisch, Biome::Ozean, Biome::Wueste, Biome::Vulkanisch])
}

fn random_size() -> Size {
    match random_range(0..100) {
        0..=34 => Size::Klein,
        35..=79 => Size::Mittel,
        _ => Size::Gross,
    }
}

fn random_wealth() -> Wealth {
    match random_range(0..100) {
        0..=34 => Wealth::Arm,
        35..=79 => Wealth::Normal,
        _ => Wealth::Reich,
    }
}

fn random_planet_name() -> String {
    let letter = pick(PLANET_LETTERS);
    if random_range(0..100) < 40 {
        format!("{} {}", letter, random_range(1..=9))
    } else {
        letter.to_string()
    }
}

fn distance_normalized(a: &StarSystem, b: &StarSystem) -> f32 {
    let dx = a.nx - b.nx;
    let dy = a.ny - b.ny;
    (dx * dx + dy * dy).sqrt()
}

pub struct Galaxy {
    pub systems: Vec<StarSystem>,
    /// Ungerichtete Verbindungen (a < b) zwischen nahen Systemen.
    pub connections: Vec<(usize, usize)>,
}

impl Galaxy {
    pub fn generate() -> Self {
        let count = random_range(16..=20);
        let mut systems: Vec<StarSystem> = Vec::new();
        let mut used_names = std::collections::HashSet::new();

        for id in 0..count {
            // Position mit Mindestabstand zurueckweisen (max. 400 Versuche).
            let mut attempts = 0;
            let (nx, ny);
            loop {
                let nx_ = random_range(0.06..0.94);
                let ny_ = random_range(0.08..0.92);
                let too_close = systems.iter().any(|s| {
                    let dx = s.nx - nx_;
                    let dy = s.ny - ny_;
                    (dx * dx + dy * dy).sqrt() < 0.17
                });
                if !too_close || attempts >= 400 {
                    nx = nx_;
                    ny = ny_;
                    break;
                }
                attempts += 1;
            }

            let name = loop {
                let candidate = format!("{}{}", pick(STAR_PREFIXES), pick(STAR_SUFFIXES));
                if used_names.insert(candidate.clone()) {
                    break candidate;
                }
            };

            let planet_count = random_range(1..=3);
            let mut planets = Vec::new();
            for _ in 0..planet_count {
                planets.push(Planet {
                    name: random_planet_name(),
                    biome: random_biome(),
                    size: random_size(),
                    wealth: random_wealth(),
                });
            }

            systems.push(StarSystem {
                id,
                name,
                nx,
                ny,
                star_color: random_star_color(),
                planets,
                owner: None,
            });
        }

        // Eigentum: Spieler startet im System mit den meisten Planeten,
        // die KI im fernsten System.
        let player_start = systems
            .iter()
            .max_by_key(|s| s.planets.len())
            .map(|s| s.id)
            .unwrap_or(0);
        let ai_start = systems
            .iter()
            .filter(|s| s.id != player_start)
            .max_by(|a, b| {
                distance_normalized(a, &systems[player_start])
                    .partial_cmp(&distance_normalized(b, &systems[player_start]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|s| s.id)
            .unwrap_or(player_start);

        // Zweite KI-Fraktion: System, das von Spieler UND erster KI am
        // weitesten entfernt liegt (maximale Distanz zum naechsten
        // Fraktions-Startplatz).
        let ai2_start = systems
            .iter()
            .filter(|s| s.id != player_start && s.id != ai_start)
            .max_by(|a, b| {
                let da = distance_normalized(a, &systems[player_start])
                    .min(distance_normalized(a, &systems[ai_start]));
                let db = distance_normalized(b, &systems[player_start])
                    .min(distance_normalized(b, &systems[ai_start]));
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|s| s.id)
            .unwrap_or(player_start);

        // Dritte KI-Fraktion: maximaler Abstand zu allen drei Startplaetzen.
        let ai3_start = systems
            .iter()
            .filter(|s| {
                s.id != player_start && s.id != ai_start && s.id != ai2_start
            })
            .max_by(|a, b| {
                let da = distance_normalized(a, &systems[player_start])
                    .min(distance_normalized(a, &systems[ai_start]))
                    .min(distance_normalized(a, &systems[ai2_start]));
                let db = distance_normalized(b, &systems[player_start])
                    .min(distance_normalized(b, &systems[ai_start]))
                    .min(distance_normalized(b, &systems[ai2_start]));
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|s| s.id)
            .unwrap_or(player_start);

        systems[player_start].owner = Some(Faction::Player);
        systems[ai_start].owner = Some(Faction::Ai);
        systems[ai2_start].owner = Some(Faction::Ai2);
        systems[ai3_start].owner = Some(Faction::Ai3);

        // Verbindungen: 2 naechste Nachbarn pro System, dedupliziert.
        let mut connection_set = std::collections::HashSet::new();
        for system in &systems {
            let mut others: Vec<(usize, f32)> = systems
                .iter()
                .filter(|s| s.id != system.id)
                .map(|s| (s.id, distance_normalized(system, s)))
                .collect();
            others.sort_by(|a, b| {
                a.1.partial_cmp(&b.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for (other_id, _) in others.into_iter().take(2) {
                let a = system.id.min(other_id);
                let b = system.id.max(other_id);
                connection_set.insert((a, b));
            }
        }
        let mut connections: Vec<(usize, usize)> = connection_set.into_iter().collect();
        connections.sort();

        Galaxy { systems, connections }
    }

    pub fn distance(&self, a: usize, b: usize) -> f32 {
        match (self.systems.get(a), self.systems.get(b)) {
            (Some(sa), Some(sb)) => distance_normalized(sa, sb),
            _ => 0.0,
        }
    }

    pub fn player_start(&self) -> usize {
        self.systems
            .iter()
            .find(|s| s.owner == Some(Faction::Player))
            .map(|s| s.id)
            .unwrap_or(0)
    }

    pub fn ai_start(&self) -> usize {
        self.systems
            .iter()
            .find(|s| s.owner == Some(Faction::Ai))
            .map(|s| s.id)
            .unwrap_or(0)
    }

    pub fn ai2_start(&self) -> usize {
        self.systems
            .iter()
            .find(|s| s.owner == Some(Faction::Ai2))
            .map(|s| s.id)
            .unwrap_or(0)
    }

    pub fn ai3_start(&self) -> usize {
        self.systems
            .iter()
            .find(|s| s.owner == Some(Faction::Ai3))
            .map(|s| s.id)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn galaxy_generation_is_valid() {
        let g = Galaxy::generate();
        assert!(g.systems.len() >= 16 && g.systems.len() <= 20);
        // eindeutige Namen
        let mut names: Vec<&str> = g.systems.iter().map(|s| s.name.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), g.systems.len());
        // Verbindungen referenzieren gültige Systeme
        for (a, b) in &g.connections {
            assert!(*a < g.systems.len() && *b < g.systems.len());
            assert_ne!(a, b);
        }
        // Startsysteme existieren, sind verschieden und gehoeren drei
        // Fraktionen.
        let ps = g.player_start();
        let ai = g.ai_start();
        let ai2 = g.ai2_start();
        let ai3 = g.ai3_start();
        assert!(ps < g.systems.len() && ai < g.systems.len());
        assert_ne!(ps, ai);
        assert_ne!(ai, ai2);
        assert_ne!(ps, ai2);
        assert_ne!(ai, ai3);
        assert_ne!(ai2, ai3);
        assert_ne!(ps, ai3);
        // Alle Nicht-Startsysteme sind neutral (owner: None)
        assert!(g.systems.iter().any(|s| s.owner.is_none()));
        assert_eq!(
            g.systems
                .iter()
                .filter(|s| s.owner.is_some())
                .count(),
            4
        );
        // Jedes System hat 1-3 Planeten
        for s in &g.systems {
            assert!(s.planets.len() >= 1 && s.planets.len() <= 3);
        }
    }

    #[test]
    fn distance_is_symmetric_and_non_negative() {
        let g = Galaxy::generate();
        for (a, b) in &g.connections {
            assert!((g.distance(*a, *b) - g.distance(*b, *a)).abs() < 1e-6);
            assert!(g.distance(*a, *b) >= 0.0);
        }
    }
}
