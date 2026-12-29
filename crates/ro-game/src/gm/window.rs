//! The item, set, drop, skill and trigger pages of the game's own GM window (K240 (4), Phase 8 Task 22): the
//! calls and their decoding. `ro-server` answers them (`gm_window.rs`), with the same edit the browser editor
//! makes; the instance and World look at the caller's authority before that, as with every GM call.
//!
//! "Load" (`Server_Get…`) is answered with `Client_Get…`. "Update" (`Server_Set…`, `Server_Update…`) sends a
//! whole row and has no answer record: the GM reads a line. The write of a drop table
//! (`Server_SetItemDropInfoOnServer`) sends the page's three lists of `int32` (G-P8-64, P9-021).

use super::rpc::{GmDecodeError, params};
use ro_content::overrides::window::{DROP_SLOTS, WindowRow};
use ro_net_ue::Bits;
use ro_protocol::rpcs::social_system_component_c as ssc;
use ro_protocol::structs::Kmonsteritemtable;

/// A call of one of the pages.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowCall {
    /// `Server_GetItemDataOnServer(ItemId)`.
    LoadItem(i32),
    /// `Server_GetSetItemDataOnServer(SetIndex, IsSetExtra)`.
    LoadSet {
        /// `SetIndex`: the row's number.
        index: i32,
        /// `IsSetExtra`: of the table of the extra sets.
        is_extra: bool,
    },
    /// `Server_GetItemDropInfoOnServer(sIndex)`: the monster's number.
    LoadDrops(i32),
    /// `Server_SetItemDataOnServer`, `Server_SetSetItemDataOnServer`, `Server_UpdateSkill…`,
    /// `Server_UpdateMagicTrigger`: the row as the page holds it.
    Save(WindowRow),
    /// `Server_SetItemDropInfoOnServer(sIndex, iItem, sPercent, RuinType)`: the page of a drop table as the
    /// GM changed it.
    SaveDrops(Box<Kmonsteritemtable>),
}

/// The calls of the pages.
pub const WINDOW_RPCS: [&str; 18] = [
    ssc::ServerGetItemDataOnServerParams::NAME,
    ssc::ServerSetItemDataOnServerParams::NAME,
    ssc::ServerGetSetItemDataOnServerParams::NAME,
    ssc::ServerSetSetItemDataOnServerParams::NAME,
    ssc::ServerGetItemDropInfoOnServerParams::NAME,
    ssc::ServerSetItemDropInfoOnServerParams::NAME,
    ssc::ServerUpdateMagicTriggerParams::NAME,
    ssc::ServerUpdateSkillMainParams::NAME,
    ssc::ServerUpdateSkillType1Params::NAME,
    ssc::ServerUpdateSkillType2Params::NAME,
    ssc::ServerUpdateSkillType3Params::NAME,
    ssc::ServerUpdateSkillType4Params::NAME,
    ssc::ServerUpdateSkillType5Params::NAME,
    ssc::ServerUpdateSkillType6Params::NAME,
    ssc::ServerUpdateSkillType7Params::NAME,
    ssc::ServerUpdateSkillType8Params::NAME,
    ssc::ServerUpdateSkillType9Params::NAME,
    ssc::ServerUpdateSkillType18Params::NAME,
];

/// Decodes a "save" whose only parameter is the row: an absent one is refused, because the client leaves a
/// parameter out only when all of it is 0, and there is no row 0.
macro_rules! row {
    ($payload:expr, $params:ident, $member:ident, $page:ident) => {
        WindowCall::Save(WindowRow::$page(Box::new(
            params::<ssc::$params>($payload)?
                .$member
                .ok_or(GmDecodeError::Value(stringify!($member)))?,
        )))
    };
}

impl WindowCall {
    /// The name of the RPC.
    pub const fn rpc(&self) -> &'static str {
        match self {
            Self::LoadItem(_) => ssc::ServerGetItemDataOnServerParams::NAME,
            Self::LoadSet { .. } => ssc::ServerGetSetItemDataOnServerParams::NAME,
            Self::LoadDrops(_) => ssc::ServerGetItemDropInfoOnServerParams::NAME,
            Self::SaveDrops(_) => ssc::ServerSetItemDropInfoOnServerParams::NAME,
            Self::Save(row) => match row {
                WindowRow::Item(_) => ssc::ServerSetItemDataOnServerParams::NAME,
                WindowRow::Set(_) | WindowRow::SetExtra(_) => {
                    ssc::ServerSetSetItemDataOnServerParams::NAME
                }
                WindowRow::Trigger(_) => ssc::ServerUpdateMagicTriggerParams::NAME,
                WindowRow::Magic(_) => ssc::ServerUpdateSkillMainParams::NAME,
                WindowRow::Type1(_) => ssc::ServerUpdateSkillType1Params::NAME,
                WindowRow::Type2(_) => ssc::ServerUpdateSkillType2Params::NAME,
                WindowRow::Type3(_) => ssc::ServerUpdateSkillType3Params::NAME,
                WindowRow::Type4(_) => ssc::ServerUpdateSkillType4Params::NAME,
                WindowRow::Type5(_) => ssc::ServerUpdateSkillType5Params::NAME,
                WindowRow::Type6(_) => ssc::ServerUpdateSkillType6Params::NAME,
                WindowRow::Type7(_) => ssc::ServerUpdateSkillType7Params::NAME,
                WindowRow::Type8(_) => ssc::ServerUpdateSkillType8Params::NAME,
                WindowRow::Type9(_) => ssc::ServerUpdateSkillType9Params::NAME,
                WindowRow::Type18(_) => ssc::ServerUpdateSkillType18Params::NAME,
            },
        }
    }

    /// The number of the row it is about.
    pub fn row_number(&self) -> i32 {
        match self {
            Self::LoadItem(index) | Self::LoadDrops(index) | Self::LoadSet { index, .. } => *index,
            Self::Save(row) => row.key().first,
            Self::SaveDrops(page) => page.s_index,
        }
    }

    /// The call `name` of the pages from its parameter bits; `Ok(None)` for any other name.
    ///
    /// # Errors
    /// The parameters do not decode, the row is absent, or the lists of a drop page do not match.
    pub(super) fn decode(name: &str, payload: &Bits) -> Result<Option<Self>, GmDecodeError> {
        let call = match name {
            ssc::ServerGetItemDataOnServerParams::NAME => {
                let p = params::<ssc::ServerGetItemDataOnServerParams>(payload)?;
                Self::LoadItem(p.item_id.unwrap_or(0))
            }
            ssc::ServerGetSetItemDataOnServerParams::NAME => {
                let p = params::<ssc::ServerGetSetItemDataOnServerParams>(payload)?;
                Self::LoadSet {
                    index: p.set_index.unwrap_or(0),
                    is_extra: p.is_set_extra,
                }
            }
            ssc::ServerGetItemDropInfoOnServerParams::NAME => {
                let p = params::<ssc::ServerGetItemDropInfoOnServerParams>(payload)?;
                Self::LoadDrops(p.s_index.unwrap_or(0))
            }
            ssc::ServerSetItemDropInfoOnServerParams::NAME => {
                let p = params::<ssc::ServerSetItemDropInfoOnServerParams>(payload)?;
                Self::SaveDrops(Box::new(drop_page(p)?))
            }
            ssc::ServerSetItemDataOnServerParams::NAME => {
                row!(
                    payload,
                    ServerSetItemDataOnServerParams,
                    new_item_table,
                    Item
                )
            }
            ssc::ServerSetSetItemDataOnServerParams::NAME => {
                let p = params::<ssc::ServerSetSetItemDataOnServerParams>(payload)?;
                // As [`row!`]: the client leaves the row out only when all of it is 0, and there is no set 0.
                let set = p
                    .new_set_item_table
                    .map(Box::new)
                    .ok_or(GmDecodeError::Value("NewSetItemTable"))?;
                Self::Save(if p.is_set_extra {
                    WindowRow::SetExtra(set)
                } else {
                    WindowRow::Set(set)
                })
            }
            ssc::ServerUpdateMagicTriggerParams::NAME => {
                row!(
                    payload,
                    ServerUpdateMagicTriggerParams,
                    p_magic_trigger,
                    Trigger
                )
            }
            ssc::ServerUpdateSkillMainParams::NAME => {
                row!(payload, ServerUpdateSkillMainParams, p_skill_info, Magic)
            }
            ssc::ServerUpdateSkillType1Params::NAME => {
                row!(payload, ServerUpdateSkillType1Params, p_type1_info, Type1)
            }
            ssc::ServerUpdateSkillType2Params::NAME => {
                row!(payload, ServerUpdateSkillType2Params, p_type2_info, Type2)
            }
            ssc::ServerUpdateSkillType3Params::NAME => {
                row!(payload, ServerUpdateSkillType3Params, p_type3_info, Type3)
            }
            ssc::ServerUpdateSkillType4Params::NAME => {
                row!(payload, ServerUpdateSkillType4Params, p_type4_info, Type4)
            }
            ssc::ServerUpdateSkillType5Params::NAME => {
                row!(payload, ServerUpdateSkillType5Params, p_type5_info, Type5)
            }
            ssc::ServerUpdateSkillType6Params::NAME => {
                row!(payload, ServerUpdateSkillType6Params, p_type6_info, Type6)
            }
            ssc::ServerUpdateSkillType7Params::NAME => {
                row!(payload, ServerUpdateSkillType7Params, p_type7_info, Type7)
            }
            ssc::ServerUpdateSkillType8Params::NAME => {
                row!(payload, ServerUpdateSkillType8Params, p_type8_info, Type8)
            }
            ssc::ServerUpdateSkillType9Params::NAME => {
                row!(payload, ServerUpdateSkillType9Params, p_type9_info, Type9)
            }
            ssc::ServerUpdateSkillType18Params::NAME => {
                row!(
                    payload,
                    ServerUpdateSkillType18Params,
                    p_type18_info,
                    Type18
                )
            }
            _ => return Ok(None),
        };
        Ok(Some(call))
    }
}

/// The page of a drop table from the parameters of its write. The client leaves a list out only when it is
/// empty, so an absent list is an empty one; an absent `sIndex` is 0, which no page shows, so the edit refuses
/// it. The three lists are the columns of one table: lists of unequal length, or longer than the client's
/// native lists of [`DROP_SLOTS`], come from no client and are malformed. The rest is the edit's to check, as
/// in the browser, with a line for the GM: a page of another number of slots, a changed item, a chance or rune
/// code out of range.
///
/// # Errors
/// [`GmDecodeError::Value`] naming the first list longer than [`DROP_SLOTS`] or of another length than `iItem`.
fn drop_page(
    p: ssc::ServerSetItemDropInfoOnServerParams,
) -> Result<Kmonsteritemtable, GmDecodeError> {
    let page = Kmonsteritemtable {
        s_index: p.s_index.unwrap_or(0),
        i_item: p.i_item.unwrap_or_default(),
        s_percent: p.s_percent.unwrap_or_default(),
        ruin_type: p.ruin_type.unwrap_or_default(),
    };
    let slots = page.i_item.len();
    let lists = [
        (slots, "iItem"),
        (page.s_percent.len(), "sPercent"),
        (page.ruin_type.len(), "RuinType"),
    ];
    if let Some((_, name)) = lists
        .into_iter()
        .find(|(len, _)| *len != slots || *len > DROP_SLOTS)
    {
        return Err(GmDecodeError::Value(name));
    }
    Ok(page)
}
