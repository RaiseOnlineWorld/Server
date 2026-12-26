//! What this server does when a player uses an item: through a skill, or outside the magic engine (the
//! assistant's hours, a chest, a coupon, a character service, an upgrade scroll or booster, a rune stone,
//! the skill transfer). Every answer is the one of the function that carries the use out.

use std::collections::{BTreeMap, BTreeSet};

use ro_content::{Content, ItemDef, MagicId};
use ro_protocol::facts;
use ro_util::ItemId;

use crate::character_service::plan::coupon_kind;
use crate::character_service::{NAME_SCROLL, NATION_SCROLL, RACE_SCROLL, SKILL_SCROLL};
use crate::equipment::rules::kind_of;
use crate::helper::item::time_of;
use crate::progression::points::RESET_ITEM;

/// One use of an item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ItemUse {
    /// The skills a cast of which uses it up (no class skill: an arrow is no use of its own).
    Skill(MagicId),
    /// It registers the mount or pet of a skill.
    Animal(MagicId),
    /// It adds this many seconds to the R.O.W. Assistant.
    AssistantTime(i64),
    /// It opens as a chest.
    Chest,
    /// It gives a premium.
    PremiumCoupon,
    /// It changes the name, the nation or the race.
    CharacterService,
    /// It pays a reset of the stat or skill points.
    PointReset,
    /// It is worn as a bag.
    BagExpansion,
    /// The anvil takes it as a scroll.
    UpgradeScroll,
    /// The anvil takes it as a booster beside a scroll (`upgrade::anvil`: the Arcana Scroll, the Lucky
    /// Charm and the two guaranteed scrolls).
    UpgradeBooster,
    /// The rune socket service spends it (`ro_content::rune::rune_stone`: a rune stone, a tome, a slot
    /// scroll; tcp 0x40).
    RuneStone,
    /// The skill transfer after a change of nation spends it (the Skill Recovery Scroll, K232 (1),
    /// `Server_CharacterSkillTransferRequest`).
    SkillTransfer,
    /// It gives a costume its rune.
    CostumeRune,
    /// The recovery service turns it back.
    Recovery,
    /// It is worn.
    Worn,
}

impl ItemUse {
    /// The name in the matrix.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Skill(_) => "skill",
            Self::Animal(_) => "mount or pet",
            Self::AssistantTime(_) => "assistant time",
            Self::Chest => "chest",
            Self::PremiumCoupon => "premium coupon",
            Self::CharacterService => "character service",
            Self::PointReset => "point reset",
            Self::BagExpansion => "bag expansion",
            Self::UpgradeScroll => "upgrade scroll",
            Self::UpgradeBooster => "upgrade booster",
            Self::RuneStone => "rune socket",
            Self::SkillTransfer => "skill transfer",
            Self::CostumeRune => "costume rune",
            Self::Recovery => "item recovery",
            Self::Worn => "worn",
        }
    }
}

/// The skills that use up an item, by item, and the scrolls of the anvil: read once from the content.
#[derive(Debug, Clone, Default)]
pub struct SkillsOfItems {
    skills: BTreeMap<ItemId, Vec<MagicId>>,
    scrolls: BTreeSet<ItemId>,
}

impl SkillsOfItems {
    /// The index of `content`.
    pub fn new(content: &Content) -> Self {
        let mut skills: BTreeMap<ItemId, Vec<MagicId>> = BTreeMap::new();
        for def in content.magic.defs() {
            if let (Some(item), None) = (def.base.required_item, def.base.class) {
                skills.entry(item).or_default().push(def.base.magic_id);
            }
        }
        let scrolls = content
            .items
            .iter()
            .flat_map(|def| {
                let mut scrolls = content.upgrades.anvil_scrolls(def);
                scrolls.extend(content.upgrades.accessory_scrolls(def));
                scrolls
            })
            .collect();
        Self { skills, scrolls }
    }

    /// The skills that use up `item`.
    pub fn of(&self, item: ItemId) -> &[MagicId] {
        self.skills.get(&item).map_or(&[], Vec::as_slice)
    }
}

/// Every use of `def` this server carries out; empty for an item nothing uses.
pub fn item_uses(content: &Content, skills: &SkillsOfItems, def: &ItemDef) -> Vec<ItemUse> {
    let item = def.item.item_id;
    let mut out: Vec<ItemUse> = skills
        .of(item)
        .iter()
        .map(|id| ItemUse::Skill(*id))
        .collect();
    if def.effect_magic != 0 {
        out.push(ItemUse::Animal(MagicId(def.effect_magic)));
    }
    if let Some(charge) = time_of(item, def.item.duration) {
        out.push(ItemUse::AssistantTime(
            charge.magic_puppet_s.saturating_add(charge.power_up_s),
        ));
    }
    let bags = [
        facts::UDP_BAG_EXPANSION_ITEM,
        facts::UDP_BAG_MATERIAL_EXPANSION_ITEM,
        facts::UDP_BAG_CRAFTED_EXPANSION_ITEM,
    ];
    let boosters = [
        facts::UDP_UPGRADE_ITEM_ARCANA_SCROLL,
        facts::UDP_UPGRADE_ITEM_LUCKY_CHARM,
        facts::UDP_UPGRADE_ITEM_GUARANTEED_SCROLL,
        facts::UDP_UPGRADE_ITEM_GUARANTEED_REFINED_SCROLL,
    ];
    let services = &content.item_services;
    for (holds, use_) in [
        (content.chests.lots(item).is_some(), ItemUse::Chest),
        (coupon_kind(item).is_some(), ItemUse::PremiumCoupon),
        (
            [NAME_SCROLL, NATION_SCROLL, RACE_SCROLL].contains(&item),
            ItemUse::CharacterService,
        ),
        (item == SKILL_SCROLL, ItemUse::SkillTransfer),
        (item == RESET_ITEM, ItemUse::PointReset),
        (bags.contains(&i64::from(item.0)), ItemUse::BagExpansion),
        (skills.scrolls.contains(&item), ItemUse::UpgradeScroll),
        (
            boosters.contains(&i64::from(item.0)) && !skills.scrolls.contains(&item),
            ItemUse::UpgradeBooster,
        ),
        (
            ro_content::rune::rune_stone(item).is_some(),
            ItemUse::RuneStone,
        ),
        (services.costume_rune(item).is_some(), ItemUse::CostumeRune),
        (services.recovery_of(item).is_some(), ItemUse::Recovery),
        (kind_of(def).is_ok(), ItemUse::Worn),
    ] {
        if holds {
            out.push(use_);
        }
    }
    out
}
