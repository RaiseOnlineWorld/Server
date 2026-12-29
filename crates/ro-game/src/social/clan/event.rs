//! What players hear of a clan beside their projection ([`super::super::SocialEvent`]).

use ro_protocol::enums::{EClanBankaCloseReason, EPlayerStateMessageType};
use ro_util::CharacterId;

/// Something that happened in a clan. A player that does not play misses it: the clan's state is in the
/// projection of its next entry, and points were written before this was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanEvent {
    /// The player is invited.
    Invited {
        /// Who invites.
        by: CharacterId,
        /// Its name.
        by_name: String,
    },
    /// Who the player invited has answered.
    Answered {
        /// Who answered.
        who: CharacterId,
        /// Whether it joined.
        accepted: bool,
    },
    /// A line of the clan's log window about the player `name`.
    Line {
        /// What happened.
        kind: EPlayerStateMessageType,
        /// To whom.
        name: String,
    },
    /// The notice of the day changed.
    Notice(String),
    /// The player's new notice was refused with the client's code (`Client_UpdateClanNoticeError.errCode`).
    NoticeRefused(u8),
    /// The player's rename with the rename item was refused with the client's code
    /// (`Client_ClanNameChangeResult.iResultCode`, 1 to 4).
    RenameRefused(i32),
    /// A line of the chat window (our own text, `guessed`).
    Word(&'static str),
    /// The server closed the Clan Bank the player had open.
    BankClosed(EClanBankaCloseReason),
    /// The clan has another name.
    Renamed(String),
    /// The clan window asked for the members (`ServerGetGuildMemberInfo`): the clan, and its members that are
    /// in the game.
    Members {
        /// The clan.
        state: std::sync::Arc<ro_db::clan::ClanState>,
        /// Its members in the game.
        playing: Vec<CharacterId>,
    },
    /// A removed member got points back; the database holds them already.
    Credited {
        /// Battle points.
        battle_points: i64,
        /// Action points.
        action_points: i32,
    },
}
