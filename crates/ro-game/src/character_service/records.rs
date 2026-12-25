//! The results the player writes for the character services (R-PROTO-6), all on the
//! `SocialSystemComponent` of its controller. A refusal carries the values as they are.

use ro_protocol::FString;
use ro_protocol::rpcs::social_system_component_c as social;

use super::CharacterService;
use super::codes::{BattlePointCode, JobCode, NameCode, NationCode, RaceCode, SkillTransferCode};
use crate::player::Player;
use ro_util::Gold;

/// `UsedCouponSlot` when nothing was used (`guessed`; the client does not read it).
const NO_SLOT: i32 = -1;

/// The text of a refused coupon: our own English line, `guessed` (the client has no result record).
pub const COUPON_REFUSED: &str = "You cannot use this premium coupon now.";

/// The chat line beside [`NationCode::Quests`] when the quest is another character's: the client's text does
/// not say whose it is. Our own English line, `guessed`.
pub const ACCOUNT_QUESTS: &str = "Another character of your account has an unfinished quest.";

/// `NeedGold` of an amount that is no package.
const NO_PRICE: &str = "";

/// A result record queued on the player's UDP session.
#[derive(Debug, Clone, PartialEq)]
pub enum ServiceCall {
    /// `Client_CharacterNameChangeResult`.
    Name(social::ClientCharacterNameChangeResultParams),
    /// `Client_CharacterNationChangeResult`.
    Nation(social::ClientCharacterNationChangeResultParams),
    /// `Client_CharacterRaceChangeResult`.
    Race(social::ClientCharacterRaceChangeResultParams),
    /// `Client_CharacterJobChangeResult`.
    Job(social::ClientCharacterJobChangeResultParams),
    /// `Client_CharacterSkillTransferRequestResult`.
    SkillTransfer(social::ClientCharacterSkillTransferRequestResultParams),
    /// `Client_BuyBattlePointsStatus`.
    BattlePoints(social::ClientBuyBattlePointsStatusParams),
}

impl ServiceCall {
    /// The RPC's name, for logs.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Name(_) => social::ClientCharacterNameChangeResultParams::NAME,
            Self::Nation(_) => social::ClientCharacterNationChangeResultParams::NAME,
            Self::Race(_) => social::ClientCharacterRaceChangeResultParams::NAME,
            Self::Job(_) => social::ClientCharacterJobChangeResultParams::NAME,
            Self::SkillTransfer(_) => social::ClientCharacterSkillTransferRequestResultParams::NAME,
            Self::BattlePoints(_) => social::ClientBuyBattlePointsStatusParams::NAME,
        }
    }
}

impl Player {
    /// The name result: the name as it is now.
    pub fn name_result(&self, code: NameCode, used: Option<i32>) -> ServiceCall {
        ServiceCall::Name(social::ClientCharacterNameChangeResultParams {
            i_result_code: Some(code as i32),
            new_character_name: Some(FString::new(&self.name)),
            used_coupon_slot: Some(used.unwrap_or(NO_SLOT)),
        })
    }

    /// The nation result: the identity as it is now.
    pub fn nation_result(&self, code: NationCode, used: Option<i32>) -> ServiceCall {
        ServiceCall::Nation(social::ClientCharacterNationChangeResultParams {
            i_result_code: Some(code as i32),
            new_character_nation: Some(self.nation),
            new_character_race: Some(self.race),
            new_character_class: Some(self.class),
            used_coupon_slot: Some(used.unwrap_or(NO_SLOT)),
        })
    }

    /// The race result: the race as it is now.
    pub fn race_result(&self, code: RaceCode, used: Option<i32>) -> ServiceCall {
        ServiceCall::Race(social::ClientCharacterRaceChangeResultParams {
            i_result_code: Some(code as i32),
            new_character_race: Some(self.race),
            used_coupon_slot: Some(used.unwrap_or(NO_SLOT)),
        })
    }

    /// The job result: the class and race as they are now. Nothing is ever used up.
    pub fn job_result(&self, code: JobCode) -> ServiceCall {
        ServiceCall::Job(social::ClientCharacterJobChangeResultParams {
            i_result_code: Some(code as i32),
            new_character_class: Some(self.class),
            new_character_race: Some(self.race),
            used_coupon_slot: Some(NO_SLOT),
        })
    }

    /// The skill transfer's result with the skills open now, the list of the gate. The client takes the list
    /// only with code 0 (`0x1456C2F10`).
    pub fn skill_transfer_result(&self, code: SkillTransferCode) -> ServiceCall {
        let open = self.unlocked_skills.iter().map(|magic| magic.0).collect();
        ServiceCall::SkillTransfer(social::ClientCharacterSkillTransferRequestResultParams {
            i_result_code: Some(code as i32),
            result_skill_quest_arr: Some(open),
        })
    }

    /// The battle point result: the points as they are now, and the package's price.
    pub fn battle_points_result(&self, code: BattlePointCode, price: Option<Gold>) -> ServiceCall {
        let price = price.map_or_else(|| NO_PRICE.to_owned(), |price| price.0.to_string());
        ServiceCall::BattlePoints(social::ClientBuyBattlePointsStatusParams {
            err_code: Some(code as i32),
            new_bp: Some(i32::try_from(self.loyalty).unwrap_or(i32::MAX)),
            need_gold: Some(FString::new(&price)),
        })
    }

    /// The result of `service` whose transaction was refused; `None` for a coupon, which has no record.
    pub fn service_refused(&self, service: &CharacterService) -> Option<ServiceCall> {
        Some(match service {
            CharacterService::Name { taken: true, .. } => self.name_result(NameCode::Taken, None),
            CharacterService::Name { .. } => self.name_result(NameCode::Failed, None),
            CharacterService::Nation {
                account_quests: true,
                ..
            } => self.nation_result(NationCode::Quests, None),
            CharacterService::Nation { .. } => self.nation_result(NationCode::Failed, None),
            CharacterService::Race { .. } => self.race_result(RaceCode::Failed, None),
            CharacterService::Job { .. } => self.job_result(JobCode::Failed),
            CharacterService::SkillTransfer { .. } => {
                self.skill_transfer_result(SkillTransferCode::Failed)
            }
            CharacterService::BattlePoints { cost, .. } => {
                self.battle_points_result(BattlePointCode::Failed, Some(*cost))
            }
            CharacterService::Coupon { .. } => return None,
        })
    }
}
