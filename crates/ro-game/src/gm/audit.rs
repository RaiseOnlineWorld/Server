//! What an audit line of a GM command carries (review m-1, K125, R-SEC-1): the kind of an outcome
//! or a refusal, a count, and the character the command is about; never a value the GM typed (a
//! name, a position, a text). Split from [`super::command`] (R-RUST-12, re-review m-C).

use super::{GmCall, GmCommand, GmError, GmOutcome};
use ro_util::{AccountId, CharacterId};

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
            Self::HourlyLimit(_) => "hourly_limit",
            Self::NotAGm => "not_a_gm",
            Self::Authority(refusal) => refusal.kind(),
            Self::Jail(_) => "jail",
            Self::Punishment(refusal) => refusal.kind(),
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
            Self::Text(_) => ("text", None),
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
            | Self::GiveReward { character, .. }
            | Self::ForceDamage { character, .. }
            | Self::AddAttackDamage { character, .. }
            | Self::CheatMove { character, .. }
            | Self::Captcha { character, .. }
            | Self::DebugCall { character, .. }
            | Self::Premium { character, .. }
            | Self::Quests { character, .. }
            | Self::UserInventory { character }
            | Self::DestroyItem { character, .. }
            | Self::Hide { character, .. }
            | Self::Spy { character, .. } => Some(*character),
            Self::SpawnMonster { near, .. }
            | Self::KillNpc { near, .. }
            | Self::KillNearest { near, .. } => Some(*near),
            Self::InspectTarget { target } => Some(target.character()),
        }
    }
}

/// The longest text of a row (`game.account_event.detail`).
const DETAIL_CHARS: usize = 200;

/// One row of `game.account_event` for what a GM did (Phase 8 Task 21): of the kind `GmCommand`. Written by
/// `ro-server` (`gm_audit.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmAudit {
    /// The GM's account; `None` for the admin API.
    pub actor: Option<AccountId>,
    /// Whom it was done to; `None` when it named nobody: the row then belongs to the GM.
    pub target: Option<(AccountId, CharacterId)>,
    /// What was done and what came of it.
    pub detail: String,
}

impl GmAudit {
    /// The row of `what` ([`GmCall::audit_text`]) that came to `result`.
    pub fn new(
        actor: Option<AccountId>,
        target: Option<(AccountId, CharacterId)>,
        what: &str,
        result: &str,
    ) -> Self {
        let detail = format!("{what}: {result}");
        Self {
            actor,
            target,
            detail: detail.chars().take(DETAIL_CHARS).collect(),
        }
    }

    /// The account the row belongs to; `None`: there is none, and no row.
    pub fn account(&self) -> Option<AccountId> {
        self.target.map(|(account, _)| account).or(self.actor)
    }
}

impl GmCall {
    /// The call as the audit names it: the RPC and its numbers. Never a name or a text the GM typed
    /// (K125, R-SEC-1); whom it was about stands in the row's own columns.
    pub fn audit_text(&self) -> String {
        let rpc = self.rpc();
        match self {
            Self::SpawnMonster { npc, count, .. } => format!("{rpc} npc {npc} x{count}"),
            Self::KillTarget { all: true, .. } => format!("{rpc} all of its kind"),
            Self::ChangeLevel { level, .. } => format!("{rpc} {level}"),
            Self::ChangeClass { class, .. } => format!("{rpc} {class}"),
            Self::ChangeNation { nation, .. } => format!("{rpc} {}", u8::from(*nation)),
            Self::ChangeRace { race, .. } => format!("{rpc} {race}"),
            Self::ForceDamage { damage, .. } | Self::AddAttackDamage { damage, .. } => {
                format!("{rpc} {damage}")
            }
            Self::GiveItem { item, count, .. } => format!("{rpc} item {item} x{count}"),
            Self::GiveReward { kind, amount, .. } => format!("{rpc} type {kind} x{amount}"),
            Self::UpdateAuthority { authority, .. } => format!("{rpc} {}", u8::from(*authority)),
            Self::Window(call) => format!("{rpc} {}", call.row_number()),
            Self::BagExpansion { index } => format!("{rpc} {index}"),
            Self::Command { name, message } => {
                let name = super::server_command::known(name).unwrap_or("unknown command");
                let numbers = super::server_command::numbers_of(message);
                format!("command {name} {numbers}").trim_end().to_owned()
            }
            _ => rpc.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_belongs_to_whom_it_was_done_to_and_names_nobody() {
        let give = GmCall::GiveItem {
            name: "Kaan".to_owned(),
            item: 389_020_000,
            count: 5,
            plain: true,
        };
        let gm = AccountId(1);
        let row = GmAudit::new(
            Some(gm),
            Some((AccountId(2), CharacterId(20))),
            &give.audit_text(),
            "accepted",
        );
        assert_eq!(row.account(), Some(AccountId(2)));
        assert_eq!(
            row.detail,
            "Server_GmGiveRewardItem item 389020000 x5: accepted"
        );
        let typed = GmCall::Command {
            name: "where".to_owned(),
            message: "Kaan".to_owned(),
        };
        let row = GmAudit::new(Some(gm), None, &typed.audit_text(), &"x".repeat(300));
        assert_eq!(row.account(), Some(gm));
        assert!(row.detail.starts_with("command where: x"), "{}", row.detail);
        assert_eq!(row.detail.chars().count(), DETAIL_CHARS);
        assert_eq!(GmAudit::new(None, None, "notice", "done").account(), None);
    }
}
