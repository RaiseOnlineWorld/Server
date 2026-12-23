"""Builds data/cash-shop/products.json: the products of the official shop, linked to item numbers.

Usage: python -I link.py <shop research folder> <build snapshot folder>

Inputs (both git-ignored): `data/products.json` and `data/raw/cat-*/` of the local copy of the official
shop of 2026-12-20, and the snapshot of build 2026-12-04 (`data/builds/2026-12-04`). Output: our own
data file, one product per line, without images and without a piece of the site. It is the source of
truth of migration content/0054 (generate.py). Every rule below is explained in
docs/data/tables/cash_shop_product_item.md; a rule that does not find exactly one item stops the script.
"""

import collections
import glob
import json
import os
import re
import sys

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../.."))
OUTPUT = os.path.join(ROOT, "data/cash-shop/products.json")
MONTH_HOURS = 720

# The shop's words -> ours, with the number of the shop's own filter lists (not the game's number:
# generate.py has those).
NATION = {"PROTEAN": ("protean", 1), "LUNASKAR": ("lunaskar", 2)}
CLASS = {"WARRIOR": ("warrior", 1), "ROGUE": ("rogue", 2), "PRIEST": ("priest", 3), "MAGE": ("mage", 4)}
GENDER = {"Male": ("male", 1), "Female": ("female", 2)}
# content.item.race = ClassRace + 10.
RACE = {
    ("protean", "warrior", "female"): 10, ("protean", "warrior", "male"): 20,
    ("protean", "rogue", "female"): 12, ("protean", "rogue", "male"): 13,
    ("protean", "mage", "female"): 14, ("protean", "mage", "male"): 15,
    ("protean", "priest", "female"): 16, ("protean", "priest", "male"): 17,
    ("lunaskar", "warrior", "male"): 18, ("lunaskar", "rogue", "male"): 19,
    ("lunaskar", "mage", "female"): 21, ("lunaskar", "priest", "female"): 22,
    ("lunaskar", "priest", "male"): 23, ("lunaskar", "rogue", "female"): 24,
    ("lunaskar", "warrior", "female"): 25, ("lunaskar", "mage", "male"): 26,
}


def rows(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


# --- the bonuses a description promises and an item has ----------------------------------------------

TEXT_BONUS = [
    ("HP", r"(?:HP Bonus|HP) ?:? ?(\d+)$|(\d+) HP Bonus"),
    ("defense", r"Defense(?: Bonus)? ?: (\d+)$|(\d+) Defense Bonus$"),
    ("XP percent", r"XP Bonus ?:? ?(\d+)%?$|(\d+)% XP Bonus"),
    ("gold percent", r"Gold Bonus : (\d+)$|(\d+)% Gold Bonus"),
    ("physical attack percent", r"AP Bonus ?\(Ph?ysical\) ?: %?(\d+)%?$|(\d+)% AP Bonus \(Physical\)"),
    ("weight", r"Max Weight Bonus : (\d+)$"),
    ("magic", r"Magic Bonus : (\d+)$|(\d+) Magic Bonus"),
    ("battle points", r"BP Bonus Per Kill : (\d+)$|(\d+) BP Bonus Per Kill|battle points gained by (\d+)"),
    ("fire resistance", r"Fire Damage Resistance : (\d+)$|(\d+) Fire Damage Res"),
    ("ice resistance", r"Ice Damage Resistance : (\d+)$|(\d+) Ice Damage Res"),
    ("lightning resistance", r"Lightning Damage Resistance : (\d+)$|(\d+) Lightning Damage Res"),
    ("attack against monsters percent", r"Attack Bonus against all monsters (\d+)%|Attack Bonus against All Monsters : %(\d+)"
     r"|(\d+)% (?:Attack|Damage) Bonus against All Monsters"),
    ("defense against monsters percent", r"Defense Bonus against all monsters (\d+)%|Defense Bonus against All Monsters : %(\d+)"
     r"|(\d+)% Defense Bonus against All Monsters"),
]
for name in ("warrior", "rogue", "mage", "priest"):
    TEXT_BONUS.append((f"attack against {name}s percent", rf"(\d+)% damage bonus against {name}s"))
    TEXT_BONUS.append((f"defense against {name}s percent", rf"(\d+)% defense bonus against {name}s"))

ITEM_BONUS = {
    "HP": ("MaxHpB", "HPBonus"), "defense": ("Ac", "ACBonus"), "XP percent": (None, "XPBonusPercent"),
    "gold percent": (None, "CoinBonusPercent"), "physical attack percent": (None, "APBonusPercent"),
    "weight": (None, "MaxWeightBonus"), "magic": ("ChaB", "CharismaBonus"), "battle points": (None, "NPBonus"),
    "fire resistance": ("FireR", "FlameResistance"), "ice resistance": ("ColdR", "GlacierResistance"),
    "lightning resistance": ("LightningR", "LightningResistance"),
    "attack against monsters percent": (None, "FamilyAllApBonus"),
    "defense against monsters percent": (None, "FamilyAllACBonus"),
    "attack against warriors percent": (None, "WarriorApBonus"), "defense against warriors percent": (None, "WarriorACBonus"),
    "attack against rogues percent": (None, "RougueApBonus"), "defense against rogues percent": (None, "RougueACBonus"),
    "attack against mages percent": (None, "MageApBonus"), "defense against mages percent": (None, "MageACBonus"),
    "attack against priests percent": (None, "PrestApBonus"), "defense against priests percent": (None, "PrestACBonus"),
}


def promised(details):
    out = {}
    for line in details:
        for key, pattern in TEXT_BONUS:
            m = re.search(pattern, re.sub(r"\s+", " ", line.strip()), re.I)
            if m:
                if key in out:
                    raise SystemExit(f"two lines give {key}: {details}")
                out[key] = int(next(g for g in m.groups() if g))
    return out


class Client:
    """The client's items, set bonuses, exchange groups, mounts and pets."""

    def __init__(self, build):
        self.items = {}
        for path in glob.glob(os.path.join(build, "dump_ram_ITEMEXT_*.jsonl")):
            self.items.update({r["Num"]: r for r in rows(path)})
        self.bonus = {r["SetIndex"]: r for r in rows(os.path.join(build, "dump_ram_SET_ITEM.jsonl"))}
        self.groups = {}
        for r in rows(os.path.join(build, "data/assets/pak_data_assets.jsonl")):
            if "/ItemChangeGroups/" in r["path"]:
                name = r["path"].split("/")[-1].removesuffix(".uasset")
                self.groups[name] = set(r["exports"][0]["Properties"]["ExchangeableItemArray"])
        for r in rows(os.path.join(build, "data/database/pak_mmo_datatables.jsonl")):
            if r["path"].endswith("/Mount/DT_MountInfoDB.uasset"):
                self.mounts = {v["ItemNum"]: v for v in r["exports"][0]["Rows"].values()}
            if r["path"].endswith("/Pet/DT_PetInfoDB.uasset"):
                self.pets = {v["ItemNum"]: v for v in r["exports"][0]["Rows"].values()}

    def named(self, pattern, among=None):
        numbers = self.items if among is None else among
        return sorted(n for n in numbers if n in self.items and re.fullmatch(pattern, self.items[n]["strName"].strip(), re.I))

    def one(self, pattern, among=None):
        found = self.named(pattern, among)
        if len(found) != 1:
            raise SystemExit(f"{pattern}: {found}")
        return found[0]

    def has(self, numbers):
        out = {}
        for key, (column, bonus) in ITEM_BONUS.items():
            total = sum((self.items[n][column] if column else 0) + self.bonus.get(n, {}).get(bonus, 0) for n in numbers)
            if total:
                out[key] = total
        return out


def differences(client, product, numbers):
    shop, item = promised(product["details"]), client.has(numbers)
    return [
        f"{k}: shop {shop.get(k, 0)}, client {item.get(k, 0)}"
        for k in ITEM_BONUS
        if shop.get(k, 0) != item.get(k, 0)
    ]


# --- one rule per kind of product --------------------------------------------------------------------


def link(number, count, hours, status, basis, uses=None):
    return {"item_id": number, "item_count": count, "use_count": uses, "duration_hours": hours, "status": status, "basis": basis}


def by_bonuses(client, product, numbers, basis):
    """Gear: verified when every promised bonus is the item's, observed when one differs."""
    diff = differences(client, product, numbers)
    status = "observed" if diff else "verified"
    note = "; differs: " + ", ".join(diff) if diff else "; every bonus agrees"
    return [link(n, 1, MONTH_HOURS, status, basis + note) for n in numbers]


def costume(client, p, who):
    family, gender, kind = re.fullmatch(r"(.+) Armor \((Male|Female)\) \((HP Bonus|Defense)\)", p["name"], re.I).groups()
    variant = 0 if kind.lower() == "hp bonus" else 1
    numbers = []
    for group in ("Helmet", "Pauldron"):
        # The client names its exchange groups after the price in Rise Cash.
        among = [n for n in client.groups[f"{p['price']}{group}"]
                 if client.items[n]["Race"] == RACE[who] and n % 10 == variant]
        part = "Helmet" if group == "Helmet" else "Armor"
        numbers.append(client.one(rf"{family}( Protector)? +(Body )?(Helmet|Body)? ?(Armor|{part}) ?\(.*", among))
    basis = f"shop name, price ({p['price']} Rise Cash = the client's exchange group), race and variant: helmet and body"
    if p["product_id"] == RHINO_DEFENSE:
        return [link(n, 1, MONTH_HOURS, "guessed", K200_RHINO) for n in numbers]
    return by_bonuses(client, p, numbers, basis)


def wing_or_cape(client, p):
    name = p["name"]
    m = re.fullmatch(r"(.+?) \((HP Bonus|Defense)\)", name, re.I)
    if m:
        variant = 0 if m.group(2).lower() == "hp bonus" else 1
        number = client.one(re.escape(m.group(1)), [n for n in client.groups["WingExchange"] if n % 10 == variant])
        return by_bonuses(client, p, [number], "name and variant in the client's exchange group WingExchange")
    if name.endswith("Cloak") or name.startswith("Cape"):
        group = "CloakExchange" if p["price"] == 400 else "CloakExchangeNew"
        return by_bonuses(client, p, [client.one(re.escape(name), client.groups[group])],
                          f"name in the client's exchange group {group}")
    stem = re.sub(r" Wings?$", "", name)
    number = client.one(re.escape(stem) + r"( Wings?( \(Event\))?)?", client.groups["WingExchangeNews"])
    return by_bonuses(client, p, [number], "name in the client's exchange group WingExchangeNews")


def matta(client, p):
    colour, enemy, kind = re.fullmatch(r"(\w+) Matta \((\w+) (Ap|Def) \d%\)", p["name"]).groups()
    word = "Attack" if kind == "Ap" else "Defense"
    number = client.one(rf"{colour} Matta \({enemy} {word}\)", client.groups["MattaExchange"])
    return by_bonuses(client, p, [number], "colour, class and kind in the client's exchange group MattaExchange")


REGALIA = {"Apex Predator": 810413100, "Peace": 810413200, "Awakening": 810413700, "Spirit": 810414400}


def regalia(client, p):
    name = re.fullmatch(r"Regalia of (.+) \(Left Item Slot\)", p["name"]).group(1)
    number = client.one(f"Regalia of {name}", [n for n, i in client.items.items() if i["Slot"] == 121])
    assert number == REGALIA[name]
    return by_bonuses(client, p, [number], "name; Left Item Slot is the client's slot code 121 (its twin of code 120 is the other slot)")


PETS = {  # the picture of the pet window and the shop's picture show the same animal
    "Dalmatian": 508149220, "Gray Wolf": 508149230, "Otto": 508149400, "Puppy (Domino)": 508149290,
    "Beavae": 508149370, "Kitty (Burmilla)": 508149210,
}


def pet(client, p):
    if p["name"] == "Kitty (Siamese)":
        assert client.pets[508149190]["NameShow"] == "Kitty (Siamese)"
        assert client.items[508149200]["strName"] == "Kitty (Siamese)"
        return [link(508149200, 1, MONTH_HOURS, "guessed", K200_SIAMESE)]
    number = PETS[p["name"]]
    assert number in client.pets and client.items[number]["Duration"] == MONTH_HOURS
    return [link(number, 1, MONTH_HOURS, "verified", "the only item of the client's pet table with this name and the shop's picture; 720 hours")]


def mount(client, p):
    if p["name"] == "Chubby":
        number = 800450010
        assert [n for n, m in client.mounts.items() if m["NameShow"] == "Chubby"] == [number]
        basis = "the only Chubby of the client's mount table, same picture as the shop (the item is named Armored beast)"
    else:
        number = client.one(re.escape(p["name"]), client.mounts)
        basis = "the only item of the client's mount table with this name"
    assert client.mounts[number]["Speed"] == 900 and "Movement speed 90." in p["details"][0]
    assert client.items[number]["Duration"] == MONTH_HOURS
    return [link(number, 1, MONTH_HOURS, "verified", basis + "; speed and 720 hours agree")]


def emote(client, p):
    name = p["name"].replace("'", "")  # the item is named "Ill kill you"
    number = client.one(re.escape(name), [n for n, i in client.items.items() if i["Kind"] == 223])
    return [link(number, 1, MONTH_HOURS, "verified", "the only emote item with this name")]


TIMED_SCROLL = "the shop does not say how many uses it sells; the item holds {uses}"
# Shop name -> (item, status, basis). Every item is the only one with the name or the text given.
SINGLE = {
    "Tome of Destruction": (508150105, "verified", "name and text"),
    "Arcana Scroll": (810411200, "observed", "name and text; one piece, as the shop names no number"),
    "Lucky Charm": (379258000, "observed", "name and text; one piece, as the shop names no number"),
    "Repair Hammer": (810417000, "verified", "name and text; the fan guide names the Rise Cash price and a pack of 20, the item's 20 uses"),
    "Magic Puppet": (810413000, "observed", "name; the fan guide names the Rise Cash price and one piece"),
    "Power Up": (810411000, "observed", "name; the fan guide names the Rise Cash price and one piece"),
    "Skill Recovery Scroll": (389046000, "observed", "name; the shop's text tells when to use it, the item's what it does"),
    "Redemption Scroll": (389041000, "verified", "name and text; the fan guide names the same price"),
    "Quiver of Eternity": (391010101, "verified", "name and text"),
    "Export Character Scroll": (810412000, "verified", "name and text"),
    "Gender Change": (810411700, "verified", "name and text"),
    "Faction Change Scroll": (810410500, "verified", "name and text"),
    "Name Change Scroll": (810410200, "verified", "text; the item is named Character Name Change"),
    "Reset Scroll": (810410600, "verified", "name and text"),
    "Relic (+1)": (620011001, "verified", "name and text"),
    "Mega health potion 1000x": (810410700, "verified", "name, 800 HP and 1000 uses"),
    "Mega mana potion 1000x": (810410800, "verified", "name, 2000 MP and 1000 uses"),
    "Defense Scroll": (800010000, "guessed", "250 defense; " + TIMED_SCROLL),
    "Great Defense Scroll": (800017000, "guessed", "300 defense; sold at 110 and at 495 with one text; " + TIMED_SCROLL),
    "HP Scroll": (800013000, "observed", "1500 HP; the number on the shop's picture is 50", 50),
    "Great HP Scroll": (800016000, "guessed", "2500 HP; sold at 110 and at 495 with one text; " + TIMED_SCROLL),
    "Attack Scroll": (800014000, "guessed", "name; sold at 50 and at 200 with one text; " + TIMED_SCROLL),
    "Speed Scroll": (379129000, "guessed", "movement speed for 1 hour; " + TIMED_SCROLL),
    "Heroism Scroll": (800023000, "guessed", "name and text; " + TIMED_SCROLL),
    "Scroll of Valor": (800027000, "guessed", "name and text; " + TIMED_SCROLL),
    "XP Boost Scroll (Lv1-50)": (810411300, "guessed", "100 % and levels; " + TIMED_SCROLL),
    "XP Boost Scroll (Lv1-60)": (810411400, "guessed", "60 % and levels; " + TIMED_SCROLL),
    "XP Boost Scroll (Lv1-70)": (810411500, "guessed", "30 % and levels; " + TIMED_SCROLL),
    "XP Boost Scroll (Lv70-75)": (810411800, "guessed", "20 %, but the item says levels 1-75; " + TIMED_SCROLL),
    "XP Boost Scroll (Lv1-85)": (810411900, "guessed", "15 % and levels; " + TIMED_SCROLL),
    "Eternal Heritage": (800026000, "verified", "name and text; the shop's text says 30x", 30),
}
TIMED = {
    "Bag Expansion": (700011001, "verified", "name; one month = the item's 720 hours"),
    "Magical Looter": (800751000, "verified", "name and text"),
}
PLUS = {"Mega health potion (Plus) 5000x": 810415700, "Mega mana potion (Plus) 5000x": 810415800}
PREMIUM = re.compile(r"(Complete|Craft|XP|Battle|Farm|Elite) Premium")
PREMIUM_TYPE = {"Elite": ["elite"], "Farm": ["farm"], "XP": ["xp"], "Battle": ["battle"], "Craft": ["craft"],
                "Complete": ["farm", "xp", "battle"]}
PREMIUM_ITEM = {"Elite": 810410100, "Farm": 810416100, "Battle": 810416200, "XP": 810416300, "Complete": 810416400}
# K200 (user, 2026-12-20): the open products of Task 25, decided. Their rows stay `guessed`, and they
# are on sale all the same: an approved exception to K196 (2).
K200 = "K200 (user): "
K200_USES = {  # product -> uses of the one item
    276: 10, 278: 10, 165: 10,  # Great HP, Great Defense for 110; Attack Scroll for 50
    277: 50, 279: 50, 166: 50, 169: 50,  # the same for 495 and 200; Speed Scroll
    162: 30, 284: 20, 498: 20, 331: 10, 478: 10,  # Defense, Heroism, Valor
    182: 1, 183: 1, 184: 1, 275: 1, 290: 1,  # XP Boost
}
TEKIR = 800450220
K200_MOUNT = K200 + "the mount of the text is Tekir, for 30 days"
K200_SIAMESE = K200 + "the item that carries the name; 508149190 has the shop's picture and the name in the pet window"
RHINO_DEFENSE = 427
K200_RHINO = K200 + "Defense, as the name says; the shop's text said HP 300 and is corrected after the other Defense costumes"
# The text of the shop's own Rhino Armor (Female) (Defense), which replaces the wrong one.
DEFENSE_TEXT_OF = 428
K200_PRODUCTS = set(K200_USES) | {329, 507, 54, RHINO_DEFENSE}
REWARD = "additional reward of the premium: "
REWARDS = {
    "Farm": [
        link(810411200, 1, None, "observed", REWARD + "Arcana Scroll 1x"),
        link(810413000, 1, None, "observed", REWARD + "Magic Puppet 1x"),
        link(810417000, 1, None, "observed", REWARD + "Repair Hammer 10x, read as uses like the potions", 10),
    ],
    "XP": [
        link(810413000, 2, None, "observed", REWARD + "Magic Puppet 2x"),
        link(810411000, 1, None, "observed", REWARD + "Power Up Scroll 1x"),
        link(810417000, 1, None, "observed", REWARD + "Repair Hammer 10x, read as uses like the potions", 10),
        link(810410800, 1, None, "observed", REWARD + "Mega Mana Potion 1000x", 1000),
        link(810410700, 1, None, "observed", REWARD + "Mega HP Potion 1000x", 1000),
    ],
    "Battle": [
        link(810410800, 1, None, "observed", REWARD + "Mega Mana Potion 2000x", 2000),
        link(810410700, 1, None, "observed", REWARD + "Mega HP Potion 2000x", 2000),
        link(800016000, 1, None, "observed", REWARD + "2500 HP Scroll 50x", 50),
        link(800017000, 1, None, "observed", REWARD + "300 AC Scroll 50x", 50),
    ],
    "Craft": [
        link(700012001, 1, MONTH_HOURS, "observed", REWARD + "Material bag (30 days)"),
        link(TEKIR, 1, MONTH_HOURS, "guessed", K200_MOUNT),
    ],
    "Complete": [],
    "Elite": [],
}
NO_ITEM = {
    "Watcher": "no item of the client has this name or text",
    "Spin Coin Key (1x)": "a key of the shop's own wheel: no item of the client",
    "Spin Coin Key (10x)": "a key of the shop's own wheel: no item of the client",
}


def links(client, p, who):
    name = p["name"]
    if "costumes" in p["categories"]:
        return costume(client, p, who)
    if name.endswith(("Wing", "Cloak")) or re.search(r"[Ww]ings \(|^Wings of|^Cape of", name):
        return wing_or_cape(client, p)
    if " Matta (" in name:
        return matta(client, p)
    if name.startswith("Regalia"):
        return regalia(client, p)
    if "pets" in p["categories"]:
        return pet(client, p)
    if "mounts" in p["categories"]:
        return mount(client, p)
    if p["details"][0] == "Dance":
        return emote(client, p)
    if PREMIUM.match(name):
        return REWARDS[PREMIUM.match(name).group(1)]
    if name in NO_ITEM:
        return []
    if name in PLUS:
        return [link(PLUS[name], 1, None, "verified", "name and text; the name says 5000x", 5000)]
    if name in TIMED:
        number, status, basis = TIMED[name]
        assert client.items[number]["strName"] == name
        return [link(number, 1, MONTH_HOURS, status, basis)]
    number, status, basis, *uses = SINGLE[name]
    if p["product_id"] in K200_USES:
        uses = [K200_USES[p["product_id"]]]
        basis = K200 + f"{uses[0]} use{'' if uses[0] == 1 else 's'}; " + basis.split("; the shop does not say")[0]
    item = client.items[number]
    same = sorted(n for n, i in client.items.items() if i["strName"] == item["strName"])
    assert same == [number], (name, same)
    return [link(number, 1, None, status, basis.format(uses=item["Duration"]), *uses)]


def premiums(client, p):
    m = PREMIUM.match(p["name"])
    if not m:
        return []
    kind = m.group(1)
    if kind == "Craft":
        status, basis = "guessed", "K199 (user): 720 hours; the client has no item of this premium"
    else:
        item = client.items[PREMIUM_ITEM[kind]]
        assert (item["strName"], item["Duration"]) == (f"{kind} Premium", MONTH_HOURS)
        status, basis = "verified", f"name; the client's item {item['Num']} of this premium lasts 720 hours"
        if kind == "Complete":
            status = "observed"
            basis = f"the text switches between Farm, Battle and XP; the client's item {item['Num']} lasts 720 hours"
    return [{"premium_type": t, "duration_hours": MONTH_HOURS, "status": status, "basis": basis}
            for t in PREMIUM_TYPE[kind]]


def product(client, p, pages, sort_order, texts):
    nation = cls = gender = None
    if p["restriction"]:
        a, b = re.fullmatch(r"(\w+) \[(\w+)\]", p["restriction"]).groups()
        nation, cls = NATION[a], CLASS[b]
    m = re.search(r"\((Male|Female)\)", p["name"])
    if m:
        gender = GENDER[m.group(1)]
    shop = tuple(p["filters"].get(k, []) for k in ("nation", "class", "gender"))
    ours = tuple([x[1]] if x else [] for x in (nation, cls, gender))
    if shop != ours:
        raise SystemExit(f"{p['product_id']}: the shop's filter lists say {shop}, the text {ours}")
    text = "\n".join(texts[DEFENSE_TEXT_OF] if p["product_id"] == RHINO_DEFENSE else p["details"])
    month = re.search(r"^Lasts 30 days\.$|^\[30 Days\]$|for 1 month\.$", text, re.M)
    level = re.search(r"^Required level: \+?(\d+)$", text, re.M)
    stock = p["stock"]
    if stock is not None:
        stock = 0 if stock == "Stok: Tükendi" else int(re.fullmatch(r"Stok: (\d+) Adet", stock).group(1))
    who = tuple(x[0] if x else None for x in (nation, cls, gender))
    items = links(client, p, who)
    premium = premiums(client, p)
    reason = None
    guessed = [i["basis"] for i in items + premium if i["status"] == "guessed"]
    if not items and not premium:
        reason = NO_ITEM[p["name"]]
    elif guessed and p["product_id"] not in K200_PRODUCTS:
        reason = guessed[0]
    elif p["product_id"] in K200_PRODUCTS:
        assert guessed and all(b.startswith(("K199", "K200")) for b in guessed), p["product_id"]
    if any(i["duration_hours"] for i in items) and not PREMIUM.match(p["name"]) and not month:
        raise SystemExit(f"{p['product_id']}: a time limit the text does not give")
    return {
        "cash_shop_product_id": p["product_id"], "name": p["name"], "description": text, "price": p["price"],
        "currency": p["currency"], "old_price": int(p["old_price"]) if p["old_price"] else None, "stock": stock,
        "duration_days": 30 if month else None, "nation": who[0], "class": who[1], "gender": who[2],
        "required_level": int(level.group(1)) if level else None, "is_on_sale": reason is None,
        "not_on_sale_reason": reason, "sort_order": sort_order, "categories": pages,
        "images": [u.split("/")[-1] for u in p["images"]], "items": items,
        "premiums": premium,
    }


def main(shop, build):
    client = Client(build)
    with open(os.path.join(shop, "data/products.json"), encoding="utf-8") as f:
        source = json.load(f)
    pages = collections.defaultdict(dict)
    for folder in sorted(glob.glob(os.path.join(shop, "data/raw/cat-*"))):
        position = 0
        for path in sorted(glob.glob(os.path.join(folder, "page-*.html"))):
            with open(path, encoding="utf-8") as f:
                for number in re.findall(r"product-item product-(\d+)", f.read()):
                    pages[int(number)][os.path.basename(folder)[4:].replace("-", "_")] = position
                    position += 1
    for p in source:
        assert sorted(pages[p["product_id"]]) == sorted(c.replace("-", "_") for c in p["categories"]), p["product_id"]
    texts = {p["product_id"]: p["details"] for p in source}
    out = [product(client, p, pages[p["product_id"]], k, texts) for k, p in enumerate(source)]
    with open(OUTPUT, "w", encoding="utf-8", newline="\n") as f:
        f.write("[\n" + ",\n".join(json.dumps(p, ensure_ascii=False) for p in out) + "\n]\n")
    print(len(out), "products,", sum(p["is_on_sale"] for p in out), "on sale")
    print(collections.Counter(i["status"] for p in out for i in p["items"]))


if __name__ == "__main__":
    main(*sys.argv[1:])
