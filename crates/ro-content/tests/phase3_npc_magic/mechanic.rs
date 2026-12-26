//! The mechanic settings (`content.mechanic_setting`, D-7).

use super::*;

#[tokio::test]
async fn mechanic_keys_are_the_seeded_ones() {
    // The migrations seed every key of MechanicKey and nothing else (content 0020, 0023, 0024,
    // 0025, 0026, 0027, 0028).
    let db = empty().await;
    let pool = db.pool();
    let keys: Vec<String> =
        sqlx::query_scalar("SELECT setting_key FROM content.mechanic_setting ORDER BY setting_key")
            .fetch_all(pool)
            .await
            .unwrap();
    let mut known: Vec<&str> = MechanicKey::ALL.iter().map(|k| k.name()).collect();
    known.extend(EventSettingKey::all().map(EventSettingKey::name));
    known.sort_unstable();
    assert_eq!(keys, known);
    let c = load_content(pool).await.unwrap();
    // Phase 7, content 0540: every seeded value is the one the code names.
    assert_eq!(c.event_settings, EventSettings::seeded());
    let m = &c.mechanics;
    assert_eq!(m.ms(MsKey::CombatRecentDamageWindowMs), 3000);
    assert_eq!(
        m.get(MechanicKey::CombatRecentDamageWindowMs).status,
        ValueStatus::Verified
    );
    assert_eq!(m.ms(MsKey::ChannelChangeCombatWindowMs), 3000);
    assert_eq!(
        m.get(MechanicKey::ChannelChangeCombatWindowMs).status,
        ValueStatus::Guessed
    );
    assert_eq!(m.gold_carry_cap(), Gold(2_100_000_000));
    assert_eq!(
        m.get(MechanicKey::GoldCarryCap).status,
        ValueStatus::Guessed
    );
    // K139: the level cap is 85, a decided value.
    assert_eq!(m.count(CountKey::LevelCap), 85);
    assert_eq!(m.get(MechanicKey::LevelCap).status, ValueStatus::Verified);
    // Task 18 (K146): Rise's spawn rules read from the Blueprint bytecode, all verified.
    assert_eq!(m.ms(MsKey::SpawnFirstDelayMs), 15_000);
    assert_eq!(m.count(CountKey::BossUpperChannelFrom), 3);
    assert_eq!(m.count(CountKey::BossUpperChannelRollMax), 100);
    assert_eq!(m.count(CountKey::BossUpperChannelPassMax), 10);
    for key in [
        MechanicKey::SpawnFirstDelayMs,
        MechanicKey::BossUpperChannelFrom,
        MechanicKey::BossUpperChannelRollMax,
        MechanicKey::BossUpperChannelPassMax,
    ] {
        assert_eq!(m.get(key).status, ValueStatus::Verified, "{key}");
    }
    // Task 20: the movement broadcast interval of a spawned NPC, 200 ms by the user's decision
    // (K146/K149), guessed against the official 250 ms.
    assert_eq!(m.ms(MsKey::NpcMoveBroadcastIntervalMs), 200);
    assert_eq!(
        m.get(MechanicKey::NpcMoveBroadcastIntervalMs).status,
        ValueStatus::Guessed
    );
    // Task 21 (K146): the monster AI keys, all guessed.
    assert_eq!(m.ms(MsKey::AiScanIntervalMs), 300);
    assert_eq!(m.percent(PercentKey::AiKeepHarderHitPercent), 50);
    assert_eq!(m.percent(PercentKey::AiKeepFartherStrikerPercent), 80);
    assert_eq!(m.percent(PercentKey::AiKeepLowerDefencePercent), 95);
    assert_eq!(m.cm(CmKey::AiLeashCm), 8000);
    assert_eq!(m.cm(CmKey::AiActivityMarginCm), 4800);
    for key in [
        MechanicKey::AiScanIntervalMs,
        MechanicKey::AiKeepHarderHitPercent,
        MechanicKey::AiKeepFartherStrikerPercent,
        MechanicKey::AiKeepLowerDefencePercent,
        MechanicKey::AiLeashCm,
        MechanicKey::AiActivityMarginCm,
    ] {
        assert_eq!(m.get(key).status, ValueStatus::Guessed, "{key}");
    }
    // Task 23 (K146): the NPC interaction range, HDKO's 11 m, guessed.
    assert_eq!(m.cm(CmKey::NpcInteractionRangeCm), 1100);
    assert_eq!(
        m.get(MechanicKey::NpcInteractionRangeCm).status,
        ValueStatus::Guessed
    );
    // Task 22: the external-title switch of the stat recalc, the client's compiled 1
    // (0x14BEEB692), guessed as the official value (K141 porting rule 6; K150).
    assert_eq!(m.count(CountKey::ExternalTitleBonusesOn), 1);
    assert_eq!(
        m.get(MechanicKey::ExternalTitleBonusesOn).status,
        ValueStatus::Guessed
    );
    // Task 26: the death loss rate of K142 (observed, one death) and the same-victim kill limit,
    // the client's compiled 50 (0x14BEEB754, K151).
    assert_eq!(m.percent(PercentKey::DeathExpLossPercent), 4);
    assert_eq!(
        m.get(MechanicKey::DeathExpLossPercent).status,
        ValueStatus::Observed
    );
    assert_eq!(m.count(CountKey::SameVictimKillLimit), 50);
    assert_eq!(
        m.get(MechanicKey::SameVictimKillLimit).status,
        ValueStatus::Guessed
    );
}

#[tokio::test]
async fn mechanic_settings_refuse_a_missing_key() {
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "DELETE FROM content.mechanic_setting WHERE setting_key = 'GoldCarryCap'",
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(&err, ContentError::MechanicSetting { key, problem: MechanicProblem::Missing } if key == "GoldCarryCap"),
        "{err}"
    );
    drop(db);
    // A key the code does not know is refused too.
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.mechanic_setting VALUES ('UnknownTestCm', 7000, 'cm', 'guessed', 'test', NULL)",
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(&err, ContentError::MechanicSetting { key, problem: MechanicProblem::Unknown } if key == "UnknownTestCm"),
        "{err}"
    );
}

#[tokio::test]
async fn mechanic_value_outside_its_range_is_refused() {
    for (key, value) in [
        ("CombatRecentDamageWindowMs", "0"),
        ("ChannelChangeCombatWindowMs", "3600001"),
        ("GoldCarryCap", "-5"),
        ("LevelCap", "256"),
        ("SpawnFirstDelayMs", "-1"),
        ("NpcMoveBroadcastIntervalMs", "0"),
        ("BossUpperChannelFrom", "0"),
        ("BossUpperChannelPassMax", "-1"),
        ("AiScanIntervalMs", "0"),
        ("AiKeepLowerDefencePercent", "101"),
        ("AiLeashCm", "0"),
        ("AiActivityMarginCm", "-1"),
        ("NpcInteractionRangeCm", "0"),
        ("ExternalTitleBonusesOn", "2"),
    ] {
        let db = empty().await;
        let pool = db.pool();
        exec(
            pool,
            &format!(
                "UPDATE content.mechanic_setting SET value = {value} WHERE setting_key = '{key}'"
            ),
        )
        .await;
        let err = load_content(pool).await.unwrap_err();
        assert!(
            matches!(&err, ContentError::MechanicSetting { key: k, problem: MechanicProblem::OutOfRange { .. } } if k == key),
            "{key} = {value}: {err}"
        );
    }
    // A fraction in a whole-number key.
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "UPDATE content.mechanic_setting SET value = 85.5 WHERE setting_key = 'LevelCap'",
    )
    .await;
    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            &err,
            ContentError::MechanicSetting {
                problem: MechanicProblem::NotANumber { .. },
                ..
            }
        ),
        "{err}"
    );
}
