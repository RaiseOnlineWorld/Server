//! The GM panel's reward buttons (P11-024, Phase 8 Task 21's open half): `Server_GmGiveRewardEx(strPlayerName,
//! iRewardType, iRewardCount)`. The panel (`WBP_RAP_UserPage`) passes one fixed `iRewardType` per button, each
//! with its own textbox (RE 7b6631e44, `docs/phase-9/re-p9-190-522-c8-gm-hide.md` "iRewardType labels"; facts
//! `udp.gm.reward_type.*`):
//!
//! | `iRewardType` | Button | What it gives here |
//! |---|---|---|
//! | 1 | Exp | experience, [`Reward::Experience`]: the level-up loop of a gain (`EExpChangeProcessTye::GMProcess`) |
//! | 2 | Gold | gold: the same Exchange as the admin API's `gold` ([`super::Grant::Gold`], `EGoldLossType::GMProcess`, the carry cap) |
//! | 3 | RP | battle points, [`Reward::BattlePoints`]: the total and the monthly ones, `SendClinetLoyaltyChange` |
//! | 4 | ACP | action points, [`Reward::ActionPoints`]: `SendClientActionPointsChange` |
//!
//! What the official server does with each button is its own code; ours is `guessed` where the table says
//! less (`docs/phase-11/guessed-values-b22n.md`): the amount is at least 1 (the panel takes nothing away; the
//! admin API's `gold` still can), the experience is credited whatever the target's client turned off or a
//! punishment of experience stops (a GM's grant is no gain the player earned), the battle points count for the
//! month as well (as a quest's), and the action points must fit the client's `int32`.
//!
//! Only a full GM's call is looked at, at each call (the panel's gate, [`super::rpc`]); the target must play
//! (an offline one is refused before anything changes, as every GM change).

use ro_protocol::facts;
use ro_util::{CharacterId, Exp, Gold};

use super::{GmCommand, GmError};

/// A non-negative `i64` fact as `u8`; out of range fails the build.
const fn fact_u8(value: i64) -> u8 {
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

/// `iRewardType` of the panel's Exp button (`udp.gm.reward_type.experience`, verified).
pub const TYPE_EXPERIENCE: u8 = fact_u8(facts::UDP_GM_REWARD_TYPE_EXPERIENCE);
/// `iRewardType` of the panel's Gold button (`udp.gm.reward_type.gold`, verified).
pub const TYPE_GOLD: u8 = fact_u8(facts::UDP_GM_REWARD_TYPE_GOLD);
/// `iRewardType` of the panel's RP button (`udp.gm.reward_type.battle_points`, verified).
pub const TYPE_BATTLE_POINTS: u8 = fact_u8(facts::UDP_GM_REWARD_TYPE_BATTLE_POINTS);
/// `iRewardType` of the panel's ACP button (`udp.gm.reward_type.action_points`, verified).
pub const TYPE_ACTION_POINTS: u8 = fact_u8(facts::UDP_GM_REWARD_TYPE_ACTION_POINTS);

/// The kind of a panel reward, from `iRewardType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardKind {
    /// 1: experience.
    Experience,
    /// 2: gold.
    Gold,
    /// 3: battle points (the panel's RP).
    BattlePoints,
    /// 4: action points (the panel's ACP).
    ActionPoints,
}

impl RewardKind {
    /// The four, in the panel's order.
    pub const ALL: [Self; 4] = [
        Self::Experience,
        Self::Gold,
        Self::BattlePoints,
        Self::ActionPoints,
    ];

    /// The kind `iRewardType` names.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`] for any other value.
    pub fn of(code: u8) -> Result<Self, GmError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.code() == code)
            .ok_or(GmError::OutOfRange("reward type"))
    }

    /// Its `iRewardType`.
    pub const fn code(self) -> u8 {
        match self {
            Self::Experience => TYPE_EXPERIENCE,
            Self::Gold => TYPE_GOLD,
            Self::BattlePoints => TYPE_BATTLE_POINTS,
            Self::ActionPoints => TYPE_ACTION_POINTS,
        }
    }

    /// Its name, for the logs and the audit.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Experience => "experience",
            Self::Gold => "gold",
            Self::BattlePoints => "battle_points",
            Self::ActionPoints => "action_points",
        }
    }
}

/// A reward the target's instance gives itself (gold is an Exchange of the item core instead,
/// [`super::Grant::Gold`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reward {
    /// Experience (at least 1).
    Experience(Exp),
    /// Battle points, total and monthly (at least 1).
    BattlePoints(i64),
    /// Action points (at least 1).
    ActionPoints(i32),
}

impl Reward {
    /// The reward's name, for the logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Experience(_) => "reward_experience",
            Self::BattlePoints(_) => "reward_battle_points",
            Self::ActionPoints(_) => "reward_action_points",
        }
    }

    /// The bound both carriers share: an amount of at least 1.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`].
    pub fn check(self) -> Result<(), GmError> {
        let positive = match self {
            Self::Experience(amount) => amount.0 >= 1,
            Self::BattlePoints(amount) => amount >= 1,
            Self::ActionPoints(amount) => amount >= 1,
        };
        if positive {
            Ok(())
        } else {
            Err(GmError::OutOfRange("amount"))
        }
    }
}

/// Checks `iRewardType` = `code` and `iRewardCount` = `amount` of a panel call before its target is looked up.
///
/// # Errors
/// [`GmError::OutOfRange`]: an unknown kind, an amount below 1, action points beyond `i32`.
pub fn check(code: u8, amount: i64) -> Result<(), GmError> {
    let kind = RewardKind::of(code)?;
    if amount < 1 {
        return Err(GmError::OutOfRange("amount"));
    }
    if kind == RewardKind::ActionPoints && i32::try_from(amount).is_err() {
        return Err(GmError::OutOfRange("amount"));
    }
    Ok(())
}

/// The command of a panel reward of `amount` of the kind `code` to `character`: gold is the admin API's
/// [`GmCommand::GiveGold`], the rest a [`GmCommand::GiveReward`].
///
/// # Errors
/// As [`check`].
pub fn command(character: CharacterId, code: u8, amount: i64) -> Result<GmCommand, GmError> {
    check(code, amount)?;
    let reward = match RewardKind::of(code)? {
        RewardKind::Gold => {
            return Ok(GmCommand::GiveGold {
                character,
                amount: Gold(amount),
            });
        }
        RewardKind::Experience => Reward::Experience(Exp(amount)),
        RewardKind::BattlePoints => Reward::BattlePoints(amount),
        RewardKind::ActionPoints => {
            Reward::ActionPoints(i32::try_from(amount).map_err(|_| GmError::OutOfRange("amount"))?)
        }
    };
    Ok(GmCommand::GiveReward { character, reward })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALI: CharacterId = CharacterId(7);

    /// RE 7b6631e44: the panel's four buttons are 1 to 4 in the order Exp, Gold, RP, ACP.
    #[test]
    fn the_four_buttons_are_one_to_four() {
        let codes: Vec<u8> = RewardKind::ALL.iter().map(|kind| kind.code()).collect();
        assert_eq!(codes, [1, 2, 3, 4]);
        for kind in RewardKind::ALL {
            assert_eq!(RewardKind::of(kind.code()), Ok(kind));
        }
        for code in [0, 5, 255] {
            assert_eq!(
                RewardKind::of(code),
                Err(GmError::OutOfRange("reward type"))
            );
        }
    }

    /// Gold takes the admin API's path; the others are the instance's own, each with its amount.
    #[test]
    fn each_button_becomes_its_command() {
        assert_eq!(
            command(ALI, 2, 500),
            Ok(GmCommand::GiveGold {
                character: ALI,
                amount: Gold(500)
            })
        );
        for (code, reward) in [
            (1, Reward::Experience(Exp(500))),
            (3, Reward::BattlePoints(500)),
            (4, Reward::ActionPoints(500)),
        ] {
            assert_eq!(
                command(ALI, code, 500),
                Ok(GmCommand::GiveReward {
                    character: ALI,
                    reward
                }),
                "{code}"
            );
            assert_eq!(reward.check(), Ok(()));
        }
    }

    /// The panel takes nothing away and never wraps: an amount below 1, action points beyond `i32` and an
    /// unknown kind are refused before anything is looked up.
    #[test]
    fn a_wrong_amount_or_kind_is_refused() {
        for code in 1..=4 {
            assert_eq!(
                command(ALI, code, 0),
                Err(GmError::OutOfRange("amount")),
                "{code}"
            );
            assert_eq!(
                command(ALI, code, -5),
                Err(GmError::OutOfRange("amount")),
                "{code}"
            );
        }
        let beyond = i64::from(i32::MAX) + 1;
        assert_eq!(command(ALI, 4, beyond), Err(GmError::OutOfRange("amount")));
        assert!(command(ALI, 3, beyond).is_ok(), "battle points are i64");
        assert_eq!(
            command(ALI, 9, 100),
            Err(GmError::OutOfRange("reward type"))
        );
        assert_eq!(
            Reward::ActionPoints(0).check(),
            Err(GmError::OutOfRange("amount"))
        );
        assert_eq!(
            Reward::Experience(Exp(-1)).check(),
            Err(GmError::OutOfRange("amount"))
        );
    }
}
