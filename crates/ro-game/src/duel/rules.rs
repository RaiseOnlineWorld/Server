//! Who may duel, and where (module [`crate::duel`]). The refusals are the client's own nine texts
//! (`PVPDuelError`, shown by `OnClinetSendMessageType`).

use glam::Vec3;
use ro_content::ZoneDefinition;
pub use ro_protocol::enums::PvpDuelError as DuelRefusal;
use ro_protocol::enums::RoomType;

use super::DuelRules;

/// A player as the checks read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Duellist {
    /// Where it stands.
    pub position: Vec3,
    /// Its HP.
    pub health: i32,
    /// Dead, or taken by something else: a trade, a stall, gathering, a transfer, its own leave.
    pub taken: bool,
    /// It is in a duel or its stake window already.
    pub duelling: bool,
    /// It fought a moment ago ([`DuelRules::calm`]), or is under spawn protection.
    pub fighting: bool,
}

/// Why no duel starts in `zone`. Duels are possible everywhere but on the nation-war maps (official patch
/// notes, `docs/research/web/2026-12-22-open-rules.md`) and in the rooms of events and dungeons
/// (`PvpDualEventMapError`); which flags of the zone say so is `guessed`.
pub fn zone_refuses(zone: &ZoneDefinition) -> Option<DuelRefusal> {
    let room = zone.room_type != RoomType::None
        || zone.is_event_zone
        || zone.event_room_type.is_some()
        || zone.dungeon_type.is_some();
    if room {
        Some(DuelRefusal::PvpDualEventMapError)
    } else if zone.is_war_zone || zone.is_player_kill_zone || zone.is_player_kill_event_zone {
        Some(DuelRefusal::PvpDualDisabledZone)
    } else {
        None
    }
}

/// Whether `a` and `b` may duel now: the same check at the question, at the answer and at the start.
///
/// # Errors
/// The refusal the client shows.
pub fn check(a: &Duellist, b: &Duellist, rules: &DuelRules) -> Result<(), DuelRefusal> {
    if a.taken || b.taken {
        return Err(DuelRefusal::PvpDualShopOrDeadError);
    }
    if a.position.distance(b.position) >= rules.ask_range_cm {
        return Err(DuelRefusal::PvpDualFar);
    }
    if a.duelling || b.duelling {
        return Err(DuelRefusal::PvpDualalready);
    }
    if a.health < rules.minimum_health || b.health < rules.minimum_health {
        return Err(DuelRefusal::PvpDualHpLimit);
    }
    if a.fighting || b.fighting {
        return Err(DuelRefusal::PvpDualStateError);
    }
    Ok(())
}
