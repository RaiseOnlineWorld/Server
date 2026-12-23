//! Unit tests of the loader's value helpers: the catalog enums, the colours and the coordinates.

use ro_protocol::enums::EMorfKey;

use super::*;
use crate::Nation;

#[test]
fn enum_value_converts_catalog_members() {
    let nation: Nation = enum_value("class_start", "nation", 2_i32).unwrap();
    assert_eq!(nation, Nation::Elmorad);
    let key: EMorfKey = enum_value("morph_slider_limit", "morph_index", 0_i16).unwrap();
    assert_eq!(key, EMorfKey::AbdomenDepth);
}

#[test]
fn enum_value_refuses_numbers_outside_the_catalog_enum() {
    // 4 is no Nation member, 256 and -1 are no u8 at all.
    for value in [4_i64, 256, -1, i64::from(i32::MAX)] {
        let err = enum_value::<Nation>("class_start", "nation", value).unwrap_err();
        assert!(
            matches!(
                err,
                ContentError::InvalidValue {
                    table: "class_start",
                    column: "nation",
                    value: InvalidValue::Number(v),
                } if v == value
            ),
            "{err}"
        );
    }
}

#[test]
fn a_colour_is_all_four_channels_or_none() {
    assert_eq!(
        linear_color(Some(0.5), Some(0.25), Some(0.125), Some(1.0)).unwrap(),
        Some(LinearColor {
            red: 0.5,
            green: 0.25,
            blue: 0.125,
            alpha: 1.0,
        })
    );
    assert_eq!(linear_color(None, None, None, None).unwrap(), None);
    for partial in [
        (Some(0.5), None, None, None),
        (None, None, None, Some(1.0)),
        (Some(0.5), Some(0.5), Some(0.5), None),
    ] {
        let err = linear_color(partial.0, partial.1, partial.2, partial.3).unwrap_err();
        assert_eq!(
            err.to_string(),
            "content.race_appearance_option.color_red: invalid value \"a colour with some channels null\""
        );
    }
}

#[test]
fn coordinates_are_rounded_to_the_nearest_f32() {
    assert_eq!(
        vector(-103_610.45, -2891.3936, -56.871857),
        Vec3::new(-103_610.45, -2891.3936, -56.871857)
    );
    assert_eq!(coordinate(0.1), 0.1_f32);
}
