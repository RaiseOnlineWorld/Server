//! `NativeServerPlayerSkillQuest` in the instance (play test 2026-12-23, bug 4): the client sends it
//! when the player opens a skill with the skill book (`OpenGuest` the skill quest's asset, `ItemGroup`
//! the way to pay; `docs/phase-5/re-peer-answers.md` R14). Opening skill quests is Phase 5 Task 16
//! (the stored unlocks, the price taken in one Exchange, `ClinetRecvSkillOpen` with the new list);
//! until then every request is refused **with a chat line**, never in silence, and nothing changes:
//! no book and no gold is taken, the skill stays closed (K228 (2): [`crate::magic::active`]).

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::ItemId;

use super::Instance;
use crate::unit::PlayerId;

/// The chat line of a refused skill quest (our own text, `guessed`: what the official server says
/// is unknown; `docs/phase-3/guessed-values.md`).
pub(super) const NOT_OPEN_TEXT: &str = "Skills cannot be learned with a skill book yet.";

/// The skill books: the two items `content.skill_quest_cost_item` names (`Skill book` 389044000 and
/// 389045000, `docs/data/tables/skill_quest_cost_item.md` §3) and their sibling 389046000 (`Skill
/// book 2`, kind 97 as the two, `ITEMEXT_22` of build 2026-12-17). Phase 5 Task 16 reads the cost
/// table instead.
pub(super) const SKILL_BOOKS: [ItemId; 3] = [
    ItemId(389_044_000),
    ItemId(389_045_000),
    ItemId(389_046_000),
];

impl Instance {
    /// Refuses the skill quest the request names (module documentation).
    pub(super) fn on_open_skill(
        &mut self,
        id: PlayerId,
        params: &pc::NativeServerPlayerSkillQuestParams,
    ) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        tracing::debug!(
            character_id = placed.player.character.0,
            item_group = params.item_group,
            named = params.open_guest.is_some(),
            "skill quest refused: skill quests open in Phase 5 (Task 16)"
        );
        self.service_line(id, NOT_OPEN_TEXT, false);
    }
}
