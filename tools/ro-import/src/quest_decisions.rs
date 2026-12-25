//! The decided rows of the two server-owned quest tables (Phase 5 Task 2): quests that are switched
//! off or on (`content.quest_offer_switch`) and rules changed against the data
//! (`content.quest_rule_override`).
//!
//! A row names a quest by our number, which exists only after an import, so no migration can write
//! it. `ro-import import` calls [`seed_quest_decisions`] after every import. It adds the rows that are
//! missing and never changes one: to undo a decision, change its row; a deleted row comes back.

use ro_db::PgPool;
use ro_util::QUEST_ASSET_FOLDER;

use crate::error::ImportError;

/// `quest_type` of a start registration (`quest_registration.md`).
const START: i16 = 1;

/// The NPC of Dorion that offers the sponsor quests, and the event NPC that offers some of them too.
const SPONSOR_NPC: i32 = 7114;
const EVENT_NPC: i32 = 8100;
const DORION: i32 = 7000;

/// K230 (2) and K236 (2): every sponsor quest that is offered, with the NPCs of Dorion that start it. No
/// letter they ask for has a source. The 18 of [`EVENT_NPC`] alone would come with that NPC.
const SPONSOR_QUESTS: [(&str, &[i32]); 33] = [
    ("GENCER/GencerBlue", &[EVENT_NPC]),
    ("GENCER/GencerGreen", &[EVENT_NPC]),
    ("GENCER/GencerOrange", &[EVENT_NPC]),
    ("GENCER/GencerPruple", &[EVENT_NPC]),
    ("GENCER/GencerRed", &[EVENT_NPC]),
    ("GENCER/GencerYellow", &[EVENT_NPC]),
    ("Klasgame/KlasGameBlue", &[EVENT_NPC]),
    ("Klasgame/KlasGameGray", &[EVENT_NPC]),
    ("Klasgame/KlasGameGreen", &[EVENT_NPC]),
    ("Klasgame/KlasGameOrange", &[EVENT_NPC, SPONSOR_NPC]),
    ("Klasgame/KlasGamePurple", &[EVENT_NPC]),
    ("Klasgame/KlasGameRed", &[EVENT_NPC, SPONSOR_NPC]),
    ("Klasgame/KlasGameYellow", &[EVENT_NPC, SPONSOR_NPC]),
    ("Oyuneks/OyuneksBlue", &[EVENT_NPC]),
    ("Oyuneks/OyuneksGreen", &[EVENT_NPC]),
    ("Oyuneks/OyuneksOrange", &[EVENT_NPC, SPONSOR_NPC]),
    ("Oyuneks/OyuneksPurple", &[EVENT_NPC]),
    ("Oyuneks/OyuneksRed", &[EVENT_NPC, SPONSOR_NPC]),
    ("Oyuneks/OyuneksYellow", &[EVENT_NPC, SPONSOR_NPC]),
    ("Oyuneks/OyuneksrGray", &[EVENT_NPC]),
    ("Sonteklif/SonTeklifOrange", &[SPONSOR_NPC]),
    ("Sonteklif/SonTeklifRed", &[SPONSOR_NPC]),
    ("Sonteklif/SonTeklifYellow", &[SPONSOR_NPC]),
    ("Vatangame/VatanGameBlue", &[EVENT_NPC]),
    ("Vatangame/VatanGameGreen", &[EVENT_NPC]),
    ("Vatangame/VatanGameGrey", &[EVENT_NPC]),
    ("Vatangame/VatanGameOrange", &[EVENT_NPC, SPONSOR_NPC]),
    ("Vatangame/VatanGamePurple", &[EVENT_NPC]),
    ("Vatangame/VatanGameRed", &[EVENT_NPC, SPONSOR_NPC]),
    ("Vatangame/VatanGameYellow", &[EVENT_NPC, SPONSOR_NPC]),
    ("dnzgame/DNZGameOrange", &[SPONSOR_NPC]),
    ("dnzgame/DNZGameRed", &[SPONSOR_NPC]),
    ("dnzgame/DNZGameYellow", &[SPONSOR_NPC]),
];

/// The New Year quests of "Ayaz Ata" in Dorion (registrations 657 to 666 of build 2026-12-04, off there).
/// They wait for the event. The rows are needed because the official server runs the event since
/// 2026-12-17: the registrations of that build may be active, and an import must not start it here.
const NEW_YEAR_NPC: i32 = 62019;
const NEW_YEAR_QUESTS: [&str; 10] = [
    "Dino",
    "HPIncreaseScroll",
    "PhysicalDefenseIncreaseScroll",
    "Puppy",
    "SnowmanHead",
    "XmasCostumBox",
    "XmasCostumBoxHelmet",
    "XmasHat",
    "XmasHealPotion",
    "XmasManaPotion",
];

/// K271 (user, 2026-12-23): the quests of these zones stay offered on our server although the official data of
/// client build 2026-12-17 disables their start registrations: all 34 of Narun Tower. A known difference to the
/// official server (`docs/phase-5/quest-coverage-17.md`); a build whose registrations are active gets no row.
const NARUN_TOWER: i32 = 19000;
const SWITCHED_ON_ZONES: [i32; 1] = [NARUN_TOWER];

/// K228 (3): the quests that repeat once a week.
const WEEKLY_QUESTS: [&str; 2] = [
    "DorionQuest/85Quest/DefeatingEliteMonstersI",
    "DorionQuest/85Quest/DefeatingEliteMonstersII",
];
const HOURS_PER_WEEK: i32 = 168;
const WEEKLY_REASON: &str = "K228 (3): the title says once a week; the data says 1 hour, for 800 million experience or more";

/// What [`seed_quest_decisions`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeededDecisions {
    /// Rows added to `content.quest_offer_switch`.
    pub switches: u64,
    /// Rows added to `content.quest_rule_override`.
    pub overrides: u64,
    /// Keys of decided quests that `content.quest_map` does not hold: a patch moved or removed them,
    /// and the decision has no effect until this file follows.
    pub unknown: Vec<String>,
}

/// The switch rows that are off: key, `quest_type`, `npc_id`, `zone_base_id`.
fn switched_off() -> Vec<(String, i16, i32, i32)> {
    let mut rows = Vec::new();
    for (name, npcs) in SPONSOR_QUESTS {
        for npc in npcs {
            rows.push((format!("DorionQuest/Chat/{name}"), START, *npc, DORION));
        }
    }
    for name in NEW_YEAR_QUESTS {
        let key = format!("DorionQuest/Chat/Xmass/{name}");
        rows.push((key, START, NEW_YEAR_NPC, DORION));
    }
    rows
}

/// The asset path of `key` (the reverse of `ro_util::QuestKey::from_asset_path`).
fn asset_path(key: &str) -> String {
    let name = key.rsplit('/').next().unwrap_or(key);
    format!("{QUEST_ASSET_FOLDER}{key}.{name}")
}

/// Adds the decided rows that are missing, in one transaction. Rows that exist stay as they are.
pub async fn seed_quest_decisions(pool: &PgPool) -> Result<SeededDecisions, ImportError> {
    let mut seeded = SeededDecisions::default();
    let mut tx = pool.begin().await?;
    for (key, quest_type, npc, zone) in switched_off() {
        let Some(quest) = quest_id(&mut tx, &key, &mut seeded.unknown).await? else {
            continue;
        };
        seeded.switches += sqlx::query!(
            "INSERT INTO content.quest_offer_switch \
             (quest_id, quest_type, npc_id, zone_base_id, is_offered) \
             VALUES ($1, $2, $3, $4, false) ON CONFLICT DO NOTHING",
            quest,
            quest_type,
            npc,
            zone
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    // K271: every disabled start registration of a zone we switch on, for every server, gets a row that is on.
    for zone in SWITCHED_ON_ZONES {
        seeded.switches += sqlx::query!(
            "INSERT INTO content.quest_offer_switch \
             (quest_id, quest_type, npc_id, zone_base_id, is_offered) \
             SELECT quest_id, quest_type::smallint, npc_id, zone_base_id, true \
             FROM content.quest_registration \
             WHERE quest_type = $1 AND zone_base_id = $2 AND status = 0 AND server_id = '0' \
             ON CONFLICT DO NOTHING",
            i32::from(START),
            zone
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    for key in WEEKLY_QUESTS {
        let Some(quest) = quest_id(&mut tx, key, &mut seeded.unknown).await? else {
            continue;
        };
        seeded.overrides += sqlx::query!(
            "INSERT INTO content.quest_rule_override (quest_id, repeat_hours, reason) \
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            quest,
            HOURS_PER_WEEK,
            WEEKLY_REASON
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
    }
    tx.commit().await?;
    Ok(seeded)
}

/// Our number of the quest `key`; one that is not there goes into `unknown`, once.
async fn quest_id(
    conn: &mut sqlx::PgConnection,
    key: &str,
    unknown: &mut Vec<String>,
) -> Result<Option<i32>, ImportError> {
    let quest = sqlx::query_scalar!(
        "SELECT quest_id FROM content.quest_map WHERE quest_path = $1",
        asset_path(key)
    )
    .fetch_optional(conn)
    .await?;
    if quest.is_none() && !unknown.iter().any(|other| other == key) {
        unknown.push(key.to_owned());
    }
    Ok(quest)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ro_util::QuestKey;

    use super::*;

    #[test]
    fn every_decided_quest_has_a_path_of_the_key_rule() {
        let rows = switched_off();
        // Nine of the 33 sponsor quests have two start NPCs, 18 only the event NPC; ten New Year quests.
        assert_eq!(rows.len(), 33 + 9 + 10);
        let at_event_npc = rows.iter().filter(|row| row.2 == EVENT_NPC).count();
        assert_eq!(at_event_npc, 18 + 9);
        assert_eq!(rows.iter().collect::<BTreeSet<_>>().len(), rows.len());
        let keys = rows.iter().map(|row| row.0.as_str()).chain(WEEKLY_QUESTS);
        for key in keys {
            let parsed = QuestKey::from_asset_path(&asset_path(key)).unwrap();
            assert_eq!(parsed.as_str(), key);
        }
    }
}
