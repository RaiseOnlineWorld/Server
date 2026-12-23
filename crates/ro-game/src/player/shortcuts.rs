//! The skill-bar save (UDP RPC 304 `ModularPlayerCharacter_C.ServerSaveShortCut`, gap G-P1-34):
//! the client sends its whole bar when the player edits it; the server checks it against the
//! client's limits and the magic table and keeps it for the next save (R-PROTO-7: never trusted).
//!
//! The bar is the client's `SkillShortCutDb` array of `SKILLSHOTCUT` (peer RE
//! `.superpowers/sdd/phase-1/peer-re-movement-skillbar.md` section 2): at most 80 entries, bar 0–7,
//! slot 0–9. An entry with `SkillNo` 0 is an empty slot: the official s2c 0x31 sends the 80 entries
//! with 0 for the empty ones (reference capture frame 1552); that the client's save uses the same
//! value is guessed until a live save is logged (`docs/phase-2/guessed-values.md`).

use ro_content::MagicTable;
use ro_db::{CharacterShortcut, SKILLBAR_BARS, SKILLBAR_SLOTS};
use ro_protocol::rpcs::modular_player_character_c::ServerSaveShortCutParams;

use super::{SKILL_BAR_MAX, SkillShortcut};

/// `SkillNo` of an empty slot (official s2c 0x31; the c2s use is guessed, module documentation).
pub const EMPTY_SKILL_NO: i32 = 0;

/// Why a skill-bar save is refused; a refused save changes nothing (R-SEC-3).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShortcutError {
    /// More entries than the client holds.
    #[error("{0} entries, more than the {SKILL_BAR_MAX} of the client")]
    TooMany(usize),
    /// A bar or slot outside the client's 8 bars of 10 slots.
    #[error("bar {column} slot {slot} is outside the bars and slots")]
    OutOfRange {
        /// `Colum` as sent.
        column: u8,
        /// `slot` as sent.
        slot: u8,
    },
    /// Two entries for one bar and slot.
    #[error("bar {column} slot {slot} is sent twice")]
    Duplicate {
        /// `Colum` as sent.
        column: u8,
        /// `slot` as sent.
        slot: u8,
    },
    /// A `SkillNo` that is neither empty nor a magic of the build.
    #[error("bar {column} slot {slot} holds {skill}, which is no magic")]
    UnknownMagic {
        /// `Colum` as sent.
        column: u8,
        /// `slot` as sent.
        slot: u8,
        /// `SkillNo` as sent.
        skill: i32,
    },
}

/// The bar of a skill-bar save: the filled entries, ordered by bar and slot (an empty slot has no
/// entry, like the storage). A parameter the client did not send is the empty array (Unreal sends
/// no zero parameter), so it clears the bar.
///
/// # Errors
/// [`ShortcutError`] for more than 80 entries, a bar or slot outside the client's, a bar and slot
/// sent twice, or a `SkillNo` that is neither 0 nor in `magic`.
pub fn decode_shortcuts(
    rpc: &ServerSaveShortCutParams,
    magic: &MagicTable,
) -> Result<Vec<SkillShortcut>, ShortcutError> {
    let entries = rpc.skill_short_cut.as_deref().unwrap_or_default();
    if entries.len() > SKILL_BAR_MAX {
        return Err(ShortcutError::TooMany(entries.len()));
    }
    let mut seen: Vec<(u8, u8)> = Vec::with_capacity(entries.len());
    let mut bar = Vec::with_capacity(entries.len());
    for entry in entries {
        let (column, slot) = (entry.colum, entry.slot);
        if i16::from(column) >= SKILLBAR_BARS || i16::from(slot) >= SKILLBAR_SLOTS {
            return Err(ShortcutError::OutOfRange { column, slot });
        }
        if seen.contains(&(column, slot)) {
            return Err(ShortcutError::Duplicate { column, slot });
        }
        seen.push((column, slot));
        if entry.skill_no == EMPTY_SKILL_NO {
            continue;
        }
        if !magic.contains(entry.skill_no) {
            return Err(ShortcutError::UnknownMagic {
                column,
                slot,
                skill: entry.skill_no,
            });
        }
        bar.push(SkillShortcut {
            column,
            slot,
            fill: [0, 0],
            skill: entry.skill_no,
        });
    }
    bar.sort_by_key(|s| (s.column, s.slot));
    Ok(bar)
}

/// The stored rows of a bar (`game.character_skillbar`).
pub fn shortcut_rows(bar: &[SkillShortcut]) -> Vec<CharacterShortcut> {
    bar.iter()
        .map(|s| CharacterShortcut {
            bar: i16::from(s.column),
            slot: i16::from(s.slot),
            magic_id: s.skill,
        })
        .collect()
}
