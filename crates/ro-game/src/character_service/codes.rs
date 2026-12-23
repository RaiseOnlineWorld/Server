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

/// `Client_CharacterNationChangeResult.iResultCode`. 2 (a clan) and 4 (quests) have client texts and no
/// system behind them yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum NationCode {
    /// Done.
    Done = 0,
    /// "Your faction is already same."
    Same = 1,
    /// "You must need Faction change item to change your faction."
    NoScroll = 3,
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
    /// The service is not served: any code but 0 shows "Skill Transfer error ({code})" (`guessed`).
    NotServed = 1,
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
