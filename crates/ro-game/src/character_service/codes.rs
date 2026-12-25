//! The result codes of the character services. A code with a client text is verified; the others show
//! "… change error ({code})" and their meaning is ours (`guessed`).

/// `Client_CharacterNameChangeResult.iResultCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum NameCode {
    /// Done.
    Done = 0,
    /// "The username length must be in range 4 - 25 characters!"
    Length = 1,
    /// A character that no name may hold (`guessed`).
    Characters = 2,
    /// "This username is already using."
    Taken = 3,
    /// No name change scroll (`guessed`).
    NoScroll = 4,
    /// The player is in no state for a service (`guessed`).
    Busy = 5,
    /// The change was not written (`guessed`).
    Failed = 6,
}

/// `Client_CharacterNationChangeResult.iResultCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum NationCode {
    /// Done.
    Done = 0,
    /// "Your faction is already same."
    Same = 1,
    /// The character is in a clan: the client asks to quit it first (Phase 6 Task 10).
    InClan = 2,
    /// "You must need Faction change item to change your faction."
    NoScroll = 3,
    /// "You must cancel quests to change your faction.": the character's own, or those of another character
    /// of the account ([`super::records::ACCOUNT_QUESTS`]; Phase 5 Task 9b, G-P4-152, K252 (2)).
    Quests = 4,
    /// "You need to remove your equipments for faction change."
    Worn = 5,
    /// The player is in no state for a service (`guessed`).
    Busy = 6,
    /// No nation to move to, or the change was not written (`guessed`).
    Failed = 7,
}

/// `Client_CharacterRaceChangeResult.iResultCode`. 4 ("Invalid Job") is not sent: what tells it from 6
/// is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum RaceCode {
    /// Done.
    Done = 0,
    /// "You need to remove your equipments for gender change."
    Worn = 1,
    /// "You must need Gender change item to change your gender."
    NoScroll = 2,
    /// "Your gender is already same."
    Same = 3,
    /// "Failed gender change (Incompatible Faction)".
    Nation = 5,
    /// "Failed gender change (Incompatible Job)".
    Job = 6,
    /// The player is in no state for a service (`guessed`).
    Busy = 7,
    /// The change was not written (`guessed`).
    Failed = 8,
}

/// `Client_CharacterJobChangeResult.iResultCode`. 1 ("remove your equipments") is not sent: the gear
/// stays on (K208).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum JobCode {
    /// Done.
    Done = 0,
    /// "Select a different one job!"
    Same = 2,
    /// The last job change was too short ago (`guessed`).
    TooSoon = 3,
    /// The level is not enough for a job change (`guessed`).
    Level = 4,
    /// The player is in no state for a service (`guessed`).
    Busy = 5,
    /// A class no job button leads to, or the change was not written (`guessed`).
    Failed = 6,
}

/// `Client_CharacterSkillTransferRequestResult.iResultCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum SkillTransferCode {
    /// Done: the client replaces its unlocked skills with the list of the record (`0x1456C2F10`).
    Done = 0,
    /// No Skill Recovery Scroll. This and the codes below are ours (`guessed`): the client shows the bare
    /// number, so a chat line says it in words.
    NoScroll = 1,
    /// No skill of the other nation that is not open here too: the scroll stays.
    NothingToMove = 2,
    /// The player is in no state for a service.
    Busy = 3,
    /// The change was not written.
    Failed = 4,
}

impl SkillTransferCode {
    /// The chat line beside the record (our own text, `guessed`).
    pub const fn text(self) -> &'static str {
        match self {
            Self::Done => "Your skills of the other nation have been recovered.",
            Self::NoScroll => "You need a Skill Recovery Scroll.",
            Self::NothingToMove => "You have no skills of the other nation to recover.",
            Self::Busy => "You are busy right now!",
            Self::Failed => "The skills could not be recovered.",
        }
    }
}

/// `Client_BuyBattlePointsStatus.errCode`. 1, 2 and 4 show "You can't use it now!"; which of them says
/// what is ours (`guessed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum BattlePointCode {
    /// Done.
    Done = 0,
    /// The player is in no state for a service.
    Busy = 1,
    /// No such package, or one for another player.
    NoPackage = 2,
    /// "You need to have no BP to buy this item.!"
    HasPoints = 3,
    /// The purchase was not written.
    Failed = 4,
    /// "You need {needcoins} gold"
    Gold = 5,
}
