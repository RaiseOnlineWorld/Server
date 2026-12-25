//! The zone TCP messages the player writes about itself (R-PROTO-6) and the order of the login
//! burst.
//!
//! Every writer returns the generated message; the transport encodes, frames, compresses and
//! encrypts it ([`framing`] gives each message's catalog frame kind, K94 P3). Every value comes from
//! the [`Player`], the content, the configuration or a catalog fact; nothing is taken from a capture
//! (R-PROTO-9). Fields of server systems that do not exist in Phase 1 (clan, party, rankings,
//! bags, event rooms, server events) carry the catalog's "none" values.

use ro_content::ZoneDefinition;
use ro_net_tcp::Framing;
use ro_protocol::text::AnsiString;
use ro_protocol::{TcpMessage, constants, facts, tcp};
use ro_util::credential::GuidHash;

use super::{ItemSlot, Player, PlayerError};

mod records;
mod self_spawn;

pub use self_spawn::full_skill_bar;

/// Reinterprets an `i64` id fact as the `i32` the wire carries; out of range fails the build.
const fn fact_i32(value: i64) -> i32 {
    assert!(
        value >= i32::MIN as i64 && value <= i32::MAX as i64,
        "fact out of i32 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked by the assert above"
    )]
    let v = value as i32;
    v
}

/// A non-negative `i64` fact as `u8`; out of range fails the build.
pub(super) const fn fact_u8(value: i64) -> u8 {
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

/// A non-negative `i64` fact as `usize`; out of range fails the build.
const fn fact_usize(value: i64) -> usize {
    assert!(value >= 0 && value <= u16::MAX as i64, "fact out of range");
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as usize;
    v
}

/// `tcp.player.id_none` as the wire's `i32`.
const ID_NONE: i32 = fact_i32(facts::TCP_PLAYER_ID_NONE);
/// `tcp.player.id_none` as the wire's `u32` (0xFFFFFFFF, "-1 as i32").
const ID_NONE_U32: u32 = u32::from_le_bytes(ID_NONE.to_le_bytes());
const SELF_SPAWN_FULL: u8 = fact_u8(facts::TCP_ACTOR_SELF_SPAWN_KIND_FULL);
const SELF_SPAWN_COMPACT: u8 = fact_u8(facts::TCP_ACTOR_SELF_SPAWN_KIND_COMPACT);
const EQUIPMENT_RECORDS: usize = fact_usize(facts::TCP_PLAYER_EQUIPMENT_RECORD_COUNT);
const EMPTY_EQUIPMENT_SLOT: i32 = fact_i32(facts::TCP_PLAYER_EMPTY_EQUIPMENT_SLOT_NUMBER);
const INVENTORY_SYNC_GENDER: i32 = fact_i32(facts::TCP_PLAYER_INVENTORY_SYNC_GENDER);
const LOGIN_ACCEPTED: u8 = fact_u8(facts::TCP_LOGIN_RESULT_ACCEPTED);
const DEATH_MATCH_PRESET_EVENT_ID: i32 = fact_i32(facts::TCP_ZONE_INFO_DEATH_MATCH_PRESET_EVENT_ID);
const DEATH_MATCH_CLASS_RESTRICTION: i32 =
    fact_i32(facts::TCP_ZONE_INFO_DEATH_MATCH_CLASS_RESTRICTION);
const ANIM_BREAK_PERCENT: u8 = fact_u8(facts::TCP_ZONE_INFO_ANIM_BREAK_MIN_MONTAGE_PERCENT);
pub(crate) const CLAN_GRADE_NONE: u8 = fact_u8(facts::TCP_PLAYER_CLAN_GRADE_NONE);
pub(crate) const CAPE_SKIN_NONE: u8 = fact_u8(facts::TCP_PLAYER_CAPE_SKIN_NONE);
pub(crate) const PREMIUM_TYPE_NONE: u8 = fact_u8(facts::TCP_PLAYER_PREMIUM_TYPE_NONE);
pub(crate) const PREMIUM_TIME_NONE: i32 = fact_i32(facts::TCP_PLAYER_PREMIUM_TIME_NONE);
/// Event team of a player outside team events (`tcp.player.team_none`).
pub(super) const TEAM_NONE: u8 = fact_u8(facts::TCP_PLAYER_TEAM_NONE);
/// Mount item of a player on foot (`tcp.player.mount_none`).
pub(crate) const MOUNT_NONE: i32 = fact_i32(facts::TCP_PLAYER_MOUNT_NONE);

/// The equipment of a character that wears nothing: `tcp.player.equipment_record_count` empty
/// records (item 0, slot `tcp.player.empty_equipment_slot_number`).
pub fn empty_equipment() -> Vec<ItemSlot> {
    vec![
        ItemSlot {
            slot_number: EMPTY_EQUIPMENT_SLOT,
            ..ItemSlot::default()
        };
        EQUIPMENT_RECORDS
    ]
}

/// The base URLs of the side services the zone announces in 0x35 (configuration, R-ARCH-9; the
/// client connects to exactly these, `socketio.url_source`, G-P1-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocialPorts {
    /// Chat Socket.IO base URL (`https://<host>:<port>/`).
    pub chat_url: String,
    /// Auction Socket.IO base URL.
    pub auction_url: String,
    /// Clan Socket.IO base URL.
    pub clan_url: String,
}

/// Server events that change what 0x35 announces. Phase 1 runs none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ServerEvents {
    /// A deathmatch runs.
    pub death_match: bool,
    /// A snow war runs.
    pub snow_war: bool,
    /// A castle (siege) war runs.
    pub castle_war: bool,
    /// This zone server is the cross-realm global server.
    pub global_server: bool,
}

/// What the login burst needs besides the player.
#[derive(Debug, Clone)]
pub struct BurstContext<'a> {
    /// The zone the player enters.
    pub zone: &'a ZoneDefinition,
    /// Channel number of the instance within the zone, from 1 (the zone name suffix of 0x35,
    /// "Dorion 1"; the rule is guessed, `docs/data/tables/zone_definition.md`).
    pub channel: u16,
    /// The announced side-service URLs.
    pub social: SocialPorts,
    /// Running server events.
    pub events: ServerEvents,
    /// The credential of the UDP login, sent in 0x01 (never logged, R-SEC-1).
    pub guid_hash: GuidHash,
}

/// The messages the server sends right after accepting the zone TCP login, in the order of the
/// first login of capture `zone-20261204-141121-multi` (frames 1078-1490, the reply to c2s 0x01 at
/// frame 1076): 0x01, 0x35/0x01, 0x08/0x01 (MP before item bonuses), 0x12, 0x08/0x00, 0x08/0x01,
/// 0x13/0x02. The capture sends 0x12 ten times with values that are not the character's; the server
/// sends it once with the real weights (K99). The self identity (0x03/0x01 compact), the self state
/// (0x03/0x01 full) and the inventory (0x31/0x01) answer later requests and are written by
/// [`Player::self_identity`], [`Player::self_state`] and [`Player::inventory_sync`].
///
/// The guessed values the player carries (R-PROTO-10) are logged at `debug`, once per burst.
///
/// # Errors
/// [`PlayerError::ZoneMismatch`] when the context's zone is not the player's (0x35 and 0x31 would
/// name different zones), [`PlayerError`] when a value does not fit its field.
pub fn login_burst(
    player: &Player,
    ctx: &BurstContext<'_>,
) -> Result<Vec<TcpMessage>, PlayerError> {
    if ctx.zone.zone_id != player.zone {
        return Err(PlayerError::ZoneMismatch {
            player: player.zone.0,
            announced: ctx.zone.zone_id.0,
        });
    }
    tracing::debug!(
        character_id = player.character.0,
        guessed = ?player.guessed_fields(),
        "login burst uses guessed values"
    );
    Ok(vec![
        TcpMessage::LoginResult(player.login_result_accepted(&ctx.guid_hash)?),
        TcpMessage::ZoneInfo(player.zone_info(ctx.zone, ctx.channel, &ctx.social, ctx.events)?),
        TcpMessage::PartyMemberMpUpdate(player.mana_update_before_items()?),
        TcpMessage::ItemWeightUpdate(player.weight_update()?),
        TcpMessage::PartyMemberHpUpdate(player.health_update()?),
        TcpMessage::PartyMemberMpUpdate(player.mana_update()?),
        TcpMessage::CharStateAttrDelta(player.ability_values()?),
    ])
}

const FRAMING_LOGIN_RESULT: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_LOGIN_RESULT);
const FRAMING_ZONE_INFO: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_ZONE_INFO);
const FRAMING_HP: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBER_HP_UPDATE);
const FRAMING_MP: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_PARTY_MEMBER_MP_UPDATE);
const FRAMING_WEIGHT: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_ITEM_WEIGHT_UPDATE);
const FRAMING_ABILITY: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_CHAR_STATE_ATTR_DELTA);
const FRAMING_SELF_COMPACT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_SPAWN_SELF_COMPACT);
const FRAMING_SELF_FULL: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_SPAWN_SELF_FULL);
const FRAMING_INVENTORY: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_INVENTORY_FULL_SYNC);
const FRAMING_ACTOR_STATE_DELTA: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_STATE_DELTA);
const FRAMING_STEALTH_SKILL_NOTICE: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_STEALTH_SKILL_NOTICE);
const FRAMING_ACTOR_INIT_TRANSFORM: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_INIT_TRANSFORM);
const FRAMING_COMPACT_REMOTE_LIST: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_SPAWN_COMPACT_REMOTE_LIST);
const FRAMING_EQUIP_VISUAL: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_EQUIP_ITEM_VISUAL_MULTICAST);
const FRAMING_POSITION_BROADCAST: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_POSITION_SMOOTHSYNC_BROADCAST);
const FRAMING_MAX_WALK_SPEED: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_MAX_WALK_SPEED_SET);
const FRAMING_TOWN_TELEPORT_REJECT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_TOWN_TELEPORT_REJECT);
const FRAMING_WRITE_LOG: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_WRITE_LOG_FROM_SERVER);
const FRAMING_MOVE_RESULT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_INVENTORY_MOVE_STACK_RESULT);
const FRAMING_INVENTORY_REFRESH: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_INVENTORY_REFRESH);
const FRAMING_EQUIP_RESULT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_EQUIP_ITEM_RESULT);
const FRAMING_UNEQUIP_RESULT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_UNEQUIP_ITEM_RESULT);
const FRAMING_DURABILITY_SELF: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ITEM_DURABILITY_UPDATE_SELF);
const FRAMING_DURABILITY_ACTOR: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ITEM_DURABILITY_UPDATE_ACTOR);
const FRAMING_CHANGE_MOUNT: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_PLAYER_CHANGE_MOUNT);
const FRAMING_HELPER_START: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_PLAYER_HELPER_START_RESULT);
const FRAMING_CHAT_ITEM_LINK: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_CHAT_ITEM_LINK);
const FRAMING_RUNE_FAILURE: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_RUNE_SOCKET_RESULT_FAILURE);
const FRAMING_RUNE_SUCCESS: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_RUNE_SOCKET_RESULT_SUCCESS);
const FRAMING_MERCHANT_STATE: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_MERCHANT_STATE_UPDATE);

/// The catalog frame kind (K94 P3) of a message the player writes; `None` for any other message.
pub fn framing(msg: &TcpMessage) -> Option<Framing> {
    match msg {
        TcpMessage::LoginResult(_) => Some(FRAMING_LOGIN_RESULT),
        TcpMessage::ZoneInfo(_) => Some(FRAMING_ZONE_INFO),
        TcpMessage::PartyMemberHpUpdate(_) => Some(FRAMING_HP),
        TcpMessage::PartyMemberMpUpdate(_) => Some(FRAMING_MP),
        TcpMessage::ItemWeightUpdate(_) => Some(FRAMING_WEIGHT),
        TcpMessage::CharStateAttrDelta(_) => Some(FRAMING_ABILITY),
        TcpMessage::ActorSpawnSelfCompact(_) => Some(FRAMING_SELF_COMPACT),
        TcpMessage::ActorSpawnSelfFull(_) => Some(FRAMING_SELF_FULL),
        TcpMessage::InventoryFullSync(_) => Some(FRAMING_INVENTORY),
        TcpMessage::ActorStateDelta(_) => Some(FRAMING_ACTOR_STATE_DELTA),
        TcpMessage::StealthSkillNotice(_) => Some(FRAMING_STEALTH_SKILL_NOTICE),
        TcpMessage::ActorInitTransform(_) => Some(FRAMING_ACTOR_INIT_TRANSFORM),
        TcpMessage::ActorSpawnCompactRemoteList(_) => Some(FRAMING_COMPACT_REMOTE_LIST),
        TcpMessage::EquipItemVisualMulticast(_) => Some(FRAMING_EQUIP_VISUAL),
        TcpMessage::PositionSmoothsyncBroadcast(_) => Some(FRAMING_POSITION_BROADCAST),
        TcpMessage::ActorMaxWalkSpeedSet(_) => Some(FRAMING_MAX_WALK_SPEED),
        TcpMessage::TownTeleportReject(_) => Some(FRAMING_TOWN_TELEPORT_REJECT),
        TcpMessage::WriteLogFromServer(_) => Some(FRAMING_WRITE_LOG),
        TcpMessage::InventoryMoveStackResult(_) => Some(FRAMING_MOVE_RESULT),
        TcpMessage::InventoryRefresh(_) => Some(FRAMING_INVENTORY_REFRESH),
        TcpMessage::EquipItemResult(_) => Some(FRAMING_EQUIP_RESULT),
        TcpMessage::UnequipItemResult(_) => Some(FRAMING_UNEQUIP_RESULT),
        TcpMessage::ItemDurabilityUpdateSelf(_) => Some(FRAMING_DURABILITY_SELF),
        TcpMessage::ItemDurabilityUpdateActor(_) => Some(FRAMING_DURABILITY_ACTOR),
        TcpMessage::PlayerChangeMount(_) => Some(FRAMING_CHANGE_MOUNT),
        TcpMessage::PlayerHelperStartResult(_) => Some(FRAMING_HELPER_START),
        TcpMessage::ChatItemLink(_) => Some(FRAMING_CHAT_ITEM_LINK),
        TcpMessage::RuneSocketResultFailure(_) => Some(FRAMING_RUNE_FAILURE),
        TcpMessage::RuneSocketResultSuccess(_) => Some(FRAMING_RUNE_SUCCESS),
        TcpMessage::ActorMerchantStateUpdate(_) => Some(FRAMING_MERCHANT_STATE),
        _ => None,
    }
}

fn ascii(text: &str, field: &'static str) -> Result<AnsiString, PlayerError> {
    AnsiString::from_ascii(text).ok_or(PlayerError::NotAscii(field))
}

fn fit<T: TryFrom<S>, S>(value: S, field: &'static str) -> Result<T, PlayerError> {
    T::try_from(value).map_err(|_| PlayerError::OutOfRange(field))
}

/// A total the client stores as an `int32`, as its record carries it: the same bits. A negative one
/// (an item that lowers a stat, or damaged data) never keeps the record from being written.
fn int32(value: i32) -> u32 {
    u32::from_le_bytes(value.to_le_bytes())
}

/// A packed colour column (`i32`, as HTTP and the table store it) as the wire's ARGB `u32`.
fn argb(value: i32) -> u32 {
    u32::from_le_bytes(value.to_le_bytes())
}

/// Four bytes as the little-endian `i32` word of the 0x03 equipment records.
fn word(bytes: [u8; 4]) -> i32 {
    i32::from_le_bytes(bytes)
}

/// One `RuinSlotDetails` of a 0x31 list element: the lists share the layout but each has its own
/// generated type per rune.
macro_rules! rune_record {
    ($rty:ident, $slot:expr, $i:expr) => {{
        let rune = &$slot.runes[$i];
        tcp::$rty {
            is_slot_empty: rune.is_empty,
            is_slot_open: rune.is_open,
            slot_type: rune.kind,
            align_hole_after_slot_type: [$slot.fill.after_rune_kind[$i]],
            slot_value: rune.value,
            limited_slot: rune.limited,
            ruin_flag: rune.flag,
            align_hole_after_ruin_flag: $slot.fill.after_rune_flag[$i],
            ruin_expiration_time: rune.expiration_time,
        }
    }};
}

/// Builds one 0x31 list element type from an [`ItemSlot`]: the inventory and bank lists have the
/// same layout but one generated type each.
macro_rules! list_record {
    ($fn_name:ident, $ty:ident, $r1:ident, $r2:ident, $r3:ident, $r4:ident) => {
        fn $fn_name(slot: &ItemSlot) -> tcp::$ty {
            tcp::$ty {
                item_num: slot.item_num,
                amount: slot.amount,
                slot_number: slot.slot_number,
                duration: slot.duration,
                remaining_rental_time: slot.remaining_rental_time,
                expiration_time: slot.expiration_time,
                ruin_slot1: rune_record!($r1, slot, 0),
                ruin_slot2: rune_record!($r2, slot, 1),
                ruin_slot3: rune_record!($r3, slot, 2),
                ruin_slot4: rune_record!($r4, slot, 3),
                serial_num: slot.serial,
                item_flag: slot.flag,
                align_hole_tail: slot.fill.tail,
            }
        }
    };
}

list_record!(
    inventory_record,
    InventoryFullSyncInventoryList,
    InventoryFullSyncInventoryListRuinSlot1,
    InventoryFullSyncInventoryListRuinSlot2,
    InventoryFullSyncInventoryListRuinSlot3,
    InventoryFullSyncInventoryListRuinSlot4
);
list_record!(
    bag_record,
    InventoryFullSyncBagsList,
    InventoryFullSyncBagsListRuinSlot1,
    InventoryFullSyncBagsListRuinSlot2,
    InventoryFullSyncBagsListRuinSlot3,
    InventoryFullSyncBagsListRuinSlot4
);
list_record!(
    bank_record,
    InventoryFullSyncBankInventoryList,
    InventoryFullSyncBankInventoryListRuinSlot1,
    InventoryFullSyncBankInventoryListRuinSlot2,
    InventoryFullSyncBankInventoryListRuinSlot3,
    InventoryFullSyncBankInventoryListRuinSlot4
);
