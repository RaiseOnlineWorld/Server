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

/// The position a list starts with: the creator's first choice (`guessed` for a list the race lacks).
const FIRST_POSITION: i16 = 0;
/// A morph slider at its default: `DefauldValue` is 0.0 in every `morph_slider_limit` row, and the creator's actor
/// starts `MorfDefineArray` as 123 zero bytes (`PlayerSkinActor` `UserConstructionScript`).
const DEFAULT_MORPH_BYTE: u8 = 0;
/// `MaskScalar` of the creator before a choice: its slider's default 1.6 stored as `FTrunc(value * 10)`
/// (`UMG_Cosmetic` `SliderEyelashScaler.SliderDefaultValue`; prototype `data/character-creation-rules.json`).
pub const DEFAULT_MASK_SCALAR: i16 = 16;
/// `FadeDistance` of the creator before a choice: its slider's default 0.1, stored the same way
/// (`SliderEyelashDistance.SliderDefaultValue`).
pub const DEFAULT_FADE_DISTANCE: i16 = 1;

/// The look a character of `race` is given back after a gender change (K411 (14); F 31017, F 17293: the look is not
/// chosen, a default one is given): what the creator shows before any choice. The first position of the race's skin
/// colour, eye and hair lists, no head tattoo, every morph slider at its default and the creator's mask scalar and
/// fade distance. The colours stay those of `current`: the creator's first colours are not traced. Which fields the
/// official server resets is not known (RE-3.3): the set is `guessed`.
pub fn default_appearance(race: Race, lists: &AppearanceTable, current: &Appearance) -> Appearance {
    let first = |list: AppearanceList| {
        lists
            .options(race, list)
            .first()
            .and_then(|option| i16::try_from(option.position).ok())
            .unwrap_or(FIRST_POSITION)
    };
    Appearance {
        skin_color_index: first(AppearanceList::SkinColor),
        eye_index: first(AppearanceList::EyeTexture),
        hair_index: first(AppearanceList::HairMesh),
        head_tattoo_image_index: NO_TATTOO,
        mask_scalar: DEFAULT_MASK_SCALAR,
        fade_distance: DEFAULT_FADE_DISTANCE,
        morph_array: vec![DEFAULT_MORPH_BYTE; MORPH_ARRAY_LEN],
        ..current.clone()
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppearanceOption;

    fn option(position: i32) -> AppearanceOption {
        AppearanceOption {
            position,
            color: None,
            asset_path: None,
        }
    }

    fn chosen() -> Appearance {
        Appearance {
            skin_color_index: 3,
            eye_index: 4,
            hair_index: 5,
            hair_color: -11,
            eye_color: -12,
            lip_edge_color: -13,
            lip_center_color: -14,
            eye_shadow_color: -15,
            eyelash_color: -16,
            head_tattoo_image_index: 2,
            tattoo_color: -17,
            mask_scalar: 40,
            fade_distance: 30,
            morph_array: vec![7; MORPH_ARRAY_LEN],
        }
    }

    /// K411 (14): the indices go to the first position of the new race's lists, the tattoo, the sliders, the mask
    /// scalar and the fade distance to the creator's start; the colours stay.
    #[test]
    fn the_default_look_is_the_creators_start_with_the_colours_kept() {
        let race = Race::OrcWarriorFemale;
        let lists = AppearanceTable::new(
            vec![
                (race, AppearanceList::SkinColor, option(1)),
                (race, AppearanceList::SkinColor, option(2)),
                (race, AppearanceList::EyeTexture, option(0)),
                (race, AppearanceList::HairMesh, option(6)),
                (Race::OrcWarriorMale, AppearanceList::EyeTexture, option(9)),
            ],
            vec![],
            vec![],
            vec![],
        );
        let before = chosen();
        let after = default_appearance(race, &lists, &before);
        assert_ne!(after, before, "vacuum guard");
        assert_eq!(
            (after.skin_color_index, after.eye_index, after.hair_index),
            (1, 0, 6)
        );
        assert_eq!(after.head_tattoo_image_index, NO_TATTOO);
        assert_eq!((after.mask_scalar, after.fade_distance), (16, 1));
        assert_eq!(after.morph_array, [0; MORPH_ARRAY_LEN]);
        let colours = |a: &Appearance| {
            [
                a.hair_color,
                a.eye_color,
                a.lip_edge_color,
                a.lip_center_color,
                a.eye_shadow_color,
                a.eyelash_color,
                a.tattoo_color,
            ]
        };
        assert_eq!(colours(&after), colours(&before));
    }

    /// A list the race lacks starts at position 0.
    #[test]
    fn a_race_without_lists_starts_at_the_first_position() {
        let after = default_appearance(
            Race::HumanWarriorMale,
            &AppearanceTable::default(),
            &chosen(),
        );
        assert_eq!(
            (after.skin_color_index, after.eye_index, after.hair_index),
            (0, 0, 0)
        );
    }
}
