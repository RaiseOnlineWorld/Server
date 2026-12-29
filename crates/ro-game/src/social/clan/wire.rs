//! The clan on the zone connection: the requests of a client, and what it is told.
//!
//! | When | Whom | Record |
//! |---|---|---|
//! | the clan, the rank, the name, the grade, the cape or the alliance of a player changed | the player and everyone who sees it | s2c 0x27/0x17 |
//! | a player appears | who sees it | its identity record (s2c 0x03/0x06), with the same values |
//! | a player is invited | the player | `Client_ClanInvite` |
//! | it answered | who invited it | `Client_AtanPlayerNotify` |
//! | somebody joined, left, was removed, became an assistant or stopped being one | the clan | s2c 0x27/0x15 with the client's own kinds 8 to 15 |
//! | battle points were given to the clan, or not | the giver | `ClinetPlayerClanDoneteNP` |
//! | the Clan Bank | who has it open, or wants to | [`super::bank_desk`] |
//! | the notice or the name changed | the clan | `Client_UpdateClanNotice`, `Client_ClanNameChangeInfo` |
//!
//! None of these was ever captured; the texts, the window and "no invitation" (-1) are `guessed`. The three
//! invitation fields of 0x27/0x17 stay empty: the popup is the RPC, as the client's server body has it
//! (`docs/phase-4/re-blueprint-server-bodies.md`).

use ro_protocol::enums::{
    ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType, Eclanyetki,
};
use ro_protocol::rpcs::mmo_player_state_c as state;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::{ClanMembershipSet, WriteLogFromServer};
use ro_protocol::text::{AnsiString, Utf8String};
use ro_protocol::{FString, TcpMessage};
use ro_util::CharacterId;

use super::MemberRef;
use super::bank_desk::BankRequest;
use crate::player::Player;
use crate::social::SocialRefusal;
use ro_db::clan::{ClanAuthority, ClanState};

/// No clan, no alliance, no invitation (`tcp.player.id_none`; the last two `guessed`).
const NONE: i32 = -1;

/// What a client asks about its clan. Ids and names are what it says: the owner looks them up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanRequest {
    /// c2s 0x27/0x16: a new clan with this name and description. The window founds over the clan socket;
    /// this older way has the same checks.
    Create {
        /// The name.
        name: String,
        /// `MOTD`.
        description: String,
    },
    /// c2s 0x27/0x18.
    Disband,
    /// c2s 0x27/0x19.
    Leave,
    /// c2s 0x27/0x20.
    Leader(i32),
    /// c2s 0x27/0x22, `Server_InviteClanMember`, `ServerStatePartyInviteClan`.
    Invite(i32),
    /// c2s 0x27/0x21, `Server_ClanInviteAccepted`: who invited.
    Accept(i32),
    /// c2s 0x27/0x23, `Server_ClanInviteRejected`: who invited.
    Decline(i32),
    /// c2s 0x27/0x24 (by name): the member leaves the clan.
    Kick(MemberRef),
    /// `Server_ClanMemberRemoved(RemovedPlayerId)`: the clan PvP window drops the player `RemovedPlayerId`
    /// from its roster (R20, `docs/phase-9/re-r20-clanmemberremoved-vs-clankick.md`: only `ClanPVP_C` sends
    /// it, from a row's checkbox). It expels nobody from the clan; the real kick and leave are the clan
    /// socket's `kick` and `quit-clan`.
    PvpRosterRemove(i32),
    /// c2s 0x27/0x25.
    Assistant {
        /// Who.
        name: String,
        /// Whether it becomes one.
        on: bool,
    },
    /// c2s 0x27/0x26: battle points for the clan.
    Donate(i32),
    /// `Server_UpdateClanNotice`.
    Notice(String),
    /// `Server_ClanNameChangeRequest`.
    Rename(String),
    /// The four calls of the Clan Bank ([`super::bank_desk`]).
    Bank(BankRequest),
    /// `ServerGetGuildMemberInfo`: the clan window asks for the members.
    Members,
}

impl ClanRequest {
    /// Whether `msg` is a clan request with readable texts.
    pub(crate) fn is_one(msg: &TcpMessage) -> bool {
        Self::of_tcp(msg).is_some()
    }

    /// The clan request in `msg`; `None` for another message, and for a text that is no UTF-8.
    pub(crate) fn of_tcp(msg: &TcpMessage) -> Option<Self> {
        let text = |text: &Utf8String| text.to_str().ok().map(str::to_owned);
        Some(match msg {
            TcpMessage::ClanCreate(r) => Self::Create {
                name: text(&r.new_clan_name)?,
                description: text(&r.motd)?,
            },
            TcpMessage::ClanDisband(_) => Self::Disband,
            TcpMessage::ClanLeave(_) => Self::Leave,
            TcpMessage::ClanChangeLeader(r) => Self::Leader(r.new_leader_id),
            TcpMessage::ClanInvite(r) => Self::Invite(r.target_player_id),
            TcpMessage::ClanInviteAccept(r) => Self::Accept(r.leader_player_id),
            TcpMessage::ClanInviteDecline(r) => Self::Decline(r.leader_player_id),
            TcpMessage::ClanKickMember(r) => {
                Self::Kick(MemberRef::Name(text(&r.target_player_name)?))
            }
            TcpMessage::ClanSetAssistant(r) => Self::Assistant {
                name: text(&r.target_player_name)?,
                on: !r.is_remove,
            },
            TcpMessage::ClanDonateNp(r) => Self::Donate(r.donate_np),
            _ => return None,
        })
    }
}

/// A clan call to one client.
#[derive(Debug, Clone, PartialEq)]
pub enum ClanCall {
    /// The invitation popup, on the pawn.
    Invite(pawn::ClientClanInviteParams),
    /// The answer to the own invitation, on the pawn.
    Answered(pawn::ClientAtanPlayerNotifyParams),
    /// The end of a donation of battle points, on the pawn.
    Donated(pawn::ClinetPlayerClanDoneteNpParams),
    /// The notice of the day, on the social component.
    Notice(social::ClientUpdateClanNoticeParams),
    /// A new notice was refused, on the social component.
    NoticeError(social::ClientUpdateClanNoticeErrorParams),
    /// A rename with the rename item was refused, on the social component.
    RenameRefused(social::ClientClanNameChangeResultParams),
    /// The clan's new name, on the social component.
    Renamed(social::ClientClanNameChangeInfoParams),
    /// The clan's cape, on the own pawn.
    Cape(pawn::ClientClanCapeSkinUpdateParams),
    /// The clan's grade, on the own pawn.
    Grade(pawn::ClientClanGradeUpdateParams),
    /// The Clan Bank is open, on the own pawn as all of the following ([`super::bank_desk`]).
    BankList(Box<pawn::ClientSendClanBankaListParams>),
    /// An operation of the Clan Bank was carried out.
    BankMoved(Box<pawn::ClientSendClanBankaIslemParams>),
    /// The end of an operation with items.
    BankResult(pawn::ClientClanBankaIslemResultParams),
    /// The end of an operation with coins.
    BankCoins(pawn::ClientSendClanBankaGoldIslemParams),
    /// Somebody else has the bank open.
    BankInUse(pawn::ClientClanBankaInUseParams),
    /// The server closed the bank.
    BankClosed(pawn::ClientClanBankaClosedByServerParams),
    /// Slots of the open bank changed.
    BankChanged(Box<pawn::ClientClanBankaChangedParams>),
    /// The members of the clan, on the social component (`ClinetGetGuildMemberInfo`).
    Members(Box<social::ClinetGetGuildMemberInfoParams>),
    /// What the clan gives the player now (`Client_UpdateClanBonusses`).
    Bonuses(Box<pawn::ClientUpdateClanBonussesParams>),
}

/// `Client_UpdateClanBonusses`: the bonuses of `running` that count at `now_unix_s`, in the client's
/// `ClanBuffBonuses` fields ([`crate::player::stats::ClanBonuses`] names the field of each), with the moment
/// as `LastUpdateTime` and the next end of one of them as `NextUpdateTime` (0 without one); the client
/// compares the two to skip a call it has seen (P9-047, `docs/phase-9/re-p9-phase6-sweep-batch15.md` (7)).
/// The times are the server's local time ([`crate::server_zone`]). The fields no bonus of ours fills stay 0.
pub(crate) fn bonuses(
    running: &[crate::player::stats::RunningBonus],
    now_unix_s: i64,
    zone: crate::server_zone::ServerZone,
) -> ClanCall {
    let (on, next) = crate::player::stats::clan::running_at(running, now_unix_s);
    let at = |unix_s: Option<i64>| ro_protocol::ue::DateTime {
        ticks: unix_s
            .and_then(|s| {
                zone.wire_s(s)
                    .checked_mul(TICKS_PER_SECOND)?
                    .checked_add(ro_protocol::facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS)
            })
            .unwrap_or(0),
    };
    let shown = ro_protocol::structs::ClanBuffBonuses {
        xp_bonus_value: 0,
        xp_bonus_percent: i32::from(on.experience_percent),
        gold_bonus_value: 0,
        gold_bonus_percent: i32::from(on.gold_percent),
        physical_def_bonus_value: on.physical_defence,
        physical_def_bonus_percent: on.physical_defence_percent,
        resist_bonus_value: on.resistance,
        resist_bonus_percent: 0,
        battle_point_bonus_value: on.battle_points,
        battle_point_bonus_percent: 0,
        monster_ap_bonus_value: 0,
        monster_ap_bonus_percent: on.monster_attack_percent,
        monster_def_bonus_value: 0,
        monster_def_bonus_percent: on.monster_defence_percent,
        dex_stat_bonus_value: on.dexterity,
        dex_stat_bonus_percent: 0,
        str_stat_bonus_value: on.strength,
        str_stat_bonus_percent: 0,
        mp_stat_bonus_value: on.magic,
        mp_stat_bonus_percent: 0,
        max_mana_bonus_value: on.max_mana,
        max_mana_bonus_percent: 0,
        max_hp_bonus_value: on.max_health,
        max_hp_bonus_percent: 0,
        market_discount_bonus_value: 0,
        market_discount_bonus_percent: i32::from(on.discount_percent),
        last_update_time: at(Some(now_unix_s)),
        next_update_time: at(next),
    };
    ClanCall::Bonuses(Box::new(pawn::ClientUpdateClanBonussesParams {
        bonuses: Some(shown),
    }))
}

/// `FDateTime` ticks in a second.
const TICKS_PER_SECOND: i64 = ro_protocol::facts::UDP_DATE_TIME_TICKS_PER_MS * 1_000;

/// The popup of the invitation of `by`, called `name`.
pub(crate) fn invite(by: CharacterId, name: &str) -> Option<ClanCall> {
    Some(ClanCall::Invite(pawn::ClientClanInviteParams {
        clan_atan_player_id: Some(i32::try_from(by.0).ok()?),
        clan_atan_player_name: Some(FString::new(name)),
    }))
}

/// `ClinetClanInvite(NameLeader, NameClan)` of an invitation by the leader called `leader` into the clan called
/// `clan` (RE `docs/phase-9/re-g10-clan-rpcs.md`: the client's `OnClinetClanInvite` feeds the invitation popup with
/// the two names, no ids). **Nothing sends it:** the popup is [`invite`]'s `Client_ClanInvite`, which the client's
/// server body sends (`docs/phase-4/re-blueprint-server-bodies.md`); a second popup would show the invitation twice,
/// and when the official server sends this record is not known.
pub fn invite_by_names(leader: &str, clan: &str) -> state::ClinetClanInviteParams {
    state::ClinetClanInviteParams {
        name_leader: Some(FString::new(leader)),
        name_clan: Some(FString::new(clan)),
    }
}

/// What the owner of a pawn is told of its clan's cape and grade beside s2c 0x27/0x17, which every observer
/// gets with both values: these two raise the client's own events of the pawn. Nothing for a value that is
/// as before.
pub(crate) fn looks(before: &ClanIdentity, now: &ClanIdentity) -> Vec<ClanCall> {
    let cape =
        (before.cape != now.cape).then_some(ClanCall::Cape(pawn::ClientClanCapeSkinUpdateParams {
            n_cape_skin_id: Some(now.cape),
        }));
    let grade =
        (before.grade != now.grade).then_some(ClanCall::Grade(pawn::ClientClanGradeUpdateParams {
            n_clan_grade: Some(now.grade),
        }));
    cape.into_iter().chain(grade).collect()
}

/// `who` answered the invitation.
pub(crate) fn answered(who: CharacterId, accepted: bool) -> Option<ClanCall> {
    Some(ClanCall::Answered(pawn::ClientAtanPlayerNotifyParams {
        target_player_id: Some(i32::try_from(who.0).ok()?),
        is_accepted: accepted,
    }))
}

/// A donation of `amount` battle points ended; `left` is what the giver has now.
pub(crate) fn donated(done: bool, left: i64, amount: i64) -> ClanCall {
    let fit = |value: i64| Some(i32::try_from(value).unwrap_or(i32::MAX));
    ClanCall::Donated(pawn::ClinetPlayerClanDoneteNpParams {
        donete: done,
        new_loyalty_total: fit(left),
        value_donete_np: fit(amount),
    })
}

/// `Client_UpdateClanNoticeError.errCode` of a refused notice: the client's `OnUpdateClanNoticeError` switch logs
/// 1 "There are unacceptable characters in the text!", 2 "You must be a clan leader to change the announcement.",
/// 3 "You have entered an announcement that is the same as the active announcement." and nothing for 0
/// (matrix-86 #71, `docs/phase-9/re-matrix86-g-ssc-leftovers.md` Q4). A refusal without a code of its own (a
/// busy server, for example) stays a line of the chat window.
pub(crate) fn notice_error_code(reason: SocialRefusal) -> Option<u8> {
    match reason {
        // `check_text`: a control character, or a text longer than the clan's limit.
        SocialRefusal::Invalid => Some(NOTICE_BAD_TEXT),
        SocialRefusal::NotAllowed | SocialRefusal::NoClan => Some(NOTICE_NOT_LEADER),
        SocialRefusal::SameNotice => Some(NOTICE_SAME),
        _ => None,
    }
}

/// `errCode` 1: the text has characters the server does not take.
pub(crate) const NOTICE_BAD_TEXT: u8 = 1;
/// `errCode` 2: the player may not change the notice.
pub(crate) const NOTICE_NOT_LEADER: u8 = 2;
/// `errCode` 3: the notice is the one in force.
pub(crate) const NOTICE_SAME: u8 = 3;

/// A refused notice, with the client's code.
pub(crate) fn notice_error(code: u8) -> ClanCall {
    ClanCall::NoticeError(social::ClientUpdateClanNoticeErrorParams {
        err_code: Some(code),
    })
}

/// `Client_ClanNameChangeResult.iResultCode` of a refused rename. The client's `OnClanNameChangeResult` switch
/// has the cases 1 to 4 and the texts "The clan name length must be in range 4 - 25 characters!", "This clan is not
/// exists. Please Re-login game.", "This clan name is already using." and "Clan name change error ({err})"; which
/// case logs which text is read from the order of the jumps, not byte-proven (matrix-86 #65,
/// `docs/phase-9/re-matrix86-g-ssc-leftovers.md` Q4), so the binding is `guessed`.
pub(crate) fn rename_error_code(reason: SocialRefusal) -> i32 {
    match reason {
        SocialRefusal::BadName => RENAME_BAD_LENGTH,
        SocialRefusal::NoSuchClan | SocialRefusal::NoClan => RENAME_NO_CLAN,
        SocialRefusal::NameTaken => RENAME_TAKEN,
        _ => RENAME_OTHER,
    }
}

/// `iResultCode` 1: the name's length (`guessed` binding).
pub(crate) const RENAME_BAD_LENGTH: i32 = 1;
/// `iResultCode` 2: the clan does not exist (`guessed` binding).
pub(crate) const RENAME_NO_CLAN: i32 = 2;
/// `iResultCode` 3: the name is taken (`guessed` binding).
pub(crate) const RENAME_TAKEN: i32 = 3;
/// `iResultCode` 4: any other refusal; the client shows the code (`guessed` binding).
pub(crate) const RENAME_OTHER: i32 = 4;
/// `UsedCouponSlot` of a refused rename: no rename item was used (`guessed`).
pub(crate) const NO_COUPON_SLOT: i32 = -1;

/// A refused rename with the client's code. The client logs only the code's text; the name is left empty
/// (`guessed`).
pub(crate) fn rename_refused(code: i32) -> ClanCall {
    ClanCall::RenameRefused(social::ClientClanNameChangeResultParams {
        i_result_code: Some(code),
        new_clan_name: Some(FString::new("")),
        used_coupon_slot: Some(NO_COUPON_SLOT),
    })
}

/// The notice of the day.
pub(crate) fn notice(text: &str) -> ClanCall {
    ClanCall::Notice(social::ClientUpdateClanNoticeParams {
        new_notice: Some(FString::new(text)),
    })
}

/// `ClinetGetGuildMemberInfo`: the members of `state`, those of `playing` in the game, and the clan's two point
/// pools and grade (P6-R6, K292). `Points` is the clan's ranking points: no clan ranking is kept before Phase 7,
/// so 0 (`guessed`); `ClanPointFund` the battle points the members donated (`/guildDonatePoint`, `guessed`);
/// `Flag` the grade the clan stores (`EClanTypeFlag`, a plain byte on the wire, P6-R6b). The times are written
/// as the clan socket writes them (`guessed`); a value beyond its field is its field's limit.
pub(crate) fn members(state: &ClanState, playing: &[CharacterId]) -> ClanCall {
    let clan = &state.clan;
    let wide =
        |value: i64| i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX });
    let byte = |value: i32| u8::try_from(value).unwrap_or(u8::MAX);
    let line =
        |row: &ro_db::clan::ClanMemberRow| ro_protocol::structs::ClanMembersStructClinetInfo {
            player_id: wide(row.character.0),
            player_name: FString::new(&row.name),
            player_class: byte(row.class),
            player_level: byte(row.level),
            player_awake_level: byte(row.awake_level),
            player_yetki: rank(row.authority),
            is_online: playing.contains(&row.character),
            n_clan_id: clan.id.0,
            created_at: FString::new(&row.joined_at.to_string()),
            last_login: FString::new(
                &row.logged_out_at
                    .map(|at| at.to_string())
                    .unwrap_or_default(),
            ),
            donated_bp: wide(row.donated.battle_points),
            donated_cash_point: wide(row.donated.cash),
            donated_gold: wide(row.donated.gold),
        };
    ClanCall::Members(Box::new(social::ClinetGetGuildMemberInfoParams {
        guild_members: Some(state.members.iter().map(line).collect()),
        points: Some(NO_RANKING_POINTS),
        clan_point_fund: Some(wide(clan.balances.battle_points)),
        guild_info_flag: Some(u8::try_from(clan.type_flag).unwrap_or(0)),
    }))
}

/// The clan's ranking points before Phase 7 keeps a ranking (`guessed`).
const NO_RANKING_POINTS: i32 = 0;

/// The client's rank of a member.
fn rank(authority: ClanAuthority) -> Eclanyetki {
    match authority {
        ClanAuthority::Leader => Eclanyetki::Leader,
        ClanAuthority::Assistant => Eclanyetki::Assistant,
        ClanAuthority::Member => Eclanyetki::Member,
    }
}

/// The clan's new name.
pub(crate) fn renamed(name: &str) -> ClanCall {
    ClanCall::Renamed(social::ClientClanNameChangeInfoParams {
        new_clan_name: Some(FString::new(name)),
    })
}

/// A line of the clan about the player `name`.
pub(crate) fn line(kind: EPlayerStateMessageType, name: &str) -> TcpMessage {
    TcpMessage::WriteLogFromServer(WriteLogFromServer {
        message_type: kind,
        log_text: name.into(),
        system_message_type: u8::from(ENativeSystemMessageType::Guid),
        reset_pvp: false,
        log_window_type_group: u8::from(ELogWindowTypeGroup::System),
    })
}

/// The clan of a player as its identity records carry it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClanIdentity {
    /// -1 without a clan.
    pub id: i32,
    pub authority: Eclanyetki,
    pub name: Vec<u8>,
    /// 0 without a clan.
    pub grade: u8,
    pub cape: u8,
    /// The clan that leads the alliance, -1 without one.
    pub alliance: i32,
}

impl ClanIdentity {
    /// The name in a compact identity record.
    pub fn ansi_name(&self) -> AnsiString {
        AnsiString::from_bytes(self.name.clone())
    }
}

impl Player {
    /// The clan of the player for its identity records.
    pub(crate) fn clan_identity(&self) -> ClanIdentity {
        let none = crate::player::tcp_out::CAPE_SKIN_NONE;
        let Some(tag) = &self.clan else {
            return ClanIdentity {
                id: NONE,
                authority: Eclanyetki::None,
                name: Vec::new(),
                grade: crate::player::tcp_out::CLAN_GRADE_NONE,
                cape: none,
                alliance: NONE,
            };
        };
        let small = |value: i16| u8::try_from(value).ok();
        ClanIdentity {
            id: tag.id.0,
            authority: rank(tag.authority),
            name: tag.name.clone().into_bytes(),
            grade: small(tag.grade).unwrap_or(0),
            cape: tag.cape.and_then(small).unwrap_or(none),
            alliance: tag.alliance.map_or(NONE, |clan| clan.0),
        }
    }

    /// s2c 0x27/0x17: the clan of the player for itself and for who sees it.
    pub(crate) fn clan_membership(&self) -> TcpMessage {
        let clan = self.clan_identity();
        TcpMessage::ClanMembershipSet(ClanMembershipSet {
            actor_id: self.actor_id.get(),
            clan_id: clan.id,
            clan_authority: clan.authority,
            clan_name: Utf8String::from_bytes(clan.name),
            pending_guild_invite_id: NONE,
            pending_guild_invite_player_id: NONE,
            pending_guild_invite_player_ses_id: NONE,
            player_clan_grade: clan.grade,
            player_cape_skin_id: clan.cape,
            clan_alliance_id: clan.alliance,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pawn_is_told_only_what_is_new() {
        let old = ClanIdentity {
            id: 3,
            authority: Eclanyetki::Member,
            name: Vec::new(),
            grade: 1,
            cape: 0,
            alliance: NONE,
        };
        let dressed = ClanIdentity {
            cape: 184,
            ..old.clone()
        };
        let grown = ClanIdentity {
            grade: 2,
            ..dressed.clone()
        };
        assert!(looks(&old, &old).is_empty());
        let [ClanCall::Cape(cape)] = &looks(&old, &dressed)[..] else {
            panic!("the cape alone");
        };
        assert_eq!(cape.n_cape_skin_id, Some(184));
        let [ClanCall::Grade(grade)] = &looks(&dressed, &grown)[..] else {
            panic!("the grade alone");
        };
        assert_eq!(grade.n_clan_grade, Some(2));
        assert_eq!(looks(&old, &grown).len(), 2);
    }

    /// `Client_UpdateClanBonusses` carries the bonuses running at `now` in the client's fields, the moment as
    /// `LastUpdateTime` and the next end as `NextUpdateTime` (P9-047: the client compares the two), in the
    /// server's local time; an ended bonus counts no more.
    // covers: rpc:ModularPlayerCharacter_C.Client_UpdateClanBonusses
    #[test]
    fn the_clan_bonuses_are_the_running_ones_with_their_next_end() {
        use crate::player::stats::{ClanBonuses, RunningBonus};
        use crate::server_zone::ServerZone;
        use ro_protocol::enums::EExternalBonusTypes as Kind;
        let zone = ServerZone::from_hours(3).unwrap_or_default();
        let bonus = |kind, value, ends_at| RunningBonus {
            bonuses: ClanBonuses::of(kind, value).unwrap_or_default(),
            ends_at,
        };
        let now = 1_800_000_000;
        let running = [
            bonus(Kind::MonsterXp, 5, None),
            bonus(Kind::StrStat, 3, Some(now + 600)),
            bonus(Kind::DiscountMarketplace, 10, Some(now + 60)),
            bonus(Kind::MaxHpBonus, 500, Some(now - 1)),
        ];
        let ClanCall::Bonuses(call) = bonuses(&running, now, zone) else {
            panic!("the bonus call");
        };
        let Some(shown) = call.bonuses else {
            panic!("the bonuses");
        };
        assert_eq!(
            (
                shown.xp_bonus_percent,
                shown.str_stat_bonus_value,
                shown.market_discount_bonus_percent,
                shown.max_hp_bonus_value
            ),
            (5, 3, 10, 0)
        );
        let ticks = |unix_s: i64| (unix_s + 3 * 3600) * 10_000_000 + 621_355_968_000_000_000;
        assert_eq!(shown.last_update_time.ticks, ticks(now));
        assert_eq!(shown.next_update_time.ticks, ticks(now + 60));
        let ClanCall::Bonuses(none) = bonuses(&[], now, zone) else {
            panic!("the bonus call");
        };
        let Some(none) = none.bonuses else {
            panic!("the bonuses");
        };
        assert_eq!((none.xp_bonus_percent, none.next_update_time.ticks), (0, 0));
    }

    /// `ClinetGetGuildMemberInfo` carries each member as the clan holds it, the playing ones online, the donated
    /// battle points as the fund and the stored grade as the plain byte `Flag` (P6-R6, P6-R6b, K292); a value
    /// beyond its field is the field's limit.
    // covers: rpc:SocialSystemComponent_C.ClinetGetGuildMemberInfo
    #[test]
    fn the_member_list_is_the_clan_as_it_holds_it() {
        use jiff::Timestamp;
        use ro_db::clan::{Balances, ClanMemberRow, ClanRow, Recruitment};
        use ro_util::ClanId;
        let at = |second| Timestamp::from_second(second).unwrap_or(Timestamp::UNIX_EPOCH);
        let member = |id, authority, name: &str| ClanMemberRow {
            character: CharacterId(id),
            authority,
            joined_at: at(1_700_000_000),
            donated: Balances::default(),
            name: name.to_owned(),
            class: 105,
            level: 61,
            awake_level: 2,
            logged_out_at: None,
        };
        let mut away = member(11, ClanAuthority::Member, "Bora");
        away.logged_out_at = Some(at(1_700_000_500));
        away.level = 300;
        away.donated = Balances {
            battle_points: 40,
            gold: i64::from(i32::MAX) + 1,
            cash: 3,
            ..Balances::default()
        };
        let state = ClanState {
            clan: ClanRow {
                id: ClanId(7),
                name: "Wolves".to_owned(),
                nation: 1,
                type_flag: 3,
                grade: 2,
                notice: String::new(),
                recruitment: Recruitment::default(),
                symbol: 0,
                leader: CharacterId(10),
                cape_id: None,
                alliance_parent: None,
                alliance_left_at: None,
                balances: Balances {
                    battle_points: 900,
                    gold: 5,
                    ..Balances::default()
                },
                premium_ends_at: None,
                is_premium_nation_change_used: false,
                created_at: at(1_600_000_000),
                name_changed_at: None,
                pending_name: None,
                pending_name_at: None,
            },
            members: vec![member(10, ClanAuthority::Leader, "Arin"), away],
            applications: Vec::new(),
            buildings: Vec::new(),
            materials: Vec::new(),
            bank: Vec::new(),
        };
        let ClanCall::Members(call) = members(&state, &[CharacterId(10)]) else {
            panic!("the member call");
        };
        assert_eq!(call.points, Some(0));
        assert_eq!(call.clan_point_fund, Some(900));
        assert_eq!(call.guild_info_flag, Some(3));
        let rows = call.guild_members.unwrap_or_default();
        let leader = &rows[0];
        assert_eq!((leader.player_id, leader.n_clan_id), (10, 7));
        assert_eq!(leader.player_name, FString::new("Arin"));
        assert_eq!(
            (leader.player_yetki, leader.is_online),
            (Eclanyetki::Leader, true)
        );
        assert_eq!(
            (
                leader.player_class,
                leader.player_level,
                leader.player_awake_level
            ),
            (105, 61, 2)
        );
        let text = |at: Timestamp| FString::new(&at.to_string());
        assert_eq!(leader.created_at, text(at(1_700_000_000)));
        assert_eq!(leader.last_login, FString::new(""));
        let away = &rows[1];
        assert_eq!(
            (away.player_yetki, away.is_online),
            (Eclanyetki::Member, false)
        );
        assert_eq!(away.player_level, u8::MAX);
        assert_eq!(away.last_login, text(at(1_700_000_500)));
        assert_eq!(
            (away.donated_bp, away.donated_cash_point, away.donated_gold),
            (40, 3, i32::MAX)
        );
        assert_eq!(rows.len(), 2);
    }

    /// `ClinetPlayerClanDoneteNP` tells the giver whether its battle points went to the clan, what it has now
    /// and what it gave; a number beyond its field is the field's limit.
    // covers: rpc:ModularPlayerCharacter_C.ClinetPlayerClanDoneteNP
    #[test]
    fn a_gift_of_battle_points_tells_the_giver_how_it_ended() {
        let ClanCall::Donated(given) = donated(true, 200, 300) else {
            panic!("the gift call");
        };
        let expected = pawn::ClinetPlayerClanDoneteNpParams {
            donete: true,
            new_loyalty_total: Some(200),
            value_donete_np: Some(300),
        };
        assert_eq!(given, expected);
        let ClanCall::Donated(kept) = donated(false, i64::from(i32::MAX) + 1, 300) else {
            panic!("the gift call");
        };
        let expected = pawn::ClinetPlayerClanDoneteNpParams {
            donete: false,
            new_loyalty_total: Some(i32::MAX),
            value_donete_np: Some(300),
        };
        assert_eq!(kept, expected);
    }
}
