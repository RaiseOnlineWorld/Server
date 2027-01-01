//! What a spawned NPC writes about itself on zone TCP (plan Phase 3 Task 20; R-PROTO-6): its entry
//! of s2c 0x03/0x05 `actor_spawn_full_list`, the Phase 1 record, extended for monsters (K121 U-2: no
//! new record, no new matrix row).
//!
//! **The monster entry** (`docs/phase-3/blockers.md` R3-05; the catalog's `CharacterFullStruct`
//! with its short body; the facts `tcp.actor.monster_*`): selector
//! `tcp.actor.monster_list_selector` (the client's actor kind of NPCs and monsters), the actor id,
//! the maximum HP and the HP, the mana and the maximum mana (equal: a monster's mana is not spent on
//! the wire), the nation `tcp.actor.monster_nation` (a guard tower's own nation, Phase 11 BATCH21-M), unit type
//! `UnitMonster`, then the short body:
//! the name, the level, the box drop type (the body's own, rolled at its spawn, Task 30), the AI HP
//! turn `tcp.actor.monster_ai_hp_turn`, the
//! maximum HP and the HP restated, the clan id `tcp.actor.monster_clan_id` (none), and the name
//! tail `tcp.actor.monster_list_tail_kind` with an empty name. The 734 monster entries of the walked
//! official captures all have this form.
//!
//! The name is the stat row's `name` where it has one (K420: the guard tower 100000 is `Tower` in the official
//! entries, `Oracle` in the client's template), else the template's (`npc_template.name`, the client's
//! `MonsterStructe` name: the captured entries' names), the level the stat row's, the box drop type and the vitals the NPC's own (0
//! while the runtime flag of the roll is off, as `tcp.actor.monster_box_drop_type_unset` and all 734
//! captured entries).
//!
//! **When.** The entry answers the client's c2s 0x03/0x05 only: every 0x03/0x05 list of the walked
//! captures answers a request (879 requests, 879 lists), so the server never pushes the entry when
//! the monster enters a view (`zone::tcp_session::actor_list`).
//!
//! **The montage of a swing** (s2c 0x26 `ai_play_montage`, G-P3-70;
//! `docs/phase-3/task-g-p3-70-montage.md`, 352 official frames): the 16-byte form without a skill
//! location, the actor id, the realm `tcp.ai_play_montage.actor_realm_monster`, the montage type of
//! the animation and its index ([`Npc::animation_record`]). A basic swing draws its index uniformly
//! below its type's melee montage count with the body's own montage stream
//! ([`Npc::draw_basic_attack_variant`]): the count is the length of the type's AttackMelee montage
//! list in MonsterInfoDb (`ro_content::AiProfile::melee_attack_montage_count`), and every type with
//! more than one montage sets `RandomAnim` (`docs/phase-3/npc-attack-montage-count.md`). A type
//! without a melee montage plays none.

use ro_content::{NpcStat, NpcTemplate};
use ro_protocol::enums::{Nation, UnitType};
use ro_protocol::tcp::{
    ActorSpawnFullListEntries, ActorSpawnFullListEntriesCharacter,
    ActorSpawnFullListEntriesCharacterShortBody, AiPlayMontage,
};
use ro_protocol::text::AnsiString;
use ro_protocol::{TcpMessage, facts};

use super::NpcAnimationKind;
use super::arena::Npc;
use crate::random_stream::FRandomStream;

/// A non-negative `i64` fact as `u8`; out of range fails the build.
pub(crate) const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// An `i64` fact in the `i32` range as `i32`; out of range fails the build.
const fn fact_i32(value: i64) -> i32 {
    assert!(
        value >= i32::MIN as i64 && value <= i32::MAX as i64,
        "fact out of i32 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked by the assert above"
    )]
    let v = value as i32;
    v
}

/// Entry selector of a monster (`tcp.actor.monster_list_selector`).
pub const MONSTER_LIST_SELECTOR: u8 = fact_u8(facts::TCP_ACTOR_MONSTER_LIST_SELECTOR);
/// Entry tail kind of a monster: the name tail (`tcp.actor.monster_list_tail_kind`).
pub(crate) const MONSTER_LIST_TAIL_KIND: u8 = fact_u8(facts::TCP_ACTOR_MONSTER_LIST_TAIL_KIND);
/// Nation of a monster entry (`tcp.actor.monster_nation`, guessed beyond the captured kinds).
const MONSTER_NATION: u8 = fact_u8(facts::TCP_ACTOR_MONSTER_NATION);
/// AI HP turn of a monster entry (`tcp.actor.monster_ai_hp_turn`).
pub(crate) const MONSTER_AI_HP_TURN: u8 = fact_u8(facts::TCP_ACTOR_MONSTER_AI_HP_TURN);
/// Clan id of a monster entry: none (`tcp.actor.monster_clan_id`, -1 as the wire's `u32`).
pub(crate) const MONSTER_CLAN_ID: u32 =
    u32::from_le_bytes(fact_i32(facts::TCP_ACTOR_MONSTER_CLAN_ID).to_le_bytes());
/// `actor_realm` of a monster's s2c 0x26 (`tcp.ai_play_montage.actor_realm_monster`).
const MONTAGE_ACTOR_REALM: u8 = fact_u8(facts::TCP_AI_PLAY_MONTAGE_ACTOR_REALM_MONSTER);
/// `montage_type` of a basic attack swing (`tcp.ai_play_montage.type_basic_attack`).
const MONTAGE_TYPE_BASIC_ATTACK: u8 = fact_u8(facts::TCP_AI_PLAY_MONTAGE_TYPE_BASIC_ATTACK);

/// Why a spawned NPC's entry could not be written: a server-side fault (content or state that does
/// not fit the wire), logged at `error`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NpcEntryError {
    /// A value does not fit its wire field (a negative HP, a level beyond a byte).
    #[error("{0} does not fit the 0x03/0x05 entry")]
    OutOfRange(&'static str),
    /// The template's name is not ASCII.
    #[error("the template name is not ASCII")]
    Name,
    /// The stat row has no level.
    #[error("the stat row has no level")]
    NoLevel,
    /// `tcp.actor.monster_nation` is no `Nation` value.
    #[error("tcp.actor.monster_nation is no Nation value")]
    Nation,
}

impl Npc {
    /// The NPC's entry of s2c 0x03/0x05 (see the module documentation), written from its state,
    /// its template's name and its stat row.
    ///
    /// # Errors
    /// [`NpcEntryError`] when a value does not fit its wire field.
    pub fn spawn_list_entry(
        &self,
        template: &NpcTemplate,
        stat: &NpcStat,
    ) -> Result<ActorSpawnFullListEntries, NpcEntryError> {
        let points = |value: i32, field: &'static str| {
            u32::try_from(value).map_err(|_| NpcEntryError::OutOfRange(field))
        };
        let max_hp = points(self.unit.max_health, "max_hp")?;
        let hp = points(self.unit.health, "hp")?;
        let mana = points(self.unit.mana, "mana")?;
        let max_mana = points(self.unit.max_mana, "max_mana")?;
        let level = stat.level.ok_or(NpcEntryError::NoLevel)?.value;
        let level = u8::try_from(level).map_err(|_| NpcEntryError::OutOfRange("level"))?;
        let box_drop_type = self.box_drop_type;
        // K420: the server's own name where its stat row has one (the guard tower `Tower`), else the template's.
        let name = stat
            .name
            .as_ref()
            .map_or(template.name.as_str(), |name| name.value.as_str());
        let name = AnsiString::from_ascii(name).ok_or(NpcEntryError::Name)?;
        Ok(ActorSpawnFullListEntries {
            selector: MONSTER_LIST_SELECTOR,
            actor_id: self.actor_id.get(),
            character: ActorSpawnFullListEntriesCharacter {
                max_hp,
                hp,
                mana,
                max_mana,
                nation: self.entry_nation()?,
                unit_type: UnitType::UnitMonster,
                full_body: None,
                short_body: Some(ActorSpawnFullListEntriesCharacterShortBody {
                    player_name: name,
                    level,
                    box_drop_type,
                    ai_hp_turn: MONSTER_AI_HP_TURN,
                    max_hp,
                    hp,
                    clan_id: MONSTER_CLAN_ID,
                }),
            },
            inner_sub: MONSTER_LIST_TAIL_KIND,
            post_state_value: None,
            post_state_byte: None,
            actor_name: Some(Vec::new()),
        })
    }
}

impl Npc {
    /// The nation of the NPC's entry: `tcp.actor.monster_nation` for a monster; the nation of a guard tower (Phase 11
    /// BATCH21-M: the 26 `Tower` entries of the Death Valley recording D6A-V carry nation 1, `KARUS`, the nation of
    /// the towers in view; `docs/phase-3/observation-offline.md` section 3).
    fn entry_nation(&self) -> Result<Nation, NpcEntryError> {
        match self.guard {
            Some(guard) => Ok(guard.nation),
            None => Nation::try_from(MONSTER_NATION).map_err(|_| NpcEntryError::Nation),
        }
    }
}

impl Npc {
    /// The NPC's s2c 0x26 `ai_play_montage` of `kind` (see the module documentation): the 16-byte
    /// form of every captured frame, which carries no skill and no location.
    pub fn animation_record(&self, kind: NpcAnimationKind) -> TcpMessage {
        let (montage_type, montage_index) = match kind {
            NpcAnimationKind::BasicAttack { variant } => (MONTAGE_TYPE_BASIC_ATTACK, variant),
        };
        TcpMessage::AiPlayMontage(AiPlayMontage {
            has_skill_location: false,
            actor_id: self.actor_id.get(),
            actor_realm: MONTAGE_ACTOR_REALM,
            montage_type,
            montage_index,
            skill_id: None,
            location_x: None,
            location_y: None,
            location_z: None,
        })
    }

    /// The montage index of a basic swing of a type with `montages` melee attack montages (its
    /// profile's `melee_attack_montage_count`, G-P3-70): `RandRange(0, montages − 1)` of the body's
    /// montage stream, each montage equally likely, never `montages` or more; `None`, without a
    /// draw, for a type without a melee montage, whose swing plays none. Advances the stream: apply
    /// phase only (R-ARCH-2).
    pub fn draw_basic_attack_variant(&mut self, montages: u8) -> Option<i32> {
        basic_attack_variant(&mut self.montage_stream, montages)
    }
}

/// [`Npc::draw_basic_attack_variant`] on `stream`.
fn basic_attack_variant(stream: &mut FRandomStream, montages: u8) -> Option<i32> {
    let last = montages.checked_sub(1)?;
    Some(stream.rand_range(0, i32::from(last)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_basic_swing_draws_every_montage_of_its_list_and_none_past_it() {
        // 1, 2, 3, 4, 5 and 10 montages occur in MonsterInfoDb (`npc-attack-montage-count.md`).
        for montages in 1..=10_u8 {
            let mut stream = FRandomStream::with_seed(u32::from(montages));
            let mut seen = vec![0_u32; usize::from(montages)];
            for _ in 0..1000 {
                let index = basic_attack_variant(&mut stream, montages).unwrap();
                let slot = usize::try_from(index).unwrap();
                assert!(slot < seen.len(), "{montages} montages: index {index}");
                seen[slot] += 1;
            }
            // Vacuum guard: each montage of the list was drawn.
            assert!(seen.iter().all(|n| *n > 0), "{montages} montages: {seen:?}");
        }
    }

    #[test]
    fn a_type_without_a_melee_montage_draws_nothing() {
        let mut stream = FRandomStream::with_seed(7);
        let before = stream;
        assert_eq!(basic_attack_variant(&mut stream, 0), None);
        assert_eq!(stream, before);
    }
}
