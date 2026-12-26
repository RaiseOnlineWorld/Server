use super::*;

/// The region of `BP_SpecialSkillArea_C_1` (G-P3-34).
fn castle() -> SkillAreaRegion {
    SkillAreaRegion {
        location_cm: Vec3::new(-21_170.0, 17_530.0, 2120.0),
        rotation: Rotation {
            pitch_deg: 0.0,
            yaw_deg: 0.0,
            roll_deg: 0.0,
        },
        scale: Vec3::new(500.0, 517.427_06, 100.0),
        outline_cm: Vec::new(),
    }
}

/// A region at the origin, 1000 cm long and 100 cm to each side, turned by `rotation`.
fn bar(rotation: Rotation) -> SkillAreaRegion {
    SkillAreaRegion {
        location_cm: Vec3::ZERO,
        rotation,
        scale: Vec3::new(10.0, 2.0, 2.0),
        outline_cm: Vec::new(),
    }
}

fn turned(pitch_deg: f32, yaw_deg: f32, roll_deg: f32) -> Rotation {
    Rotation {
        pitch_deg,
        yaw_deg,
        roll_deg,
    }
}

fn area(region: SkillAreaRegion) -> SkillArea {
    SkillArea::new(
        "/Game/Maps/L_CastleDefenceWar".to_owned(),
        "BP_SpecialSkillArea_C_1".to_owned(),
        region,
        BTreeMap::new(),
    )
    .unwrap()
}

#[test]
fn point_inside_the_spline_box() {
    let area = area(castle());
    for inside in [
        // The middle, and the faces themselves: X -21170 and 28830, Z -2880 and 7120.
        Vec3::new(3830.0, 17_530.0, 2120.0),
        Vec3::new(-21_170.0, 17_530.0, 2120.0),
        Vec3::new(28_830.0, 17_530.0, 2120.0),
        Vec3::new(3830.0, 17_530.0, -2880.0),
        Vec3::new(3830.0, 17_530.0, 7120.0),
        // Y reaches 25871.35 to each side.
        Vec3::new(3830.0, -8341.0, 2120.0),
        Vec3::new(3830.0, 43_401.0, 2120.0),
        // Two opposite corners.
        Vec3::new(-21_170.0, -8341.0, -2880.0),
        Vec3::new(28_830.0, 43_401.0, 7120.0),
    ] {
        assert!(area.contains(inside), "{inside}");
    }
}

#[test]
fn point_outside_the_spline_box() {
    let area = area(castle());
    for outside in [
        Vec3::new(-21_171.0, 17_530.0, 2120.0),
        Vec3::new(28_831.0, 17_530.0, 2120.0),
        Vec3::new(3830.0, -8342.0, 2120.0),
        Vec3::new(3830.0, 43_402.0, 2120.0),
        Vec3::new(3830.0, 17_530.0, -2881.0),
        Vec3::new(3830.0, 17_530.0, 7121.0),
        Vec3::new(f32::NAN, 17_530.0, 2120.0),
        Vec3::new(f32::INFINITY, 17_530.0, 2120.0),
    ] {
        assert!(!area.contains(outside), "{outside}");
    }
}

/// The directions are the engine's: yaw turns X to Y, a positive pitch lifts X, a positive roll takes Z
/// to Y.
#[test]
fn a_turned_actor_turns_its_box() {
    let yawed = area(bar(turned(0.0, 90.0, 0.0)));
    assert!(yawed.contains(Vec3::new(0.0, 900.0, 0.0)));
    assert!(!yawed.contains(Vec3::new(0.0, -900.0, 0.0)));
    assert!(!yawed.contains(Vec3::new(900.0, 0.0, 0.0)));

    let pitched = area(bar(turned(90.0, 0.0, 0.0)));
    assert!(pitched.contains(Vec3::new(0.0, 0.0, 900.0)));
    assert!(!pitched.contains(Vec3::new(0.0, 0.0, -900.0)));

    // A flat box shows a roll: 200 cm to each side, 50 cm up and down.
    let mut flat = bar(turned(0.0, 0.0, 90.0));
    flat.scale = Vec3::new(10.0, 4.0, 1.0);
    let rolled = area(flat);
    assert!(rolled.contains(Vec3::new(500.0, 0.0, 190.0)));
    assert!(!rolled.contains(Vec3::new(500.0, 190.0, 0.0)));

    // 45 degrees: the corner of the old box is outside, the way along the diagonal inside.
    let diagonal = area(bar(turned(0.0, 45.0, 0.0)));
    assert!(diagonal.contains(Vec3::new(700.0, 700.0, 0.0)));
    assert!(!diagonal.contains(Vec3::new(990.0, 0.0, 0.0)));
}

#[test]
fn a_stored_outline_replaces_the_default_spline() {
    let mut region = bar(turned(0.0, 0.0, 0.0));
    region.outline_cm = vec![Vec3::new(20.0, 0.0, 0.0), Vec3::new(-20.0, 0.0, 0.0)];
    let area = area(region);
    assert!(area.contains(Vec3::new(-200.0, 0.0, 0.0)));
    assert!(area.contains(Vec3::new(200.0, 0.0, 0.0)));
    assert!(!area.contains(Vec3::new(201.0, 0.0, 0.0)));
}

#[test]
fn a_region_the_test_cannot_judge_is_refused() {
    let refused = |change: fn(&mut SkillAreaRegion)| {
        let mut region = castle();
        change(&mut region);
        SkillArea::new(String::new(), String::new(), region, BTreeMap::new()).unwrap_err()
    };
    assert_eq!(
        refused(|r| r.outline_cm = vec![Vec3::ZERO, Vec3::new(100.0, 1.0, 0.0)]),
        SkillAreaProblem::NotStraight
    );
    assert_eq!(refused(|r| r.scale.z = 0.0), SkillAreaProblem::ZeroScale);
    assert_eq!(
        refused(|r| r.rotation.yaw_deg = f32::NAN),
        SkillAreaProblem::NotFinite
    );
    assert_eq!(
        refused(|r| r.location_cm.x = f32::INFINITY),
        SkillAreaProblem::NotFinite
    );
}
