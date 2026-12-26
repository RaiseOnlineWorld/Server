//! The scenarios: how many zones, who stands where, and what the players do.
//!
//! Every number here is a choice of the measurement, not a rule of the game. Where a number stands
//! for a real client's habit that nobody has counted yet (moves per second, the share of a crowd
//! that walks), it is a guess and `docs/tools/ro-bench.md` says so.

use crate::content::Skill;
use glam::Vec3;
use std::time::Duration;

/// The middle of every simulated zone.
pub const CENTRE: Vec3 = Vec3::new(-100_000.0, 0.0, 0.0);

/// The radius of a crowd: the enter radius of a player's pawn (80 m). In the middle a player has all
/// the others in range, and with 500 of them the cap of 128 visible subjects applies everywhere.
pub const CROWD_RADIUS_CM: f32 = 8_000.0;

/// The distance between two neighbours in the field: 60 m, so a player sees the few around it.
pub const FIELD_SPACING_CM: f32 = 6_000.0;

/// The distance of the two fighters of a pair.
const PAIR_DISTANCE_CM: f32 = 200.0;

/// How far from a player's home its monsters stand: within the reach of its loot and its bolts.
const MONSTER_DISTANCE_CM: f32 = 400.0;

/// The radius of the circle a walking player walks.
pub const WALK_RADIUS_CM: f32 = 300.0;

/// Its speed along the circle, below the client's walking speed.
pub const WALK_CM_PER_S: f32 = 300.0;

/// The angle between two neighbours of a sunflower pattern, in radians: it fills a disc evenly.
const GOLDEN_ANGLE: f32 = 2.399_963;

/// The NPCs of a town: the 47 `InitNpcClinet` replies of one official Dorion join
/// (`docs/phase-1/blockers.md`).
const TOWN_NPCS: usize = 47;

/// The most spawned bodies of one instance (`npc.max_per_instance`, `config/production.toml`).
pub const MOST_MONSTERS: usize = 2_000;

/// The monsters of each player in a field: with 500 players the most an instance is meant to hold.
const MONSTERS_PER_PLAYER: usize = 4;

/// What kind of place a zone is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Everybody within one crowd, one nation, shops around.
    Town,
    /// Everybody apart, monsters between them.
    Field,
    /// Two nations in one crowd, in pairs of enemies.
    War,
}

/// What the players of a zone do once they are in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Behaviour {
    /// Every how-many-th player stands still: 0 nobody, 1 everybody, 2 every second one.
    pub standing_every: usize,
    /// Basic attacks at the client's swing interval.
    pub attacks: bool,
    /// The single-target spell cast whenever its cooldown allows.
    pub bolt: Option<Skill>,
    /// The area skill whenever its cooldown allows.
    pub sweeps: bool,
    /// Opens the boxes it owns and takes what is in them.
    pub loots: bool,
}

/// One zone of a scenario.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZonePlan {
    /// Its name in the report.
    pub name: &'static str,
    /// What it is.
    pub place: Place,
    /// Placed NPCs.
    pub level_npcs: usize,
    /// Spawned monsters per player.
    pub monsters_per_player: usize,
    /// What its players do.
    pub behaviour: Behaviour,
}

impl ZonePlan {
    /// The spawned monsters of the zone with `players` players. Fewer players get fewer monsters: a
    /// handful among 2,000 would only die.
    pub fn monsters(&self, players: usize) -> usize {
        players
            .saturating_mul(self.monsters_per_player)
            .min(MOST_MONSTERS)
    }
}

/// When the players enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// All before the measurement begins.
    Before,
    /// All during the measurement, evenly over this time.
    Within(Duration),
}

/// A scenario of simulated players.
#[derive(Debug, Clone, PartialEq)]
pub struct Scenario {
    /// Its name on the command line and in the report.
    pub name: &'static str,
    /// Its zones; each is an instance of its own with the asked number of players.
    pub zones: Vec<ZonePlan>,
    /// When the players enter.
    pub arrival: Arrival,
}

const STANDING: Behaviour = Behaviour {
    standing_every: 1,
    attacks: false,
    bolt: None,
    sweeps: false,
    loots: false,
};

const TOWN: ZonePlan = ZonePlan {
    name: "town",
    place: Place::Town,
    level_npcs: TOWN_NPCS,
    monsters_per_player: 0,
    behaviour: Behaviour {
        // Guessed: half of a town walks, half stands at the shops.
        standing_every: 2,
        ..STANDING
    },
};

const FIELD: ZonePlan = ZonePlan {
    name: "field",
    place: Place::Field,
    level_npcs: 0,
    monsters_per_player: MONSTERS_PER_PLAYER,
    behaviour: Behaviour {
        standing_every: 0,
        attacks: true,
        bolt: Some(Skill::StrongBolt),
        sweeps: false,
        loots: true,
    },
};

const WAR: ZonePlan = ZonePlan {
    name: "war",
    place: Place::War,
    level_npcs: 0,
    monsters_per_player: 0,
    behaviour: Behaviour {
        standing_every: 0,
        attacks: true,
        bolt: Some(Skill::Bolt),
        sweeps: true,
        loots: false,
    },
};

/// The names of the scenarios of simulated players, in the order of the documentation.
pub const NAMES: [&str; 6] = ["idle", "spread", "crowd", "combat", "join_storm", "mixed"];

impl Scenario {
    /// The scenario of `name`; `None` for an unknown name.
    pub fn named(name: &str) -> Option<Self> {
        let (name, zones, arrival) = match name {
            "idle" => (
                "idle",
                vec![ZonePlan {
                    monsters_per_player: 0,
                    behaviour: STANDING,
                    ..FIELD
                }],
                Arrival::Before,
            ),
            "spread" => ("spread", vec![FIELD], Arrival::Before),
            "crowd" => ("crowd", vec![TOWN], Arrival::Before),
            "combat" => ("combat", vec![WAR], Arrival::Before),
            "join_storm" => (
                "join_storm",
                vec![TOWN],
                Arrival::Within(Duration::from_secs(10)),
            ),
            "mixed" => ("mixed", vec![TOWN, FIELD, WAR], Arrival::Before),
            _ => return None,
        };
        Some(Self {
            name,
            zones,
            arrival,
        })
    }
}

/// `n` as a coordinate; a player or monster number is far below 2^24.
#[allow(
    clippy::cast_precision_loss,
    reason = "a player or monster number is far below 2^24, exact in f32"
)]
fn coordinate(n: usize) -> f32 {
    n as f32
}

/// The `n`-th of `count` places that fill a disc of `radius_cm` around [`CENTRE`] evenly.
fn in_disc(n: usize, count: usize, radius_cm: f32) -> Vec3 {
    let share = (coordinate(n) + 0.5) / coordinate(count.max(1));
    let angle = coordinate(n) * GOLDEN_ANGLE;
    let radius = radius_cm * share.sqrt();
    CENTRE + Vec3::new(radius * angle.cos(), radius * angle.sin(), 0.0)
}

/// The `n`-th of `count` places of a square grid with `spacing_cm` between neighbours.
fn on_grid(n: usize, count: usize, spacing_cm: f32) -> Vec3 {
    let side = count.max(1).isqrt().max(1);
    // One more column when the count is no square.
    let side = if side.saturating_mul(side) < count {
        side.saturating_add(1)
    } else {
        side
    };
    let (row, column) = (n / side, n % side);
    CENTRE + Vec3::new(coordinate(column), coordinate(row), 0.0) * spacing_cm
}

/// The home of player `n` of `players`: the middle of the circle it walks.
pub fn player_home(plan: &ZonePlan, n: usize, players: usize) -> Vec3 {
    match plan.place {
        Place::Town => in_disc(n, players, CROWD_RADIUS_CM),
        Place::Field => on_grid(n, players, FIELD_SPACING_CM),
        Place::War => {
            let pair = in_disc(n / 2, players.div_ceil(2), CROWD_RADIUS_CM);
            if n.is_multiple_of(2) {
                pair
            } else {
                pair + Vec3::X * PAIR_DISTANCE_CM
            }
        }
    }
}

/// Where monster `n` of the zone stands: the monsters are dealt out to the players in turn, each
/// player's in a circle around its home.
pub fn monster_home(plan: &ZonePlan, n: usize, players: usize) -> Vec3 {
    let players = players.max(1);
    let (owner, turn) = (n % players, n / players);
    let around = plan.monsters(players).div_ceil(players);
    let angle = std::f32::consts::TAU * coordinate(turn) / coordinate(around.max(1));
    player_home(plan, owner, players)
        + Vec3::new(angle.cos(), angle.sin(), 0.0) * MONSTER_DISTANCE_CM
}

/// Where the placed NPC `n` of `count` stands: among the crowd.
pub fn level_npc_position(n: usize, count: usize) -> Vec3 {
    in_disc(n, count, CROWD_RADIUS_CM) + Vec3::Y * PAIR_DISTANCE_CM
}

/// Where a player with `home` that walks since `walking` is on its circle. Everybody walks in step, so
/// the two of a pair keep their distance.
pub fn walk(home: Vec3, walking: Duration) -> Vec3 {
    let angle = (walking.as_secs_f32() * WALK_CM_PER_S / WALK_RADIUS_CM) % std::f32::consts::TAU;
    home + Vec3::new(angle.cos(), angle.sin(), 0.0) * WALK_RADIUS_CM
}

/// How often the players act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rates {
    /// Movement states a walking client sends per second.
    pub moves_per_s: u32,
}

impl Rates {
    /// Guessed: the update frequency of the pawn (5 Hz, relevancy facts). A real client's peak rate is
    /// not counted yet (Phase 8 Task 4 counts it in our own logs).
    pub const DEFAULT: Self = Self { moves_per_s: 5 };

    /// The time between two movement states.
    pub fn move_interval(self) -> Duration {
        Duration::from_secs(1) / self.moves_per_s.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(place: Place) -> ZonePlan {
        match place {
            Place::Town => TOWN,
            Place::Field => FIELD,
            Place::War => WAR,
        }
    }

    #[test]
    fn every_name_is_a_scenario_and_nothing_else_is() {
        for name in NAMES {
            assert_eq!(Scenario::named(name).map(|s| s.name), Some(name));
        }
        assert_eq!(Scenario::named("save_storm"), None);
        assert_eq!(Scenario::named(""), None);
    }

    #[test]
    fn a_crowd_stands_within_its_radius_and_a_field_does_not() {
        for place in [Place::Town, Place::War] {
            for n in 0..500 {
                let away = player_home(&plan(place), n, 500).distance(CENTRE);
                assert!(away <= CROWD_RADIUS_CM + PAIR_DISTANCE_CM, "{place:?} {n}");
            }
        }
        // 500 players on a grid of 23 columns: the last stands in row 21, column 16.
        let last = player_home(&plan(Place::Field), 499, 500) - CENTRE;
        assert_eq!(last, Vec3::new(96_000.0, 126_000.0, 0.0));
    }

    #[test]
    fn two_neighbours_of_the_field_stand_one_spacing_apart() {
        let field = plan(Place::Field);
        let distance = player_home(&field, 0, 4).distance(player_home(&field, 1, 4));
        assert_eq!(distance, FIELD_SPACING_CM);
    }

    #[test]
    fn a_pair_keeps_its_distance_while_it_walks() {
        let war = plan(Place::War);
        let (a, b) = (player_home(&war, 6, 500), player_home(&war, 7, 500));
        assert_eq!(b - a, Vec3::X * PAIR_DISTANCE_CM);
        // A quarter of the circle: one radian per second.
        let quarter = Duration::from_secs_f32(std::f32::consts::FRAC_PI_2);
        assert_eq!(walk(b, quarter).y, walk(a, quarter).y);
        assert!((walk(a, quarter) - a).x.abs() < 0.1);
    }

    #[test]
    fn each_player_of_a_field_gets_the_same_number_of_monsters() {
        let field = plan(Place::Field);
        let near = |player: usize| {
            let home = player_home(&field, player, 500);
            (0..field.monsters(500))
                .filter(|&m| {
                    monster_home(&field, m, 500).distance(home) < MONSTER_DISTANCE_CM + 1.0
                })
                .count()
        };
        assert_eq!(field.monsters(500), 2_000);
        assert_eq!(field.monsters(600), 2_000);
        assert_eq!(near(0), 4);
        assert_eq!(near(250), 4);
        assert_eq!(near(499), 4);
    }

    #[test]
    fn five_moves_a_second_are_200_ms_apart() {
        assert_eq!(Rates::DEFAULT.move_interval(), Duration::from_millis(200));
        assert_eq!(
            Rates { moves_per_s: 0 }.move_interval(),
            Duration::from_secs(1)
        );
    }
}
