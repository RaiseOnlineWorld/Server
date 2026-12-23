//! Riding and summoning (module [`super`]): what the landing of a summon skill does, the mounted
//! speed the movement check judges with, and the record of the mount.
//!
//! **The speed** (K96, K98 O-4). The client's movement component, at every change of `IsMount`,
//! writes the mount's `DT_MountInfoDB.Speed` as the run speed and adds the mount bonus of the sets,
//! `Speed × m_IncreaseMountSpeed × 0.01`, when a global switch is on (`0x1456B5620`,
//! `0x1456A8F10`, the bonus body `0x14578B8B0`, Ghidra; verified). The server's model takes the
//! mount's speed as the run base and the mode `EWalkType::Mound` (the client's "movement mode 3" of
//! the 0x33 handler). The switch `0x14BEEB69A` was not read: a rider is judged against the upper
//! bound `Speed × (100 + bonus) / 100` ([`SpeedModifiers::mount_bonus_percent`], set by every stat
//! recalc), which an honest client meets whether the switch is on or off.

use ro_content::{Content, MagicId, MountTable};
use ro_protocol::enums::EWalkType;
use ro_protocol::tcp::PlayerChangeMount;
use ro_util::ItemId;

use super::{AnimalKind, entry_of_skill};
use crate::effect::Effect;
use crate::movement::{MountSpeed, ON_FOOT, SpeedModifiers};
use crate::player::Player;
use crate::unit::PlayerId;

/// The effect of a landing of the summon skill `skill` of `kind` cast by `owner` (arena id `id`) at
/// `now_unix_s`: ride the entry's mount, or summon its pet; a cast of the mount ridden ends the ride
/// (observed), one of another mount changes to it (guessed: the capture holds one mount only). While a
/// pet is out, any pet's skill dismisses it and calls none (observed, 5 of 5 with another pet's skill,
/// capture 2026-12-22). `None` when the owner holds no living entry of the skill.
pub fn summon(
    owner: &Player,
    id: PlayerId,
    kind: AnimalKind,
    skill: MagicId,
    content: &Content,
    now_unix_s: i64,
) -> Option<Effect> {
    let (entry, summon) = entry_of_skill(owner, content, skill, now_unix_s)?;
    if summon.kind != kind {
        return None;
    }
    let item = entry.item;
    Some(match kind {
        AnimalKind::Mount => Effect::SetMount {
            player: id,
            mount: (owner.activity.mount_item != item.0).then_some(item),
        },
        AnimalKind::Pet => Effect::SetPet {
            player: id,
            pet: owner.animals.pet.is_none().then_some(item),
        },
        // Nothing to ride or to call: [`plays`].
        AnimalKind::Emote => return None,
    })
}

/// Whether `owner` holds a living entry of the emote skill `skill`.
pub fn plays(owner: &Player, skill: MagicId, content: &Content, now_unix_s: i64) -> bool {
    entry_of_skill(owner, content, skill, now_unix_s)
        .is_some_and(|(_, summon)| summon.kind == AnimalKind::Emote)
}

/// The ridden mount of `player`, `None` on foot.
pub fn ridden(player: &Player) -> Option<ItemId> {
    (player.activity.mount_item > 0).then_some(ItemId(player.activity.mount_item))
}

/// The speed modifiers of `player` riding `mount` (`None`: on foot), from its current ones (module
/// documentation): the mount's speed and the mode `Mound`, or back to running; the sets' mount bonus
/// is the recalc's.
pub fn modifiers(player: &Player, mount: Option<ItemId>, mounts: &MountTable) -> SpeedModifiers {
    let mut modifiers = player.unit.speed;
    modifiers.mount = mount.map(|item| MountSpeed::of(mounts, item));
    modifiers.walk_type = match (mount, modifiers.walk_type) {
        (Some(_), _) => EWalkType::Mound,
        (None, EWalkType::Mound) => ON_FOOT,
        (None, other) => other,
    };
    modifiers.mount_bonus_percent = mount_bonus(player);
    modifiers
}

/// The sets' mount bonus of `player` as a percent: the recalc's `m_IncreaseMountSpeed`, 0 for a
/// value below 0 (the sets hold 0..50).
pub fn mount_bonus(player: &Player) -> u16 {
    u16::try_from(player.derived.gear.set.mount_speed).unwrap_or(0)
}

impl Player {
    /// s2c 0x33 `player_change_mount` (R-PROTO-6): the ridden mount's item number, 0 on foot
    /// (`tcp.player.mount_none`; ≤ 0 dismounts), and the player's actor id.
    pub fn change_mount(&self) -> PlayerChangeMount {
        PlayerChangeMount {
            mount_id: self.activity.mount_item,
            actor_id: self.actor_id.get(),
        }
    }
}
