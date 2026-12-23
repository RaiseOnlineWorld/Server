//! What an item needs for an upgrade (`GetUpgradeRequiredDatas_Server` →
//! `Client_ResultUpgradeRequiredDatas`): per scroll the shards, the fee and the result, from the same
//! tables the upgrade itself uses.
//!
//! The request names an item number, not a slot: the answer is the content's and shows nothing of any
//! player but the discount of the asker's premium. The chance is in no field of the record.

use ro_content::{Content, UpgradeGroup, UpgradeMaterial};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::UpgradeRequiredItemInfo;
use ro_util::{Gold, ItemId};

use super::fee_of;
use crate::player::{Player, PlayerError};

/// The second accessory an accessory upgrade takes.
const SECOND_ACCESSORY: i32 = 1;

/// One row of the answer.
struct Needs {
    scroll: ItemId,
    material: Option<UpgradeMaterial>,
    /// The item itself once more (an accessory upgrade).
    second: Option<ItemId>,
    gold: Gold,
    result: ItemId,
}

/// The upgrades of `item` with `scroll` (0: every scroll it takes); `only_grade` leaves out what does
/// not raise the grade.
fn needs(item: ItemId, scroll: ItemId, only_grade: bool, content: &Content) -> (bool, Vec<Needs>) {
    let Some(def) = content.items.get(item) else {
        return (false, Vec::new());
    };
    let wanted = |candidate: &ItemId| scroll.0 == 0 || *candidate == scroll;
    if UpgradeGroup::of_kind(def.item.kind) == Some(UpgradeGroup::Accessory) {
        let rows = content
            .upgrades
            .accessory_scrolls(def)
            .into_iter()
            .filter(wanted)
            .filter_map(|scroll| {
                let upgrade = content.upgrades.accessory(def, scroll).ok()?;
                (!(only_grade && upgrade.is_degrade)).then_some(Needs {
                    scroll,
                    material: upgrade.material,
                    second: (!upgrade.is_degrade).then_some(item),
                    gold: upgrade.gold,
                    result: upgrade.result,
                })
            })
            .collect();
        return (true, rows);
    }
    let rows = content
        .upgrades
        .anvil_scrolls(def)
        .into_iter()
        .filter(wanted)
        .filter_map(|scroll| {
            let upgrade = content.upgrades.anvil(def, scroll).ok()?;
            (!only_grade || upgrade.operation.raises_the_grade()).then_some(Needs {
                scroll,
                material: upgrade.material,
                second: None,
                gold: upgrade.gold,
                result: upgrade.result,
            })
        })
        .collect();
    (false, rows)
}

impl Player {
    /// `Client_ResultUpgradeRequiredDatas(isSuccess, bIsAccessory, RequiredItemData)` for `request`:
    /// `isSuccess` is false for an item that has no such upgrade.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a fee or a count does not fit its `int32` field.
    pub fn upgrade_needs(
        &self,
        request: &social::GetUpgradeRequiredDatasServerParams,
        content: &Content,
    ) -> Result<social::ClientResultUpgradeRequiredDatasParams, PlayerError> {
        let (is_accessory, rows) = needs(
            ItemId(request.item_id.unwrap_or(0)),
            ItemId(request.scroll_id.unwrap_or(0)),
            request.is_only_grade_update,
            content,
        );
        let mut data = Vec::with_capacity(rows.len());
        for row in rows {
            let material = row.material;
            data.push(UpgradeRequiredItemInfo {
                scroll_id: row.scroll.0,
                material_id1: material.map_or(0, |m| m.item.0),
                material_count1: i32::try_from(material.map_or(0, |m| m.count))
                    .map_err(|_| PlayerError::OutOfRange("MaterialCount1"))?,
                material_id2: row.second.map_or(0, |item| item.0),
                material_count2: if row.second.is_some() {
                    SECOND_ACCESSORY
                } else {
                    0
                },
                upgrade_cost: i32::try_from(fee_of(self, content, row.gold).0)
                    .map_err(|_| PlayerError::OutOfRange("UpgradeCost"))?,
                output_item_id: row.result.0,
            });
        }
        Ok(social::ClientResultUpgradeRequiredDatasParams {
            is_success: !data.is_empty(),
            b_is_accessory: is_accessory,
            required_item_data: Some(data),
        })
    }
}
