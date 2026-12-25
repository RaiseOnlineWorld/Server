//! What an audit line of a GM command carries (review m-1, K125, R-SEC-1): the kind of an outcome
//! or a refusal, a count, and the character the command is about; never a value the GM typed (a
//! name, a position, a text). Split from [`super::command`] (R-RUST-12, re-review m-C).

use super::{GmCommand, GmError, GmOutcome};
use ro_util::CharacterId;

impl GmError {
    /// The kind of the refusal, without its values (a name the GM typed, a position): what an
    /// audit line of a panel call carries (review m-1, K125, R-SEC-1).
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::NotInGame(_) => "not_in_game",
            Self::Left(_) => "left",
            Self::NoConnection(_) => "no_connection",
            Self::UnknownName(_) => "unknown_name",
            Self::NoPosition => "no_position",
            Self::OutOfBounds => "out_of_bounds",
            Self::NoticeLength => "notice_length",
            Self::NoScope => "no_scope",
            Self::CrossZone { .. } => "cross_zone",
            Self::ChannelChange(_) => "channel_change",
            Self::TransferUnderWay(_) => "transfer_under_way",
            Self::ChannelFull { .. } => "channel_full",
            Self::DevelopmentOnly => "development_only",
            Self::OutOfRange(_) => "out_of_range",
            Self::LogInFirst(_) => "log_in_first",
            Self::Refused(_) => "refused",
            Self::NotServed(_) => "not_served",
            Self::Unavailable(_) => "unavailable",
        }
    }
}

impl GmOutcome {
    /// The kind of the outcome and how many entries it holds (players, bodies, items), without its
    /// values: what an audit line of a panel call carries (review m-1).
    pub fn summary(&self) -> (&'static str, Option<usize>) {
        match self {
            Self::Players(players) => ("players", Some(players.len())),
            Self::Accepted => ("accepted", None),
            Self::NoticeSent { players } => ("notice_sent", Some(*players)),
            Self::UserInfo(_) => ("user_info", None),
            Self::Spawned { count } => ("spawned", Some(usize::from(*count))),
            Self::Inspected(_) => ("inspected", None),
            Self::Inventory(view) => ("inventory", Some(view.items.len())),
        }
    }
}

impl GmCommand {
    /// The character a command is about (its target, or the character whose instance it names);
    /// `None` for one that names none.
    pub fn target(&self) -> Option<CharacterId> {
        match self {
            Self::Players | Self::Notice { scope: None, .. } => None,
            Self::Notice {
                scope: Some(character),
                ..
            }
            | Self::Teleport { character, .. }
            | Self::MoveToPosition { character, .. }
            | Self::Summon { character, .. }
            | Self::Disconnect { character }
            | Self::Channel { character, .. }
            | Self::UserInfo { character }
            | Self::SpeedLimitOverride { character, .. }
            | Self::KillPlayer { character }
            | Self::SetLevel { character, .. }
            | Self::SetClass { character, .. }
            | Self::SetNation { character, .. }
            | Self::SetRace { character, .. }
            | Self::ResetStatSkill { character, .. }
            | Self::GiveItem { character, .. }
            | Self::GiveGold { character, .. }
            | Self::ForceDamage { character, .. }
            | Self::Premium { character, .. }
            | Self::Quests { character, .. }
            | Self::UserInventory { character } => Some(*character),
            Self::SpawnMonster { near, .. } | Self::KillNpc { near, .. } => Some(*near),
            Self::InspectTarget { target } => Some(target.character()),
        }
    }
}
