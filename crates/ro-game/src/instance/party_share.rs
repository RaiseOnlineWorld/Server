//! The instance side of a party's sharing (plan Phase 6 Task 6, [`crate::party::share`]), in the apply
//! phase (R-ARCH-2):
//!
//! - who of a party is here: a member placed in this instance and not leaving it. A member in another
//!   zone, not in the game, or whose connection broke and whose leave waits for its exchanges is not here
//!   and gets nothing (K223 (3): it keeps its place in the party, not a share);
//! - the experience of a kill ([`Instance::party_experience`]): the damage of the party's members is one
//!   pool, shared by level among the members alive and within 50 m of the monster (`guessed`, P6-R8);
//! - the generator's view of the looter's party ([`Instance::loot_party`], `fpl` §5.3) and the loot rights
//!   of the box (`OwnerParty`, `LootPlayerList`, `fpl` §5.5: the owner's party at the death);
//! - the gold a member picks up from a shared box ([`Instance::party_gold_shares`],
//!   [`Instance::pay_gold_share`]): the port of `NpcItemGet`'s split, one Exchange per share.

use glam::Vec3;
use jiff::Timestamp;
use ro_content::{Content, DropLevelLimit, NpcStat};
use ro_protocol::enums::MerchantState;
use ro_util::{CharacterId, Exp};

use super::Instance;
use crate::combat::validate::distance_m;
use crate::effect::Effect;
use crate::item::TxnNotice;
use crate::loot::container::BoxContents;
use crate::loot::{DropEntry, LootBoxId, LootSettings, gold, pickup};
use crate::party::share::{self, GoldMode, ShareMember, Standing};
use crate::party::wire::NO_PARTY;
use crate::player::Player;
use crate::progression::exp;
use crate::unit::PlayerId;

/// The pool bonus of a party's experience per sharer beyond the first, percent: none (K231 (4): the
/// experience is shared by level without a bonus; `guessed`). K231 names it a setting
/// (`PartyExperienceBonusPercent`, question U2); until that key exists the value lives here.
const PARTY_EXPERIENCE_BONUS_PERCENT: u16 = 0;

impl Instance {
    /// The member `character` if it is here: placed in this instance and not leaving it (K223 (3)).
    fn member_here(&self, character: CharacterId) -> Option<(PlayerId, &Player)> {
        let id = self.player_id(character)?;
        let placed = self
            .players
            .get(id)
            .filter(|placed| super::party::takes_part_here(placed))?;
        Some((id, &placed.player))
    }

    /// The members of the party of `character` that are here, where they stand toward a victim at
    /// `victim_at`; empty without a party.
    pub(super) fn share_members(
        &self,
        character: CharacterId,
        victim_at: Vec3,
    ) -> Vec<ShareMember> {
        let Some(view) = self.party_of(character) else {
            return Vec::new();
        };
        share::members_here(view, |member| {
            let (_, player) = self.member_here(member)?;
            Some(Standing {
                level: level_byte(player.level),
                distance_to_victim_m: distance_m(player.unit.position, victim_at),
                alive: !player.is_dead(),
            })
        })
    }

    /// The experience of the party of `character` from a kill at `at` of the monster `stat`, whose party
    /// dealt `damage` of its `total`: the party's part of the kill ([`exp::for_kill`]) shared by level
    /// among the members here that are alive, within 50 m and not above the monster's
    /// `maximum_experience_drop_level` ([`share::experience`], `guessed`); then each member's own cut by
    /// the level difference ([`exp::by_level`]), the difficulty of a dungeon (Phase 7 Task 11a) and its own
    /// bonuses ([`crate::gain`], where the rune rate of a party member enters, G-P4-26). A party of one here
    /// gets what a solo player gets.
    pub(super) fn party_experience(
        &self,
        stat: &NpcStat,
        content: &Content,
        character: CharacterId,
        damage: i32,
        total: i32,
        at: Vec3,
    ) -> Vec<(PlayerId, Exp)> {
        let pool = exp::for_kill(stat, damage, total);
        if pool.0 <= 0 {
            return Vec::new();
        }
        let limit = stat
            .maximum_experience_drop_level
            .map_or(DropLevelLimit::Unlimited, |limit| limit.value);
        let members = self.share_members(character, at);
        let (dungeon_percent, _) = self.dungeon_percents();
        share::experience(pool.0, limit, PARTY_EXPERIENCE_BONUS_PERCENT, &members)
            .into_iter()
            .filter_map(|(member, part)| {
                let (id, player) = self.member_here(member)?;
                let part = exp::by_level(Exp(part), player.level, stat);
                let worth = super::dungeon::at_percent(part.0, dungeon_percent);
                let amount = player.monster_experience(Exp(worth), content);
                (amount.0 > 0).then_some((id, amount))
            })
            .collect()
    }

    /// The generator's view of the party of `looter` (`fpl` §5.3: `eligible(members)` and the drop-percent
    /// average of gate 6): every member here, the looter among it; empty without a party. The two
    /// exclusions of `fpl` O9 stay false (their writers are not read).
    pub(super) fn loot_party(&self, looter: PlayerId, npc_at: Vec3) -> Vec<gold::PartyMember> {
        let Some(placed) = self.players.get(looter) else {
            return Vec::new();
        };
        let looter_at = placed.player.unit.position;
        let Some(view) = self.party_of(placed.player.character) else {
            return Vec::new();
        };
        let premiums = &self.session.content.premiums;
        view.members
            .iter()
            .filter_map(|member| {
                let (_, player) = self.member_here(member.character)?;
                let position = player.unit.position;
                Some(gold::PartyMember {
                    level: level_byte(player.level),
                    distance_to_looter_m: distance_m(position, looter_at),
                    distance_to_npc_m: distance_m(position, npc_at),
                    alive: !player.is_dead(),
                    merchant: player.activity.merchant != MerchantState::MerchantStateNone,
                    excluded: false,
                    // 0 without an active premium.
                    drop_percent: player.premiums.modifiers(premiums).drop_percent(),
                })
            })
            .collect()
    }

    /// The loot rights of a box owned by `owner` (`fpl` §5.5): `OwnerParty` and `LootPlayerList`, the
    /// owner and the members of its party here at the death; [`NO_PARTY`] and the owner alone without one.
    pub(super) fn loot_rights(&self, owner: PlayerId) -> (i32, Vec<PlayerId>) {
        let Some(character) = self.players.get(owner).map(|p| p.player.character) else {
            return (NO_PARTY, vec![owner]);
        };
        let Some(view) = self.party_of(character) else {
            return (NO_PARTY, vec![owner]);
        };
        let mut list: Vec<PlayerId> = view
            .members
            .iter()
            .filter_map(|member| self.member_here(member.character).map(|(id, _)| id))
            .collect();
        if !list.contains(&owner) {
            list.insert(0, owner);
        }
        (view.id.0, list)
    }

    /// The shares of the gold `entry` that `taker` picks up from the box `box_id`, when its party splits
    /// it: who gets how much, before each member's own bonuses (`NpcItemGet`, [`share::split_gold`]; the
    /// members alive and within 50 m of the victim, the mode `LootGoldMode`, the remainder dropped).
    /// `None` when the taker takes it as a solo player does: no gold, no party here, a per-player list
    /// (the taker's own roll, `guessed`), or the taker the only sharer.
    pub(super) fn party_gold_shares(
        &self,
        taker: PlayerId,
        box_id: LootBoxId,
        entry: &DropEntry,
    ) -> Option<Vec<(CharacterId, i64)>> {
        if !entry.is_gold() || entry.count <= 0 {
            return None;
        }
        let bx = self.loot.boxes.get(&box_id)?;
        if !matches!(bx.contents, BoxContents::Shared(_)) {
            return None;
        }
        let character = self.players.get(taker)?.player.character;
        let members = self.share_members(character, bx.victim_at);
        if members.is_empty() {
            return None;
        }
        let setting = LootSettings::from_mechanics(&self.session.content.mechanics).gold_mode;
        let mode = GoldMode::from_setting(setting)?;
        let split = share::split_gold(character, i64::from(entry.count), mode, &members);
        match split.shares.as_slice() {
            [(only, _)] if *only == character => None,
            _ => Some(split.shares),
        }
    }

    /// Starts the Exchange of the member `character`'s `share` of the gold `entry` at `at`: the share
    /// raised by the member's own bonuses ([`pickup::gold_of`]). A member that is not here any more or
    /// whose Exchange is refused before it starts (the carry cap) loses its share; it goes to nobody else
    /// (`guessed`). A refused commit loses it too; an unknown outcome disconnects that member alone (K145).
    pub(super) fn pay_gold_share(
        &mut self,
        character: CharacterId,
        share: i64,
        entry: &DropEntry,
        at: Timestamp,
    ) {
        let Ok(count) = i32::try_from(share) else {
            return;
        };
        let part = DropEntry { count, ..*entry };
        let content = &self.session.content;
        let Some((id, player)) = self.member_here(character) else {
            tracing::debug!(
                character_id = character.0,
                share,
                "party gold share lost: the member is not here"
            );
            return;
        };
        let planned = pickup::plan_take(player, &part, content, at).map(|txn| {
            let gold = pickup::gold_of(player, &part, content);
            (txn, gold)
        });
        let cap = content.mechanics.gold_carry_cap();
        match planned {
            Ok((Some(txn), gold)) => self.apply_effect(Effect::ItemTxnNoticed {
                player: id,
                txn,
                notice: TxnNotice::PartyGold { gold, cap },
            }),
            Ok((None, _)) => {}
            Err(refusal) => tracing::debug!(
                character_id = character.0,
                share,
                %refusal,
                "party gold share refused: lost, not given to another member"
            ),
        }
    }
}

/// A level as the `u8` of the bodies (`m_bLevel`).
fn level_byte(level: i32) -> u8 {
    u8::try_from(level.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX)
}
