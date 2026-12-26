"""Cuts small golden fixtures out of the official recordings: records no golden holds yet.

    python cut_goldens.py <capture directory> [--new <recording of build 2026-12-17>]

Writes tests/golden/2026-12-04/phase8/ (tcp-rows, udp-rows, npc-updates) and, with --new,
tests/golden/2026-12-17/ (udp-params), each with its description in fixtures.toml.

Identities: every actor, character, user and party id is replaced in place by a made-up number of
the same width (equal ids keep equal numbers inside one file); a record with a masked text (a name,
a key, a hash) is not cut at all. Then every record is scanned, at every bit offset, for the player
names the recordings show and for every replaced id of a character or user. A hit stops the script
and nothing is written.
"""

import argparse
import collections
import json
from pathlib import Path

import drop_tables
from layouts import ROOT, Layouts, Unresolved, load, read_fields
from masking import Hidden
from zone_tcp import Decoder, records
from zone_udp import Short, walk

PER_RECORD = 5  # of one kind from one recording
OLD = {
    "official": "phase3-official-20261212-173003_00001_20261212173003.pcapng",
    "party": "full-proxy-20261206-190608_00001_20261206190615.pcapng",
    "quests": "proxy-20261210-220526_00001_20261210220537.pcapng",
}
TCP = ("actor_state_flag_00", "stand_up_request", "buff_cancel_request", "magic_attack_arrow_apply",
       "magic_type3_time_damage_self", "ai_play_montage", "send_remove_skill_lock", "skill_lock_removed_broadcast",
       "town_teleport_reject", "event_score_update", "party_membership_set", "party_seeking_set",
       "party_invite", "party_member_remove_skill")
IDS = ("actor_id", "caster_actor_id", "target_actor_id", "secondary_target_actor_id", "character_id", "user_id", "party_id")
PERSONAL = ("character_id", "user_id")
UDP = {
    "ModularPlayerCharacter_C": ("TryToLootBox", "LootItem", "RegeneServer", "Server_ClientReviveReady", "SendServerShopBuying",
                                 "AcceptQuest", "ClinetNewAcceptQuest", "ServerGiveQuest", "ClinetGiveQuest",
                                 "ClientReciveCraftInfo", "ChangeAbilty"),
    "SocialSystemComponent_C": ("Client_CraftSytemXp", "Server_PossesObject", "Client_ObjectEventLogMessage",
                                "Server_PossesFishSlot", "Client_PossesFishMessage"),
    "MMOPlayerController_C": ("Client_UpdateServerTime", "ClientSetRotation"),
}
NEW = ("AcceptQuest", "ClinetNewAcceptQuest", "SendClinetUpdateQuestTask", "TurnInQuest", "ClinetCoplateAcceptQuest",
       "Server_TeleportQuestSlot", "AddInfoLogWindow", "ChangePlayerLvlClinet", "DestroyInventoryStack",
       "DestroyInventoryStackClinet", "OpenLootContainer", "LootItem", "ServerBagProcess")
ALIAS = {"SocialSystemComponent": "SocialSystemComponent_C"}


class Ids:
    """Made-up numbers: 1001, 1002, ... in order of first appearance."""

    def __init__(self):
        self.map = {}

    def of(self, original):
        return self.map.setdefault(original, 1001 + len(self.map))


def bits_hex(bits):
    return bits.v.to_bytes((bits.n + 7) // 8, "little").hex()


def hides(value):
    """Whether a masked text that is not empty stands anywhere in the values."""
    if isinstance(value, Hidden):
        return len(value) > 0
    if hasattr(value, "maps"):
        value = value.maps[0]
    if isinstance(value, dict):
        return any(hides(v) for v in value.values())
    return isinstance(value, list) and any(hides(v) for v in value)


def names_of(path):
    """Every player's name the recording shows, masked."""
    names = set()
    for _, port, found in records(path):
        if not 20000 <= port < 30000:
            continue
        decoder = Decoder()
        for _, _, s2c, payload in found:
            if not (s2c and payload[:2] == b"\x03\x05"):
                continue
            name, v = decoder.decode(s2c, payload)
            for e in v["entries"] if name == "actor_spawn_full_list" else []:
                c = e["character"]
                if c["unit_type"] in (0, 4):
                    body = c.maps[0].get("full_body") or c.maps[0].get("short_body")
                    names |= {e.maps[0].get("actor_name"), body.maps[0].get("player_name") if body else None}
    table, layouts = drop_tables.handles(drop_tables.BOX), Layouts()
    for _, _, e in walk(path):
        if e["kind"] == "props" and e["own"] and e["cls"] == drop_tables.BOX and e["open"]:
            try:
                names.add(drop_tables.tape(layouts, table, e["bits"]).get("OwnerID"))
            except Short:
                pass
    return {n for n in names if n is not None and len(n) >= 3}


def scan(hex_text, names, personal, where):
    value = int.from_bytes(bytes.fromhex(hex_text), "little")
    for shift in range(8):
        data = (value >> shift).to_bytes(len(hex_text) // 2 + 1, "little")
        if any(n.found_in(data) for n in names) or any(p in data for p in personal):
            raise SystemExit("an identity is left in %s; nothing written" % where)


def cut_tcp(path, file, ids, out):
    done = collections.Counter()
    for _, port, found in records(path):
        if not 20000 <= port < 30000:
            continue
        decoder = Decoder()
        for _, frame, s2c, payload in found:
            if not payload:
                continue
            decoder.spans = []
            name, values = decoder.decode(s2c, payload)
            if name not in TCP or done[name] >= PER_RECORD or hides(values):
                continue
            done[name] += 1
            data, replaced = bytearray(payload), set()
            for field, at, size in dict.fromkeys(decoder.spans):
                original = int.from_bytes(payload[at : at + size], "little")
                if field in IDS and original not in (0, (1 << (8 * size)) - 1):
                    data[at : at + size] = ids.of((field in PERSONAL, original)).to_bytes(size, "little")
                    replaced.add(field)
            if Decoder().decode(s2c, bytes(data))[0] != name:
                raise SystemExit("%s#%d does not read after the replacement" % (file, frame))
            out.append({"dir": "s2c" if s2c else "c2s", "opcode": payload[0], "record": name, "payload_hex": bytes(data).hex(),
                        "replaced": sorted(replaced), "source_ref": "%s#%d" % (file, frame)})


def cut_udp(path, file, out, updates):
    layouts = Layouts()
    classes = {c["name"]: c.get("net_field_count") for c in load("catalog/builds/2026-12-04/udp/classes.toml")["class"]}
    index = {(r["class"], r["index"]): r["name"] for r in load("catalog/builds/2026-12-04/udp/rpcs.toml")["rpc"] if "index" in r}
    table = drop_tables.handles(drop_tables.NPC)
    done, forms = collections.Counter(), collections.Counter()
    for session, _, e in walk(path):
        cls = ALIAS.get(e.get("cls"), e.get("cls"))
        if e["kind"] == "fields" and cls in UDP:
            for i, payload in read_fields(e["bits"], classes[cls]):
                name = index.get((cls, i))
                if name not in UDP[cls] or done[name] >= PER_RECORD:
                    continue
                try:
                    if hides(layouts.params(cls, name, payload)):
                        continue
                except Unresolved:
                    continue
                done[name] += 1
                out.append({"session": session, "dir": "s2c" if e["s2c"] else "c2s", "class": cls, "rpc": name, "field_index": i,
                            "param_bits": payload.n, "param_hex": bits_hex(payload), "source_ref": "%s#%d" % (file, e["frame"])})
        elif updates is not None and e["kind"] == "props" and e["own"] and cls == drop_tables.NPC and not e["open"]:
            fields = drop_tables.tape(layouts, table, e["bits"])
            form = (tuple(sorted(fields)), fields.get("bHidden"), fields.get("hp") == 0)
            if set(fields) <= {"hp", "bHidden"} and forms[form] < 12:
                forms[form] += 1
                updates.append({"session": session, "dir": "s2c", "class": cls, "fields": sorted(fields), "tape_bits": e["bits"].n,
                                "tape_hex": bits_hex(e["bits"]), "source_ref": "%s#%d" % (file, e["frame"])})


def cut_new(path, out):
    layouts = Layouts()
    count, names = drop_tables.build("2026-12-17")[drop_tables.PAWN]
    done = collections.Counter()
    for session, _, e in walk(path):
        if e["kind"] != "fields" or e["cls"] != drop_tables.PAWN:
            continue
        for i, payload in read_fields(e["bits"], count):
            name = names.get(i)
            if name not in NEW or done[name] >= (12 if name == "ChangePlayerLvlClinet" else PER_RECORD):
                continue
            try:
                if hides(layouts.params(drop_tables.PAWN, name, payload)):
                    continue
            except Unresolved:
                if name != "AddInfoLogWindow":  # its text has no catalog type yet; the bits are kept for it
                    continue
            done[name] += 1
            out.append({"session": session, "dir": "s2c" if e["s2c"] else "c2s", "class": drop_tables.PAWN, "rpc": name,
                        "field_index": i, "param_bits": payload.n, "param_hex": bits_hex(payload),
                        "source_ref": "official recording of 2026-12-22, 20:09#%d" % e["frame"]})


def write(folder, build, files):
    folder.mkdir(parents=True, exist_ok=True)
    text = ['build = "%s"\n' % build, "# Generated by tools/drop-tables/cut_goldens.py; do not edit by hand.\n"]
    for name, (rows, key, source, description, method) in files.items():
        with open(folder / (name + ".jsonl"), "w", encoding="utf8", newline="\n") as f:
            for row in rows:
                f.write(json.dumps(row, separators=(",", ":")) + "\n")
        counts = collections.Counter(row[key] if isinstance(row[key], str) else "+".join(row[key]) for row in rows)
        text.append("[%s]\nmin_samples = %d\nrecords = %d\nsource = %s\ndescription = %s\n" % (
            name, len(rows), len(rows), json.dumps(source), json.dumps(description)))
        text.append("[%s.records_per_kind]\n%s\n" % (name, "\n".join('"%s" = %d' % x for x in sorted(counts.items()))))
        text.append("[%s.sanitization]\nmethod = %s\n" % (name, json.dumps(method)))
    (folder / "fixtures.toml").write_text("\n".join(text), encoding="utf8", newline="\n")


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("captures")
    p.add_argument("--new")
    a = p.parse_args()
    ids, tcp, udp, updates, params, names = Ids(), [], [], [], [], set()
    for tag, file in OLD.items():
        path = Path(a.captures) / file
        names |= names_of(path)
        cut_tcp(path, file, ids, tcp)
        cut_udp(path, file, udp, updates if tag == "official" else None)
    if a.new:
        names |= names_of(a.new)
        cut_new(a.new, params)
    if len(names) < 10:
        raise SystemExit("only %d player names found: the leak scan would prove nothing" % len(names))
    personal = {original.to_bytes(4, "little") for (person, original) in ids.map if person}
    for row in tcp + udp + updates + params:
        scan(row.get("payload_hex") or row.get("param_hex") or row.get("tape_hex") or "00", names, personal, row["source_ref"])
    checked = "Scanned at every bit offset for the %d player names the recordings show and for every replaced character id: none left." % len(names)
    source, root = ", ".join(OLD.values()), ROOT / "tests/golden"
    write(root / "2026-12-04/phase8", "2026-12-04", {
        "tcp-rows": (tcp, "record", source, "Zone TCP records that no other golden holds, at most %d of a kind per recording: decrypted payload, opcode first." % PER_RECORD,
                     "Every actor, character, user and party id was replaced in place by a made-up number of the same width (field `replaced` names them; equal ids have equal numbers in this file). A record with a player's name is not cut. " + checked),
        "udp-rows": (udp, "rpc", source, "Zone UDP calls that no other golden holds, at most %d of a kind per recording: the parameters only, LSB first, the last byte padded with zeros." % PER_RECORD,
                     "Nothing replaced: a call that carries a player's name or id is not cut. NetGUIDs are numbers of one server run and stay. " + checked),
        "npc-updates": (updates, "fields", OLD["official"], "Property updates of spawned monsters (BP_NPC_Base_C) with only hp and bHidden, at most 12 of a form: a hit, a regeneration tick, the death (hp 0), the corpse's end (bHidden) and the respawn.",
                        "Nothing replaced: the tapes hold hit points and a flag only. " + checked)})
    if a.new:
        write(root / "2026-12-17", "2026-12-17", {
            "udp-params": (params, "rpc", "official recording of 2026-12-22, 20:09", "Calls on the player's pawn in the client build 2026-12-17: the parameters only, LSB first. field_index is this build's (tools/drop-tables/builds/2026-12-17.toml); the layouts are those of 2026-12-04.",
                           "Nothing replaced: a call that carries a player's name or id is not cut. " + checked)})
    print("tcp %d, udp %d, npc updates %d, new build %d; %d names scanned" % (len(tcp), len(udp), len(updates), len(params), len(names)))
    for rows, key in ((tcp, "record"), (udp, "rpc"), (params, "rpc")):
        print(dict(collections.Counter(r[key] for r in rows)))


if __name__ == "__main__":
    main()
