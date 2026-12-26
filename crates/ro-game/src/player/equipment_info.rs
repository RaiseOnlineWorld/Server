//! What another player's look at a character shows (`/playerinfo`, new in client 17.0.0; Phase 8 Task 35):
//! `Client_GetPlayerEquipmentInformation` of the character looked at. The request: `instance::equipment_info`.
//!
//! **Everything the client has a field for is sent** (K305 (2), 2026-12-24): the worn items, the items of the
//! bag and the gold too (the window has `TEV_Gold` and `TEV_FillInventory`). An item's serial, the account, the
//! position and the bank are in no field and never leave the server.
//!
//! The meaning of every field is read from its name and from the window (guessed): the "HP" and "MP" points are
//! STA and CHA; `BuffList` holds the magic ids of the buffs; the two ranks are 0, as nobody has one yet.

use ro_db::SKILL_POINT_COLUMNS;
use ro_protocol::FString;
use ro_protocol::enums::SkillPointCategory;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::structs::{InventorySlotInfo, PlayerEquipmentInfoData};

use super::{ItemSlot, Player, PlayerError};
use crate::item::Container;
use crate::item::wire::slot_info;

/// No item serial: the asker has no use for it.
const NO_SERIAL: i64 = 0;
/// `PlayerCraftInfo.TimeDuration` of a profession without a cooldown: the cooldown is the player's own matter.
const NO_COOLDOWN: i64 = 0;
/// `PlayerPrimaryRank` and `PlayerSecondaryRank` of a player without a rank.
const NO_RANK: i32 = 0;

fn points(columns: &[i32; SKILL_POINT_COLUMNS], category: SkillPointCategory) -> i32 {
    columns
        .get(usize::from(u8::from(category)))
        .copied()
        .unwrap_or(0)
}

impl Player {
    /// What somebody who looks at this character is shown.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of a worn item does not fit its field.
    pub fn equipment_info(
        &self,
    ) -> Result<pc::ClientGetPlayerEquipmentInformationParams, PlayerError> {
        // A typed parameter, so the closure takes a slot of any lifetime (each list is its own temporary).
        let shown = |slot: &ItemSlot| InventorySlotInfo {
            serial_num: NO_SERIAL,
            ..slot_info(slot)
        };
        let equipment = self.wire_equipment()?;
        let worn = equipment.iter().map(shown).collect();
        let carried = self.wire_items(Container::Inventory)?;
        let bag = carried.iter().map(shown).collect();
        let mut professions = self.craft_info().new_craft_info.unwrap_or_default();
        for row in &mut professions {
            row.time_duration = NO_COOLDOWN;
        }
        let stats = &self.stats;
        let (item, skill) = (&self.combat.item_bonus, &self.combat.skill_bonus);
        let (resists, weapons) = (&self.combat.resistances, &self.combat.masteries);
        let tree = |category| points(&self.skill_points, category);
        Ok(pc::ClientGetPlayerEquipmentInformationParams {
            target_player_name: Some(FString::new(&self.name)),
            information: Some(PlayerEquipmentInfoData {
                buff_list: self.unit.buffs.iter().map(|buff| buff.magic.0).collect(),
                player_equipment_info: worn,
                player_inventory_info: bag,
                player_crafting_info: professions,
                player_nation: self.nation,
                player_class: self.class,
                player_race: self.race,
                gear_score: self.combat.gear_score,
                player_gold: self.gold.0,
                battle_point: self.loyalty,
                seasonal_battle_point: self.loyalty_monthly,
                player_level: self.level,
                player_awake_level: self.awake_level,
                player_primary_rank: NO_RANK,
                player_secondary_rank: NO_RANK,
                attack: self.combat.attack_power,
                defence: self.combat.defense,
                max_hp: self.unit.max_health,
                max_mana: self.unit.max_mana,
                str_point: stats.strength,
                str_point_bonus: item.strength.saturating_add(skill.strength),
                hp_point: stats.stamina,
                hp_point_bonus: item.stamina.saturating_add(skill.stamina),
                dex_point: stats.dexterity,
                dex_point_bonus: item.dexterity.saturating_add(skill.dexterity),
                mp_point: stats.charisma,
                mp_point_bonus: item.charisma.saturating_add(skill.charisma),
                int_point: stats.intelligence,
                int_point_bonus: item.intelligence.saturating_add(skill.intelligence),
                fire_resist: resists.fire,
                cold_resist: resists.cold,
                light_resist: resists.lightning,
                magic_resist: resists.magic,
                disease_resist: resists.disease,
                poison_resist: resists.poison,
                dagger_r: weapons.dagger,
                sword_r: weapons.sword,
                axe_r: weapons.axe,
                mace_r: weapons.mace,
                spear_r: weapons.spear,
                bow_r: weapons.bow,
                skill_tree_point1: tree(SkillPointCategory::SkillPointCat1),
                skill_tree_point2: tree(SkillPointCategory::SkillPointCat2),
                skill_tree_point3: tree(SkillPointCategory::SkillPointCat3),
                skill_point_master: tree(SkillPointCategory::SkillPointMaster),
            }),
        })
    }
}
