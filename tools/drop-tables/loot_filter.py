"""Whether the auto-loot filter lets an item through: the port in crates/ro-game/src/loot/filter.rs.

An item the filter refuses was NOT SEEN; that is not "did not drop". None means "cannot be told": a
price limit is set (the selling price needs rules this tool does not have) or the item is unknown.
"""

GOLD = 900000000
MISC_EXTENSION, STACKABLE = 22, 1
WARRIOR, ROGUE, MAGE, PRIEST = 210, 220, 230, 240
# AutoLootItemGroup (catalog enum): the groups of the options window
WEAPON, ARMOR, SHIELD, JEWELRY, MISC = 1, 2, 3, 4, 13
CLASS_GROUPS = {5: (WARRIOR, (1, 5, 6)), 7: (ROGUE, (2, 7, 8)), 9: (MAGE, (3, 9, 10)), 11: (PRIEST, (4, 11, 12))}


def _in_group(group, kind, cls, extension):
    weapon, shield = kind // 10 in (1, 2, 3, 4, 5, 7, 8, 11, 14, 18), kind // 10 == 6
    armor, jewelry = kind in (WARRIOR, ROGUE, MAGE, PRIEST), 91 <= kind <= 94
    if group in (WEAPON, ARMOR, SHIELD, JEWELRY):
        return {WEAPON: weapon, ARMOR: armor, SHIELD: shield, JEWELRY: jewelry}[group]
    if group == MISC:
        return extension == MISC_EXTENSION or not (weapon or shield or armor or jewelry)
    if group in CLASS_GROUPS:
        wanted, classes = CLASS_GROUPS[group]
        return kind == wanted and cls in classes
    wanted, classes = CLASS_GROUPS[group - 1]
    with_none = (0,) if wanted in (WARRIOR, PRIEST) else ()
    return (weapon or shield) and cls in classes + with_none


def lets_through(settings, item):
    """`settings`: the AutoLootSettings of the traffic; `item`: a row of content/items.csv."""
    if item is None or settings is None:
        return None
    if item["item_id"] == GOLD:
        return True
    if settings["MinSellPrice"]:
        return None
    if item["countable"] == STACKABLE:
        return bool(settings["IsCounteableLoot"])
    if item["item_class"] and item["item_class"] not in (settings["ItemClassList"] or ()):
        return False
    groups = settings["ItemKindList"] or ()
    return not groups or any(_in_group(g, item["kind"], item["class"], item["extension_number"]) for g in groups)
