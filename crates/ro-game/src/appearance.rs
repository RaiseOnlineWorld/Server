//! The appearance requests (plan Phase 4 Task 31; K129; `docs/phase-4/re-appearance.md` B10): the
//! client reports its own display options at the entry and at every toggle, from its saved local
//! settings (`EquipHidingSave`, `MMOGameSetting`), and the server mirrors the hide flags to every
//! client that has the pawn, the owner's included.
//!
//! | c2s | state ([`Display`]) | mirror on the pawn |
//! |---|---|---|
//! | `ServerHideHelmet(ItemId, SlotItem)`: `ItemId` = `Conv_BoolToInt(!IsHelmetHiddden)`, `SlotItem` `Head` | `helmet_hidden` | `MultiCastHideHelmet(ItemId, SlotItem)` |
//! | `HelmetHidingEquip_Server(ItemId, SlotItem)`: `!IsHelmetHiddden_Equip`, `CospHelmet` | `helmet_hidden_equip` | `HelmetHidingEquip_Multicast(ItemId, SlotItem)` |
//! | `ServerhideWing(ItemId)`: `!WingsPublicLocal` (the option hides the wings, despite its name) | `wings_hidden` | `MultiCastHideWing(ItemId)` |
//! | `ServerHideArmor(ItemId, SlotItem)`: the worn costume (`CospBreast`) or armour (`Torso`), 0 to hide it | `armor_hidden` | `MultiCastHideArmor(ItemId, SlotItem)`, the same values |
//! | `ChangeCapeSkinBonusType(NewUsedType)` | `cape_bonus`, the king's only for the king, the skin's only with a clan cape skin (P9-601) | s2c 0x29/0x02 of [`CAPE_SLOT`] (TCP), to the owner and every observer (P11-037) |
//!
//! **Two opposite flags.** The helmet and wings requests and their mirrors say 1 = shown, 0 = hidden
//! (an observer's client sets hidden = (`ItemId` == 0)); the armour request and its mirror carry an
//! item number instead: 0 = hidden, any item = shown. The 0x03 entry's flags say 1 = hidden, as the
//! state here does. Until a request arrives everything is shown.
//!
//! **Evidence.** The client senders and their arguments are the Blueprint bytecode's
//! (`SyncHelmetToServer`, `SyncCospHelmetToServer`, `SyncWingsToServer`, `Set_UI_Position`); the
//! mirrors answer each request on the own pawn's channel and the observers' in the official reference
//! capture (frames 1646, 2238, 2348 after the requests 1612, 2186, 2338; the prototype's
//! `rpc-value-matrix`), each request again, also an unchanged flag. A later viewer reads the flags in
//! the player's 0x03 entry (`is_helmet_hidden`, `is_armor_hidden`, `is_wings_hidden`, `is_helmet_hidden_equip`).
//! The cape's bonus source is answered on TCP: every `ChangeCapeSkinBonusType` of the official recording
//! of 2026-12-26 (24 calls in six zone entries, four per entry) is followed 30 to 115 ms later by one s2c
//! 0x29/0x02 of the cape slot 22 (the worn cape, its durability, the clan cape skin), which the arriving
//! player's observers get too (`docs/phase-11/p11-037-cape-slot-answer.md`; G-P2-29). The client reads
//! the cape skin of that record only for this slot.
//!
//! **Pace (ours).** The official server mirrors every request at once. Here one mirror per kind goes out in
//! [`MIRROR_INTERVAL`], the last value winning ([`Mirrors`]): each is written to every observer, so a
//! changed client could fill their packets with one datagram of toggles. The first change goes out at
//! once, and a client sends each kind once per entry or click.
//!
//! **Memory only (K171).** The client sends the options again at every entry, so the server keeps
//! them for the session and stores nothing. The cape's bonus source is kept and changes no stat (G-P4-90): the
//! official recalc counts the worn cape's own bonuses whatever the source and reads the clan cape skin's row
//! without writing a combat field (`0x145778220`, `docs/phase-3/formulas-attack-defence.md` section 1.1 step 5);
//! every skin bonus of `DT_CloakSkinBonusTable` is 0 and no table holds a king's cape bonus. Its answer goes out
//! at the pace of a mirror kind ([`Mirrors::want_cape`]); the official server answers each call at once.
//!
//! **Refusals.** A flag other than 0 or 1 (`Conv_BoolToInt` makes no other) or a slot other than the
//! sender's constant changes nothing and is answered with nothing (logged). So does an armour the
//! player does not wear in the slot: the official body does not test it (ours, against a changed
//! client that shows others another item).

use std::time::{Duration, Instant};

use ro_protocol::enums::{EquipmentType, SkinUsedBonusType};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use crate::equipment::equipment_slot;
use crate::player::{Display, Player};
use crate::progression::PawnTarget;

/// An appearance request of a player's client (decoded once in `zone::udp_join`).
#[derive(Debug, Clone, PartialEq)]
pub enum AppearanceRpc {
    /// `ServerHideHelmet(ItemId, SlotItem)`.
    Helmet(pawn::ServerHideHelmetParams),
    /// `HelmetHidingEquip_Server(ItemId, SlotItem)`: the costume helmet.
    CostumeHelmet(pawn::HelmetHidingEquipServerParams),
    /// `ServerhideWing(ItemId)`.
    Wings(pawn::ServerhideWingParams),
    /// `ServerHideArmor(ItemId, SlotItem)`.
    Armor(pawn::ServerHideArmorParams),
    /// `ChangeCapeSkinBonusType(NewUsedType)`.
    CapeBonus(pawn::ChangeCapeSkinBonusTypeParams),
}

impl AppearanceRpc {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Helmet(_) => pawn::ServerHideHelmetParams::NAME,
            Self::CostumeHelmet(_) => pawn::HelmetHidingEquipServerParams::NAME,
            Self::Wings(_) => pawn::ServerhideWingParams::NAME,
            Self::Armor(_) => pawn::ServerHideArmorParams::NAME,
            Self::CapeBonus(_) => pawn::ChangeCapeSkinBonusTypeParams::NAME,
        }
    }
}

/// Why an appearance request changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AppearanceRefusal {
    /// The flag is neither 0 nor 1.
    #[error("flag {0} is neither 0 nor 1")]
    NotAFlag(i32),
    /// The slot is not the one the request's sender names.
    #[error("slot {0:?} is not the request's")]
    WrongSlot(EquipmentType),
    /// The player does not wear the item in the slot it names.
    #[error("item {0} is not worn there")]
    NotWorn(i32),
    /// The king's cape bonus of a player that is not the king (P9-601).
    #[error("the king's cape bonus of a player that is not the king")]
    NotKing,
    /// The cape skin's bonus of a player whose clan has no cape skin (P9-601).
    #[error("the cape skin's bonus without a cape skin")]
    NoCapeSkin,
}

/// The mirror of a hide flag, before its pawn is chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum Mirror {
    /// `MultiCastHideHelmet(ItemId, SlotItem)`.
    Helmet(pawn::MultiCastHideHelmetParams),
    /// `HelmetHidingEquip_Multicast(ItemId, SlotItem)`.
    CostumeHelmet(pawn::HelmetHidingEquipMulticastParams),
    /// `MultiCastHideWing(ItemId)`.
    Wings(pawn::MultiCastHideWingParams),
    /// `MultiCastHideArmor(ItemId, SlotItem)`.
    Armor(pawn::MultiCastHideArmorParams),
}

/// The least time between two mirrors of one kind of a player (ours, `docs/phase-3/guessed-values.md`).
pub const MIRROR_INTERVAL: Duration = Duration::from_secs(1);
/// The equipment slot the answer to `ChangeCapeSkinBonusType` names: 22, the cape (catalog
/// `0x29/0x02 cape_skin_id`: read only when the slot is 0x16; P11-037).
pub const CAPE_SLOT: EquipmentType = EquipmentType::CospTattoo;
/// The kinds of [`Mirrors`]: the four flags. The armour and the costume over it are one kind: the client
/// keeps one hidden flag for both slots, so the last request of either is the one that counts.
const MIRROR_KINDS: usize = 4;

/// The mirrors a player's requests asked for and that are not shown yet, by kind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mirrors {
    kinds: [WaitingMirror; MIRROR_KINDS],
    /// A cape answer was asked for since the last one shown.
    cape_wanted: bool,
    /// When the last cape answer was shown.
    cape_shown_at: Option<Instant>,
}

/// One kind's last mirror.
#[derive(Debug, Clone, Default, PartialEq)]
struct WaitingMirror {
    /// The last one asked for since the last one shown.
    wanted: Option<Mirror>,
    shown_at: Option<Instant>,
}

impl Mirrors {
    /// `mirror` is to be shown; it replaces one of its kind that waits.
    pub fn want(&mut self, mirror: Mirror) {
        if let Some(kind) = self.kinds.get_mut(mirror.kind()) {
            kind.wanted = Some(mirror);
        }
    }

    /// The cape slot's s2c 0x29/0x02 is to be shown (the answer to `ChangeCapeSkinBonusType`, P11-037);
    /// requests that wait for one are answered by one.
    pub fn want_cape(&mut self) {
        self.cape_wanted = true;
    }

    /// Whether the cape answer is to be shown at `now`, at most one per [`MIRROR_INTERVAL`]
    /// (`guessed`: the official server answers each call at once); from now on it is shown.
    pub fn cape_due(&mut self, now: Instant) -> bool {
        let waits = self
            .cape_shown_at
            .is_some_and(|at| now.saturating_duration_since(at) < MIRROR_INTERVAL);
        if waits || !self.cape_wanted {
            return false;
        }
        self.cape_wanted = false;
        self.cape_shown_at = Some(now);
        true
    }

    /// The mirrors to show at `now`; from now on they are shown.
    pub fn due(&mut self, now: Instant) -> impl Iterator<Item = Mirror> + '_ {
        self.kinds.iter_mut().filter_map(move |kind| {
            let waits = kind
                .shown_at
                .is_some_and(|at| now.saturating_duration_since(at) < MIRROR_INTERVAL);
            if waits {
                return None;
            }
            let mirror = kind.wanted.take()?;
            kind.shown_at = Some(now);
            Some(mirror)
        })
    }
}

impl Mirror {
    /// Its place in [`Mirrors`].
    fn kind(&self) -> usize {
        match self {
            Self::Helmet(_) => 0,
            Self::CostumeHelmet(_) => 1,
            Self::Wings(_) => 2,
            Self::Armor(_) => 3,
        }
    }

    /// The mirror written on the pawn `on`.
    pub fn on(&self, on: PawnTarget) -> AppearanceCall {
        AppearanceCall {
            on,
            mirror: self.clone(),
        }
    }
}

/// A mirror queued on a player's UDP session in apply, written on the pawn `on` in the replicate
/// phase; each is unreliable as its catalog record says.
#[derive(Debug, Clone, PartialEq)]
pub struct AppearanceCall {
    /// The pawn: the connection's own or an observed player's.
    pub on: PawnTarget,
    /// The record.
    pub mirror: Mirror,
}

impl AppearanceCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self.mirror {
            Mirror::Helmet(_) => pawn::MultiCastHideHelmetParams::NAME,
            Mirror::CostumeHelmet(_) => pawn::HelmetHidingEquipMulticastParams::NAME,
            Mirror::Wings(_) => pawn::MultiCastHideWingParams::NAME,
            Mirror::Armor(_) => pawn::MultiCastHideArmorParams::NAME,
        }
    }
}

/// The flag `Conv_BoolToInt` wrote (an absent integer parameter is 0: the engine does not send a
/// zero parameter).
fn flag(value: Option<i32>) -> Result<bool, AppearanceRefusal> {
    match value.unwrap_or(0) {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(AppearanceRefusal::NotAFlag(other)),
    }
}

/// `slot` when it is `expected` (an absent enum parameter is its value 0).
fn slot(slot: Option<EquipmentType>, expected: EquipmentType) -> Result<(), AppearanceRefusal> {
    let slot = slot.unwrap_or(EquipmentType::Rightear);
    if slot == expected {
        Ok(())
    } else {
        Err(AppearanceRefusal::WrongSlot(slot))
    }
}

impl Player {
    /// The item worn in `slot`.
    fn worn_item(&self, slot: EquipmentType) -> Option<ItemId> {
        let at = equipment_slot(slot)?;
        self.inventory.get(at).map(|held| held.item)
    }

    /// Whether `mirror`, asked for a moment ago, still says what the player wears: an armour taken off
    /// since then is not shown.
    pub fn still_shows(&self, mirror: &Mirror) -> bool {
        match mirror {
            Mirror::Armor(p) => {
                let item = p.item_id.unwrap_or(0);
                item == 0 || p.slot_item.and_then(|slot| self.worn_item(slot)) == Some(ItemId(item))
            }
            Mirror::Helmet(_) | Mirror::CostumeHelmet(_) | Mirror::Wings(_) => true,
        }
    }

    /// Applies the appearance request `rpc` (apply phase): the new display state and the mirror the
    /// player writes of it (none for the cape's bonus: its answer is the TCP record of [`CAPE_SLOT`]).
    ///
    /// # Errors
    /// [`AppearanceRefusal`]; nothing changed.
    pub fn apply_appearance(
        &mut self,
        rpc: &AppearanceRpc,
    ) -> Result<Option<Mirror>, AppearanceRefusal> {
        match rpc {
            AppearanceRpc::Helmet(p) => {
                let shown = flag(p.item_id)?;
                slot(p.slot_item, EquipmentType::Head)?;
                self.display.helmet_hidden = !shown;
                Ok(Some(self.display.helmet_mirror()))
            }
            AppearanceRpc::CostumeHelmet(p) => {
                let shown = flag(p.item_id)?;
                slot(p.slot_item, EquipmentType::CospHelmet)?;
                self.display.helmet_hidden_equip = !shown;
                Ok(Some(self.display.costume_helmet_mirror()))
            }
            AppearanceRpc::Wings(p) => {
                let shown = flag(p.item_id)?;
                self.display.wings_hidden = !shown;
                Ok(Some(self.display.wings_mirror()))
            }
            AppearanceRpc::Armor(p) => {
                let at = p.slot_item.unwrap_or(EquipmentType::Rightear);
                if !matches!(at, EquipmentType::Torso | EquipmentType::CospBreast) {
                    return Err(AppearanceRefusal::WrongSlot(at));
                }
                let item = p.item_id.unwrap_or(0);
                if item != 0 && self.worn_item(at) != Some(ItemId(item)) {
                    return Err(AppearanceRefusal::NotWorn(item));
                }
                self.display.armor_hidden = item == 0;
                Ok(Some(Mirror::Armor(pawn::MultiCastHideArmorParams {
                    item_id: Some(item),
                    slot_item: Some(at),
                })))
            }
            AppearanceRpc::CapeBonus(p) => {
                let kind = p.new_used_type.unwrap_or(SkinUsedBonusType::UseItemBonus);
                // P9-601: a bonus source is kept only when the player has it: the king's for the king (its own
                // title, `guessed`: the titles it hands out are not the king), the skin's for a clan cape skin.
                match kind {
                    SkinUsedBonusType::UseKingBonus
                        if self.king_title != Some(ro_content::KingTitleId::KING) =>
                    {
                        return Err(AppearanceRefusal::NotKing);
                    }
                    SkinUsedBonusType::UseSkinBonus
                        if self.clan_identity().cape == crate::player::tcp_out::CAPE_SKIN_NONE =>
                    {
                        return Err(AppearanceRefusal::NoCapeSkin);
                    }
                    _ => {}
                }
                self.display.cape_bonus = Some(kind);
                Ok(None)
            }
        }
    }
}

impl Display {
    /// `MultiCastHideHelmet`: the helmet shown (1) or hidden (0), on `Head`.
    pub fn helmet_mirror(&self) -> Mirror {
        Mirror::Helmet(pawn::MultiCastHideHelmetParams {
            item_id: Some(i32::from(!self.helmet_hidden)),
            slot_item: Some(EquipmentType::Head),
        })
    }

    /// `HelmetHidingEquip_Multicast`: the costume helmet shown (1) or hidden (0), on `CospHelmet`.
    pub fn costume_helmet_mirror(&self) -> Mirror {
        Mirror::CostumeHelmet(pawn::HelmetHidingEquipMulticastParams {
            item_id: Some(i32::from(!self.helmet_hidden_equip)),
            slot_item: Some(EquipmentType::CospHelmet),
        })
    }

    /// `MultiCastHideWing`: the wings shown (1) or hidden (0).
    pub fn wings_mirror(&self) -> Mirror {
        Mirror::Wings(pawn::MultiCastHideWingParams {
            item_id: Some(i32::from(!self.wings_hidden)),
        })
    }
}
