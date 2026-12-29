//! The world of the tests: Task 24's hand-ticked instance (`../combat/world.rs`) with the skills of
//! [`crate::rows`], their items, the level row 82 of the observed death, a passive AI profile for the
//! monster (it fights back when hit) and a Paladin of level 82 of Karus 3 m east of the monster.

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    AggroTrigger, AiProfile, BehaviorSpeeds, DamageReaction, EnumBehaviorType, EnumIdleType,
    EnumScanType, GiveUp, GroupSetting, ItemDef, Nation, PlayerClass, RawAiDelay, RawAiSpeed,
    TagTrigerGroup, Wander,
};
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::player::SkillShortcut;
use ro_game::unit::{Faction, PlayerId, Unit, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, ReplicationType};
use ro_protocol::tcp::SkillCast;
use ro_util::{Clock, Exp, ItemId, ItemSerial};

use crate::rows::{self, Skill};
use crate::world::{self, World};

/// The character id of the caster.
pub const CASTER: i64 = 7;
/// The monster's maximum HP.
pub const MONSTER_HP: i32 = 50_000;
/// `MaxExp[82]` of `content.level_exp` (`LEVEL_UP`, verified K68).
pub const MAX_EXP_82: i64 = 5_532_899_200;

/// The items the skills of [`crate::rows`] use.
const ITEMS: [i32; 7] = [
    rows::DISPEL_ITEM_USE,
    rows::RESURRECTION_SCROLL_USE,
    rows::RESURRECTION_CUBE,
    rows::SLEEPING_POTION_USE,
    rows::STEALTH_POTION_USE,
    rows::SWAP_ITEM_USE,
    rows::FRIEND_TELEPORT_USE,
];

/// A countable item row.
pub(crate) fn stackable(id: i32) -> ItemDef {
    crate::item_rows::def(id, |d| {
        d.item.countable = 1;
        d.item.kind = 0;
    })
}

/// A monster that does not aggro and fights back when hit, with the Beast's distances and speeds
/// (`npcst` §1.3): gives up beyond 5000, melee 500, idle 300 / melee 700 cm/s.
pub fn fighter() -> AiProfile {
    AiProfile {
        row_name: "40021".to_owned(),
        initial_behavior: EnumBehaviorType::Idle,
        aggro: None,
        on_damage: DamageReaction::Attack,
        give_up: Some(GiveUp {
            distance_cm: 5000.0,
            to: EnumBehaviorType::Idle,
        }),
        ranged_switch: None,
        ranged_give_up: None,
        melee_distance_cm: 500.0,
        ranged_distance_cm: 1000.0,
        flee_distance_cm: 1000.0,
        speeds: BehaviorSpeeds {
            idle: Some(RawAiSpeed(300.0)),
            attack_melee: Some(RawAiSpeed(700.0)),
            attack_ranged: Some(RawAiSpeed(600.0)),
            flee: Some(RawAiSpeed(600.0)),
            ..BehaviorSpeeds::default()
        },
        leash_cm: Some(7000),
        wander: Wander {
            kind: EnumIdleType::Stationary,
            radius_cm: 1500.0,
            delay: RawAiDelay(5.0),
        },
        group: GroupSetting {
            kind: TagTrigerGroup::NoGroup,
            radius_cm: 2000.0,
        },
        consideration_radius_cm: 3500.0,
        attack_requires_line_of_sight: false,
        skill_wait: None,
        turns: Vec::new(),
        casts: Vec::new(),
        // The Beast's two attack montages (`docs/phase-3/npc-attack-montage-count.jsonl`).
        melee_attack_montage_count: 2,
    }
}

/// [`fighter`] that also aggroes on enemy players within 500 cm.
pub fn aggressive() -> AiProfile {
    AiProfile {
        aggro: Some(AggroTrigger {
            distance_cm: 500.0,
            actor_tag: "Player".to_owned(),
            scan_type: EnumScanType::Dusman,
            line_of_sight: false,
            to: EnumBehaviorType::AttackMelee,
        }),
        ..fighter()
    }
}

/// The content of [`Types::new`] with `skills` (K371's reload test builds it twice).
pub(crate) fn content_of(skills: Vec<Skill>) -> ContentBuilder {
    let mut builder: ContentBuilder = world::content(MONSTER_HP).level(82, Exp(MAX_EXP_82));
    for item in ITEMS {
        builder = builder.item_def(stackable(item));
    }
    for (base, rows) in skills {
        builder = builder.magic_def(base, rows);
    }
    builder
}

/// The caster's world.
pub struct Types {
    /// The instance.
    pub w: World,
    /// The caster.
    pub p: PlayerId,
}

impl Types {
    /// The world of `skills` with the monster's profile `profile` (none: it stands).
    pub fn new(skills: Vec<Skill>, profile: Option<AiProfile>) -> Self {
        Self::with_content(skills, profile, |builder| builder)
    }

    /// [`Self::new`] on content that `more` completes.
    pub fn with_content(
        skills: Vec<Skill>,
        profile: Option<AiProfile>,
        more: impl FnOnce(ContentBuilder) -> ContentBuilder,
    ) -> Self {
        let ids: Vec<i32> = skills.iter().map(|s| s.0.magic_id.0).collect();
        let mut builder = content_of(skills);
        if let Some(profile) = profile {
            // A profile goes by its template id only when its row name is that id
            // (`AiProfileTable::new`).
            let profile = AiProfile {
                row_name: world::MONSTER.0.to_string(),
                ..profile
            };
            builder = builder.ai_profile(world::MONSTER, profile);
        }
        let mut w = World::new(more(builder), 1);
        let p = w.add_player(CASTER, 300.0);
        let mut t = Self { w, p };
        t.dress(p, PlayerClass::Paladin);
        t.player_mut(p).skill_bar = ids
            .iter()
            .zip(0_u8..)
            .map(|(&skill, slot)| SkillShortcut {
                column: 0,
                slot,
                fill: [0, 0],
                skill,
            })
            .collect();
        t
    }

    /// Makes `id` a Karus `class` of level 82 with points in every category, full HP and MP.
    pub fn dress(&mut self, id: PlayerId, class: PlayerClass) {
        let player = self.player_mut(id);
        player.class = class;
        player.nation = Nation::Karus;
        player.unit.faction = Faction(Nation::Karus);
        player.level = 82;
        player.exp = Exp(4_133_322_085);
        player.skill_points = [0, 0, 0, 0, 0, 80, 80, 80, 80, 0, 0];
        player.unit.max_health = 4154;
        player.unit.health = 4154;
        player.unit.max_mana = 3336;
        player.unit.mana = 3336;
        player.derived.total_hit = 1332;
    }

    /// Gives the caster the class of the skill page `page` (`page / 10`).
    pub fn as_class_of(&mut self, page: i32) {
        let class = PlayerClass::try_from(u8::try_from(page / 10).unwrap()).unwrap();
        self.player_mut(self.p).class = class;
    }

    /// A second Karus player `c` at `east_cm` east of the monster, of level 82.
    pub fn friend(&mut self, c: i64, east_cm: f32) -> PlayerId {
        let id = self.w.add_player(c, east_cm);
        self.dress(id, PlayerClass::Paladin);
        id
    }

    /// World tells the instance that `members` are one party (77), the first its leader (Phase 6 Task 7b);
    /// the instance knows it after one tick.
    pub fn party(&mut self, members: &[PlayerId]) {
        use ro_game::party::{
            PartyCause, PartyId, PartyInput, PartyMember, PartyUpdate, PartyView,
        };
        let members: Vec<PartyMember> = members
            .iter()
            .map(|id| PartyMember::of(self.player(*id)).unwrap())
            .collect();
        let who = members.last().unwrap().character;
        let view = PartyView {
            id: PartyId(77),
            leader: members[0].character,
            members,
            version: 1,
        };
        let update = PartyUpdate::Changed {
            view,
            cause: PartyCause::Joined,
            who,
        };
        self.w
            .inbound
            .try_send(ro_game::instance::InstanceInput::Party(PartyInput::Update(
                update,
            )))
            .unwrap();
        self.w.step();
    }

    /// A player `c` of El Morad (the other nation) at `east_cm` east of the monster.
    pub fn enemy(&mut self, c: i64, east_cm: f32) -> PlayerId {
        let id = self.friend(c, east_cm);
        let player = self.player_mut(id);
        player.nation = Nation::Elmorad;
        player.unit.faction = Faction(Nation::Elmorad);
        id
    }

    /// The player `id`, mutable (between ticks: test set-up).
    pub fn player_mut(&mut self, id: PlayerId) -> &mut ro_game::player::Player {
        self.w.instance.player_mut(id).unwrap()
    }

    /// The player `id`.
    pub fn player(&self, id: PlayerId) -> &ro_game::player::Player {
        &self.w.instance.player(id).unwrap().player
    }

    /// The unit of `unit`.
    pub fn unit(&self, unit: UnitRef) -> &Unit {
        self.w.unit(unit)
    }

    /// The caster's unit.
    pub fn me(&self) -> &Unit {
        self.unit(UnitRef::Player(self.p))
    }

    /// The monster's unit reference.
    pub fn monster(&self) -> UnitRef {
        UnitRef::Npc(self.w.npc)
    }

    /// The clock now.
    pub fn now(&self) -> Instant {
        self.w.clock.now()
    }

    /// Places `amount` pieces of `item` in the caster's inventory slot `index`.
    pub fn give(&mut self, index: u16, item: i32, amount: u32) {
        let at = SlotRef::new(Container::Inventory, index).unwrap();
        let serial = i64::from(index) + 1000;
        self.player_mut(self.p)
            .inventory
            .place(
                at,
                ItemInstance::plain(ItemSerial(serial), ItemId(item), amount, 0),
                true,
            )
            .unwrap();
    }

    /// The pieces of `item` the caster holds.
    pub fn count(&self, item: i32) -> u32 {
        self.player(self.p)
            .inventory
            .iter(Container::Inventory)
            .filter(|(_, i)| i.item == ItemId(item))
            .map(|(_, i)| i.amount)
            .sum()
    }

    /// The effects the caster's c2s 0x19 `cast` proposes now (compute, read-only).
    pub fn judge(&self, cast: &SkillCast) -> Vec<Effect> {
        let placed = self.w.instance.player(self.p).unwrap();
        ro_game::magic::on_cast(&self.w.instance.view(), self.p, placed, cast, self.now())
    }

    /// Sends the caster's `cast` and runs one tick.
    pub fn send(&mut self, cast: SkillCast) {
        self.w.send(CASTER, TcpMessage::SkillCast(cast));
        self.w.step();
    }

    /// Lands `skill` (instant) on the caster itself.
    pub fn cast_self(&mut self, skill: i32) {
        self.send(on_self(CASTING, skill));
    }

    /// Lands `skill` (instant) on the monster.
    pub fn cast_monster(&mut self, skill: i32) {
        let actor = self.w.monster_actor();
        self.send(targeted(CASTING, skill, actor, ReplicationType::AiRep));
    }

    /// Opens the cast-bar skill `cast` (phase 1), waits `bar` and lands it (phase 3).
    pub fn cast_bar(&mut self, cast: SkillCast, bar: Duration) {
        self.send(cast.clone());
        self.w.run(bar);
        let mut landing = cast;
        landing.phase = EFFECTING;
        self.send(landing);
    }
}

/// c2s 0x19 of `skill` at the actor `target` of `registry` (mode 1) in `phase`.
pub fn targeted(
    phase: MagicOpcodeBluePrint,
    skill: i32,
    target: u64,
    registry: ReplicationType,
) -> SkillCast {
    SkillCast {
        phase,
        cast_mode: MagicSendType::Target,
        skill_id: u32::try_from(skill).unwrap(),
        target_actor_id: Some(target),
        target_registry: Some(registry),
        target_location_x: Some(0.0),
        target_location_y: Some(0.0),
        target_location_z: Some(0.0),
        target_pos_x: None,
        target_pos_y: None,
        target_pos_z: None,
    }
}

/// c2s 0x19 of `skill` at the point `at` (mode 2; the zero point is a self cast) in `phase`.
pub fn at_point(phase: MagicOpcodeBluePrint, skill: i32, at: Vec3) -> SkillCast {
    SkillCast {
        phase,
        cast_mode: MagicSendType::TargetLocation,
        skill_id: u32::try_from(skill).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(f64::from(at.x)),
        target_pos_y: Some(f64::from(at.y)),
        target_pos_z: Some(f64::from(at.z)),
    }
}

/// A self cast (mode 2 with the zero point) in `phase`.
pub fn on_self(phase: MagicOpcodeBluePrint, skill: i32) -> SkillCast {
    at_point(phase, skill, Vec3::ZERO)
}

/// Phase 1.
pub const CASTING: MagicOpcodeBluePrint = MagicOpcodeBluePrint::MagicCasting;
/// Phase 3.
pub const EFFECTING: MagicOpcodeBluePrint = MagicOpcodeBluePrint::MagicEffecting;

/// `effects` with the effects of every landing in place of the landing, in order.
pub fn flatten(effects: &[Effect]) -> Vec<Effect> {
    let mut out = Vec::new();
    for e in effects {
        match e {
            Effect::CastLanding(landing) => out.extend(flatten(&landing.effects)),
            other => out.push(other.clone()),
        }
    }
    out
}

/// The refusal of the s2c 0x20 among `effects` (including those inside a landing).
pub fn result_of(effects: &[Effect]) -> Option<Option<ro_protocol::enums::SkillFailedType>> {
    flatten(effects).into_iter().find_map(|e| match e {
        Effect::CastResult { refusal, .. } => Some(refusal),
        _ => None,
    })
}

/// Whether `effects` hold a landing.
pub fn lands(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::CastLanding(_)))
}

/// A `tracing` writer that keeps every line (the instance logs on the test's thread).
#[derive(Clone, Default)]
pub struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    /// Everything written so far.
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Captures the log lines of the test's thread until the guard drops.
pub fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}
