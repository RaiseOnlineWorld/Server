//! The appearance of a creation request against the creator's lists of the race
//! (`docs/phase-1/character-values.md`, prototype `data/character-creation-rules.json` `appearance`).
//!
//! - `SkinColorIndex`, `EyeIndex`, `HairIndex`: a position of the race's `Skin_Color`, `Eye_Texture`,
//!   `Hair_Mesh` list (`content.race_appearance_option`; the hair index is stored only when `Hair_Mesh`
//!   has it). `TattoImageIdxHead`: 255 (no tattoo) or a position of the race's tattoos.
//! - Morph sliders (`MorfArray`, 123 bytes, one int8 per `EMorfKey` position): each byte lies within
//!   the client's own bounds, the union of the `_00` and `_01` limits of `content.morph_slider_limit`
//!   (user decision K105, amending K65 25-A; peer RE A8 item 6), widened to what the creator's random
//!   and preset buttons can produce (`content.morph_random_limit`: each table's range and preset value;
//!   user answer G-P2-21, 2026-12-10, guessed). The client stores `FTrunc(slider * 10)`, so the byte
//!   range of a position is `trunc(min * 10) ..= trunc(max * 10)` computed the same way, and a preset
//!   value adds `trunc(default * 10)`. A position without any limit (`Tip1` to `Tip10` and the last
//!   slot, morph_slider_limit.md open question 2) is not checked: no bound is known.
//! - `MaskScalar`, `FadeDistance`: any value of their byte (K65 25-A; K105 names the morph sliders).
//!   The array length is enforced.
//! - Colours: any `int32` (opaque packed `FColor`, never range-checked by the client; stored and echoed).

use ro_db::{Appearance, MORPH_ARRAY_LEN};
use ro_protocol::enums::EMorfKey;

use super::CreateRejection;
use crate::{AppearanceList, AppearanceTable, Race};

/// The client stores a morph slider as `FTrunc(value * 10)` (`PlayerSkinActor` `SavedPlayerConvert`,
/// prototype rules `appearance.MorfArray.byteEncoding`).
const MORPH_SLIDER_SCALE: f64 = 10.0;

/// `TattoImageIdxHead` of a character without a head tattoo.
pub const NO_TATTOO: i16 = 255;
/// Largest value of a byte column (`character_*_check`: 0 to 255).
const BYTE_MAX: i16 = 255;

fn out_of_range(field: &'static str) -> CreateRejection {
    CreateRejection::AppearanceOutOfRange { field }
}

fn in_list(index: i16, positions: impl IntoIterator<Item = i32>) -> bool {
    positions.into_iter().any(|p| p == i32::from(index))
}

/// Checks `appearance` against the lists of `race`; the first field out of range is named.
pub fn validate_appearance(
    race: Race,
    appearance: &Appearance,
    lists: &AppearanceTable,
) -> Result<(), CreateRejection> {
    let indexed = [
        (
            "skin_color_index",
            appearance.skin_color_index,
            AppearanceList::SkinColor,
        ),
        (
            "eye_index",
            appearance.eye_index,
            AppearanceList::EyeTexture,
        ),
        (
            "hair_index",
            appearance.hair_index,
            AppearanceList::HairMesh,
        ),
    ];
    for (field, index, list) in indexed {
        if !in_list(index, lists.options(race, list).iter().map(|o| o.position)) {
            return Err(out_of_range(field));
        }
    }
    let tattoo = appearance.head_tattoo_image_index;
    if tattoo != NO_TATTOO && !in_list(tattoo, lists.tattoos(race).iter().map(|t| t.position)) {
        return Err(out_of_range("head_tattoo_image_index"));
    }
    for (field, value) in [
        ("mask_scalar", appearance.mask_scalar),
        ("fade_distance", appearance.fade_distance),
    ] {
        if !(0..=BYTE_MAX).contains(&value) {
            return Err(out_of_range(field));
        }
    }
    if appearance.morph_array.len() != MORPH_ARRAY_LEN {
        return Err(out_of_range("morph_array"));
    }
    if !morph_within_bounds(&appearance.morph_array, lists) {
        return Err(out_of_range("morph_array"));
    }
    Ok(())
}

/// The stored int8 of a slider value at a limit, as the client computes it.
#[allow(
    clippy::cast_possible_truncation,
    reason = "FTrunc of the client; the limits are a few units, the cast saturates"
)]
fn slider_byte(limit: f32) -> i32 {
    (f64::from(limit) * MORPH_SLIDER_SCALE).trunc() as i32
}

/// Every byte of `morph` within the union of the bounds of its position: the slider bounds (K105)
/// and the creator's random ranges and preset values (G-P2-21).
fn morph_within_bounds(morph: &[u8], lists: &AppearanceTable) -> bool {
    let mut bounds: [Option<(i32, i32)>; MORPH_ARRAY_LEN] = [None; MORPH_ARRAY_LEN];
    let mut widen = |index: EMorfKey, low: i32, high: i32| {
        if let Some(slot) = bounds.get_mut(usize::from(u8::from(index))) {
            *slot = Some(slot.map_or((low, high), |(l, h)| (l.min(low), h.max(high))));
        }
    };
    for limit in lists.all_morph_limits() {
        widen(
            limit.morph_index,
            slider_byte(limit.minimum_value),
            slider_byte(limit.maximum_value),
        );
    }
    for value in lists.all_creator_values() {
        let preset = slider_byte(value.default_value);
        widen(
            value.morph_index,
            slider_byte(value.minimum_value).min(preset),
            slider_byte(value.maximum_value).max(preset),
        );
    }
    morph.iter().zip(bounds).all(|(byte, bound)| {
        bound
            .is_none_or(|(low, high)| (low..=high).contains(&i32::from(i8::from_ne_bytes([*byte]))))
    })
}
