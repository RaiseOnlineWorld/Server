//! The buttons of the GM panel this server does not offer (Phase 8 Task 21): a full GM gets a line that says
//! why, anybody else is an `UnauthorizedGm` violation like with every call of the panel.
//!
//! They are no `refusal` of the catalog, because that is decided before anybody looks at the authority.
//! Their parameters are read, so that a malformed call counts as one, and dropped.

use super::rpc::params;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as ssc;

/// The buttons of the panel's editor pages that do not work, by name; the others are [`super::WindowCall`].
/// Their parameters are not read.
/// - `Server_ChangeDamageOverrideByClassToClass(bValue)`: what the switch does is only guessed from its name.
/// - `Server_UpdateSkillType6`: the transformation; the server loads no value of its table.
const EDITOR_PAGES: [&str; 2] = [
    ssc::ServerChangeDamageOverrideByClassToClassParams::NAME,
    ssc::ServerUpdateSkillType6Params::NAME,
];

/// A call of the GM panel that is answered with a line and does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotOffered {
    /// `Server_DropTestRequest(pTarget, DamegeHigger, TestCount, bClearInventoryBefore)`: gives the drops
    /// of a monster many times over, after emptying an inventory if asked. Its answer
    /// `Client_DropTestRequest` is therefore never sent (catalog `never_sent`, K372 (1)).
    DropTest,
    /// `DumpAIKillArr()`: prints the official server's list of monsters that an automaton killed.
    KillList,
    /// `DumpCheckExistsAIKillArr(MonsterId)`: whether a monster is on that list.
    KillListEntry,
    /// `Server_GmGiveRewardEx(strPlayerName, iRewardType, iRewardCount)`: what the numbers of
    /// `iRewardType` give is not in the client (RE8-26 (a)), so nothing is given (R-PROTO-1). Items and
    /// gold have commands of their own.
    Reward,
    /// `Server_SocialCommand_ReloadMagic(ReloadType)`: the admin command `reload_content` does it.
    ReloadMagic,
    /// The pawn's `TestRandomizeQuestPool(isAccept)`: accepts or completes a random quest without its
    /// conditions.
    QuestPool,
    /// `Server_ScanRuneRates()`: its answer record is not known (RE8-20).
    RuneRates,
    /// `Server_RecastSavedMagic(strPlayerName, BuffType)`: applies the saved buffs of a player again. Here a
    /// buff is in force from the entry on until its end, so there is nothing to apply again.
    RecastMagic,
    /// A call of [`EDITOR_PAGES`].
    EditorPage(&'static str),
}

impl NotOffered {
    /// Those with a line of their own; [`Self::EditorPage`] stands for a group.
    pub const ALL: [Self; 8] = [
        Self::DropTest,
        Self::KillList,
        Self::KillListEntry,
        Self::Reward,
        Self::ReloadMagic,
        Self::QuestPool,
        Self::RuneRates,
        Self::RecastMagic,
    ];

    /// Whether the panel's call `name` of `class` is one of these.
    pub fn is_one(class: &str, name: &str) -> bool {
        Self::of_group(class, name).is_some()
            || Self::ALL
                .iter()
                .any(|which| which.class() == class && which.rpc() == name)
    }

    fn of_group(class: &str, name: &str) -> Option<Self> {
        if class != ssc::ServerDropTestRequestParams::CLASS {
            return None;
        }
        EDITOR_PAGES
            .iter()
            .copied()
            .find(|known| *known == name)
            .map(Self::EditorPage)
    }

    /// The name of the RPC.
    pub const fn rpc(self) -> &'static str {
        match self {
            Self::DropTest => ssc::ServerDropTestRequestParams::NAME,
            Self::KillList => ssc::DumpAiKillArrParams::NAME,
            Self::KillListEntry => ssc::DumpCheckExistsAiKillArrParams::NAME,
            Self::Reward => ssc::ServerGmGiveRewardExParams::NAME,
            Self::ReloadMagic => ssc::ServerSocialCommandReloadMagicParams::NAME,
            Self::QuestPool => pawn::TestRandomizeQuestPoolParams::NAME,
            Self::RuneRates => ssc::ServerScanRuneRatesParams::NAME,
            Self::RecastMagic => ssc::ServerRecastSavedMagicParams::NAME,
            Self::EditorPage(name) => name,
        }
    }

    /// The class it arrives on.
    pub const fn class(self) -> &'static str {
        match self {
            Self::QuestPool => pawn::TestRandomizeQuestPoolParams::CLASS,
            _ => ssc::ServerDropTestRequestParams::CLASS,
        }
    }

    /// What the GM reads (guessed: the official server has no such line).
    pub const fn text(self) -> &'static str {
        match self {
            Self::DropTest => {
                "Drop test: not offered. It would give away items that nobody earned, and can empty an inventory. Nothing was changed."
            }
            Self::KillList | Self::KillListEntry => {
                "Kill list: this server keeps no list of automatically killed monsters."
            }
            Self::Reward => {
                "Reward: not given. What this kind of reward gives is not known yet; use the item page."
            }
            Self::ReloadMagic => {
                "Reload: not from here. The admin command reload_content loads the content again."
            }
            Self::QuestPool => {
                "Quest pool test: not offered. It would complete a quest without its conditions. Nothing was changed."
            }
            Self::RuneRates => "Rune rates: this window gets no answer here. Nothing was changed.",
            Self::RecastMagic => {
                "Saved buffs: they are in force from the entry on, there is nothing to apply again."
            }
            Self::EditorPage(_) => "This button does not work here yet. Nothing was changed.",
        }
    }

    /// The call `name` of `class`, if it is one of these.
    ///
    /// # Errors
    /// Its parameters do not decode.
    pub(super) fn decode(
        class: &str,
        name: &str,
        payload: &Bits,
    ) -> Result<Option<Self>, DecodeError> {
        if let Some(which) = Self::of_group(class, name) {
            return Ok(Some(which));
        }
        let Some(which) = Self::ALL
            .into_iter()
            .find(|which| which.class() == class && which.rpc() == name)
        else {
            return Ok(None);
        };
        match which {
            Self::DropTest => params::<ssc::ServerDropTestRequestParams>(payload).map(|_| ())?,
            Self::KillList => params::<ssc::DumpAiKillArrParams>(payload).map(|_| ())?,
            Self::KillListEntry => {
                params::<ssc::DumpCheckExistsAiKillArrParams>(payload).map(|_| ())?
            }
            Self::Reward => params::<ssc::ServerGmGiveRewardExParams>(payload).map(|_| ())?,
            Self::ReloadMagic => {
                params::<ssc::ServerSocialCommandReloadMagicParams>(payload).map(|_| ())?;
            }
            Self::QuestPool => params::<pawn::TestRandomizeQuestPoolParams>(payload).map(|_| ())?,
            Self::RuneRates => params::<ssc::ServerScanRuneRatesParams>(payload).map(|_| ())?,
            Self::RecastMagic => {
                params::<ssc::ServerRecastSavedMagicParams>(payload).map(|_| ())?
            }
            // Found above.
            Self::EditorPage(_) => {}
        }
        Ok(Some(which))
    }
}
