//! The punishments of a player (`game.character_punishment`; plan Phase 6 Task 19), loaded with the
//! player: those of its account and those of the character. Every gate asks [`Punishments::forbids`]
//! with the narrowest kind it stands for and the time of the request, so a punishment starts and ends on
//! its own.
//!
//! | Stored kind | Forbids (`docs/phase-8/re-gm.md` P6-R6) |
//! |---|---|
//! | 1 | the login |
//! | 2 | every chat line; 3 only whispers; 4 every line but whispers |
//! | 6 | trades and the merchant; 7 only trades; 8 only the merchant |
//! | 20 | the gifts of events |
//! | 21 | to join or form a party |
//! | 25, 26 | dungeons alone, dungeons with others |
//! | 27, 29 | the Castle Defence War, Sevenfold |
//! | 24 | everything but the login (`guessed`: the client's name is `PunishmentAll`, a ban is kind 1) |
//! | others | the one thing they name |
//!
//! "Merchant" is every way to sell without a trade window: the stall, the hired merchant and the
//! marketplace (`guessed`).
//!
//! **What the client shows** (RE P9-140, `docs/phase-9/re-p9-140-punishment-model.md`): its own English line per
//! kind, built by `GetPunishmentMessage` from the kind and the end ("... disabled. You can't ..." with "Until <end>",
//! or "... currently enabled again." once it is lifted). Kinds 1 and 24 to 29 have no line there, so the notice of
//! a punishment of everything names the kind that was asked for ([`Punishments::notice`]).

use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_protocol::FString;
use ro_protocol::enums::{EPunishmentGroups, EPunishmentTypes as Kind};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::PunishmentDetails;

use crate::server_zone::ServerZone;

/// One punishment of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Punishment {
    /// Its id in the database.
    pub id: i64,
    /// What it forbids.
    pub kind: Kind,
    /// It was given to the whole account.
    pub of_account: bool,
    /// When it starts.
    pub starts_at: Timestamp,
    /// When it ends; `None`: never.
    pub ends_at: Option<Timestamp>,
    /// `AffectIP`, as stored.
    pub affect_ip: bool,
    /// `AffectHardware`, as stored; a machine ban of another account has it.
    pub affect_hardware: bool,
}

impl Punishment {
    /// Whether it holds at `now`: from its start on, and at its end no more.
    pub fn holds(&self, now: Timestamp) -> bool {
        self.starts_at <= now && self.ends_at.is_none_or(|end| now < end)
    }
}

/// The punishments of a player.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Punishments {
    rows: Vec<Punishment>,
}

impl Punishments {
    /// The punishments of the stored `rows`. A kind the client does not know forbids nothing and is
    /// logged as a fault of the data.
    pub fn from_rows(rows: &[PunishmentRow]) -> Self {
        let rows = rows
            .iter()
            .filter_map(|row| {
                let Some(kind) = known_kind(row.kind) else {
                    tracing::error!(
                        punishment_id = row.id,
                        kind = row.kind,
                        "a stored punishment has an unknown kind: it forbids nothing"
                    );
                    return None;
                };
                Some(Punishment {
                    id: row.id,
                    kind,
                    of_account: matches!(row.owner, PunishmentOwner::Account(_)),
                    starts_at: row.starts_at,
                    ends_at: row.ends_at,
                    affect_ip: row.affect_ip,
                    affect_hardware: row.affect_hardware,
                })
            })
            .collect();
        Self { rows }
    }

    /// Every punishment, ended and later ones included.
    pub fn rows(&self) -> &[Punishment] {
        &self.rows
    }

    /// Whether the player is punished with exactly `kind`, or with one that contains it, at `now`.
    pub fn active(&self, kind: Kind, now: Timestamp) -> bool {
        self.rows
            .iter()
            .any(|row| row.holds(now) && contains(row.kind, kind))
    }

    /// Whether the player may not do `what` at `now`.
    pub fn forbids(&self, what: Forbidden, now: Timestamp) -> bool {
        self.active(what.kind(), now)
    }

    /// The punishment that forbids what `kind` names at `now`: of several the one that ends last.
    pub fn forbidding(&self, kind: Kind, now: Timestamp) -> Option<&Punishment> {
        self.rows
            .iter()
            .filter(|row| row.holds(now) && contains(row.kind, kind))
            .max_by_key(|row| (row.ends_at.is_none(), row.ends_at))
    }

    /// `Client_UpdatePunishment`: the client's own line about what is forbidden, with the end. `None` while
    /// nothing forbids it. The client has no line for a punishment of everything, so the kind that was asked
    /// for stands in it. The details are the stored row's (`PunishmentDetails`, RE P9-140
    /// `docs/phase-9/re-p9-140-punishment-model.md`): group, kind, times, `AffectIP` and `AffectHardware`.
    /// `PunishmentParameters` goes empty: the client's message builder (`GetPunishmentMessage`) never reads it,
    /// and our own column holds only the jail's mark. An end of 0 for one without an end is `guessed`. Start and
    /// end are written in the server's local time, as every end of a timed thing (`zone`,
    /// [`crate::server_zone`]; that a punishment is one of them is `guessed`).
    pub fn notice(
        &self,
        kind: Kind,
        now: Timestamp,
        zone: ServerZone,
    ) -> Option<pawn::ClientUpdatePunishmentParams> {
        let row = self.forbidding(kind, now)?;
        let shown = if row.kind == Kind::PunishmentAll {
            kind
        } else {
            row.kind
        };
        let seconds = |at: Timestamp| zone.wire_end(at.as_second());
        Some(pawn::ClientUpdatePunishmentParams {
            punishment_type: Some(shown),
            punishment_details: Some(PunishmentDetails {
                punishment_group: if row.of_account {
                    EPunishmentGroups::Account
                } else {
                    EPunishmentGroups::Character
                },
                punishment_type: shown,
                punishment_start_at: seconds(row.starts_at),
                punishment_end_at: row.ends_at.map_or(0, seconds),
                affect_ip: row.affect_ip,
                affect_hardware: row.affect_hardware,
                punishment_parameters: FString::default(),
            }),
        })
    }

    /// The punishments that silence the player in some channel, whenever they hold: the chat service
    /// gets them at the entry and after each change, with their times.
    pub fn mutes(&self) -> impl Iterator<Item = &Punishment> {
        self.rows.iter().filter(|row| {
            contains(row.kind, Kind::ChatWhisperPunishment)
                || contains(row.kind, Kind::ChatWithoutWhisperPunishment)
        })
    }
}

/// What the gates of this phase ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forbidden {
    /// To log in (the account) or to play the character.
    Login,
    /// To whisper.
    Whisper,
    /// To write any other line: say, yell, global, party, clan, alliance, an item shown in the chat.
    Speech,
    /// To trade with a player.
    Trade,
    /// To open a stall, to hire a merchant, to use the marketplace.
    Merchant,
    /// To join or form a party.
    Party,
    /// To spin the spin board (Phase 7 Task 28).
    Spin,
    /// To get the gifts of events: of a room that ended, and by a ticket of the lucky draw or a kill for the hunting
    /// race. What a dungeon pays belongs to the dungeon (`guessed`).
    EventGift,
    /// To enter a dungeon alone.
    SoloDungeon,
    /// To enter a dungeon with a party, by the pool or with the clan (the clan is `guessed`).
    GroupDungeon,
    /// To enter the Castle Defence War.
    CastleWar,
    /// To enter the Titan War, the Five Clan crystal of Titan's Arena (`PunishmentTitanWar`; that the Titan War is the
    /// Five Clan fight is `guessed` from the arena's name, K394).
    TitanWar,
    /// To enter Sevenfold.
    Sevenfold,
    /// To use a bank: the account's and the Clan Bank (`PunishmentWarehouseBlock`).
    Warehouse,
}

impl Forbidden {
    /// The narrowest kind that forbids it.
    pub fn kind(self) -> Kind {
        match self {
            Self::Login => Kind::LoginPunishment,
            Self::Whisper => Kind::ChatWhisperPunishment,
            Self::Speech => Kind::ChatWithoutWhisperPunishment,
            Self::Trade => Kind::TradePunishment,
            Self::Merchant => Kind::MerchantPunishment,
            Self::Party => Kind::JoinOrCreatePartyPunishment,
            Self::Spin => Kind::SpinPunishment,
            Self::EventGift => Kind::EarnEventGiftPunishment,
            Self::SoloDungeon => Kind::PunishmentSoloDungeon,
            Self::GroupDungeon => Kind::PunishmentGroupDungeon,
            Self::CastleWar => Kind::PunishmentCastleDefenseWar,
            Self::TitanWar => Kind::PunishmentTitanWar,
            Self::Sevenfold => Kind::PunishmentSevenFold,
            Self::Warehouse => Kind::PunishmentWarehouseBlock,
        }
    }
}

/// The kind of a stored code; `None` for one that is no punishment (0, the end mark, an unknown one).
pub fn known_kind(code: i16) -> Option<Kind> {
    let kind = Kind::try_from(u8::try_from(code).ok()?).ok()?;
    (!matches!(kind, Kind::None | Kind::PunishmentMax)).then_some(kind)
}

/// Whether a punishment of the kind `given` forbids what `asked` names.
fn contains(given: Kind, asked: Kind) -> bool {
    given == asked
        || match given {
            Kind::ChatPunishment => matches!(
                asked,
                Kind::ChatWhisperPunishment | Kind::ChatWithoutWhisperPunishment
            ),
            Kind::TradeAndMerchantPunishment => {
                matches!(asked, Kind::TradePunishment | Kind::MerchantPunishment)
            }
            Kind::PunishmentAll => !matches!(asked, Kind::None | Kind::LoginPunishment),
            _ => false,
        }
}
