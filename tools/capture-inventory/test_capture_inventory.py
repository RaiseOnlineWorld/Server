"""python -m unittest discover -s tools/capture-inventory  (needs no recording and no reader)"""

import copy
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

import capture_tally
import compare_catalog
import mark_verified
from capture_tally import Tally, classify, odd_values, of_class
from compare_catalog import Catalog, compare

ROOT = Path(__file__).resolve().parents[2]
FILES = {
    "tcp/opcodes/a.toml": """
[[opcode]]
id = 0x10
sub_opcodes = [
  { sub_id = 1, direction = "s2c", name = "one", phase = 4, impl = "implemented", source = "seen", status = "verified" },
  { sub_id = 2, direction = "s2c", name = "two", phase = 6, impl = "none", source = "Status: never captured (D1)", status = "guessed" },
]
""",
    "udp/rpcs/c.toml": """
[[rpc]]
class = "C"
name = "Alpha"
direction = "s2c"
phase = 8
impl = "stub"
source = "table"

[[rpc]]
class = "C"
name = "Quiet"
direction = "s2c"
phase = 8
impl = "implemented"
source = "table"
never_sent = { decision = "K370", reason = "never in a recording" }

[[rpc]]
class = "C"
name = "Asked"
direction = "c2s"
phase = 8
impl = "implemented"
source = "table"
refusal = { level = "low", answer = "none", decision = "K219", reason = "no client sends it" }
""",
    "udp/nmt.toml": '[[nmt]]\nid = 5\nname = "Login"\nimpl = "implemented"\nstatus = "verified"\nphase = 1\n',
    "builds/b/udp/rpcs.toml": """
rpc = [
  { class = "C", name = "Alpha", index = 7 },
  { class = "C", name = "Gamma", index = 9 },
  { class = "C", name = "Gone", removed = true },
]
""",
    "implementation-matrix.toml": 'closed_phase = 0\n[[unnamed]]\nid = "rpc:C:s2c:b:8"\n',
}
SEEN = {"count": 3, "min": 1, "max": 2, "first": "10:00:00", "last": "11:00:00"}
TALLY = {
    "build": "b",
    "tcp": [{"op": 0x10, "sub": 1, "direction": "s2c", "records": {"one": 3}, **SEEN}],
    "tcp_odd_enums": [], "udp_control": [], "udp_calls": [], "udp_odd_enums": [], "udp_opens": [],
    "udp_unread": [], "other_tcp": [],
}


class Compare(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        for name, text in FILES.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, "utf8")
        self.catalog = Catalog(self.root, "b")

    def result(self, **sections):
        return compare({**copy.deepcopy(TALLY), **sections}, self.catalog)

    def test_a_known_message_gives_no_row(self):
        self.assertEqual(self.result(), {**{k: [] for k in "ABCDEF"}, "reopen": []})

    def test_an_unknown_opcode_and_an_unknown_sub_opcode_are_new(self):
        out = self.result(tcp=[
            {"op": 0x99, "sub": 1, "direction": "s2c", "records": {"NOT DECODED": 3}, **SEEN},
            {"op": 0x10, "sub": 3, "direction": "s2c", "records": {"NOT DECODED": 3}, **SEEN},
            {"op": 0x10, "sub": 1, "direction": "c2s", "records": {"NOT DECODED": 3}, **SEEN},
        ])
        self.assertEqual([(m, t.split(": ")[0]) for m, t in out["A"]], [
            ("NEW", "tcp:0x99/0x01:s2c"), ("NEW", "tcp:0x10/0x03:s2c"), ("NEW", "tcp:0x10/0x01:c2s")])
        self.assertEqual(out["D"], [], "a message the catalog does not have is no layout error")

    def test_a_seen_message_without_code_and_one_called_never_captured(self):
        out = self.result(tcp=[{"op": 0x10, "sub": 2, "direction": "s2c", "records": {"two": 3}, **SEEN}])
        self.assertEqual(len(out["B"]), 1)
        self.assertEqual(len(out["C"]), 1)
        self.assertIn("tcp:0x10:two (phase 6, none)", out["B"][0])
        self.catalog.tcp[0x10, "s2c"][1]["source"] += "; recorded on 2026-12-22"
        self.assertEqual(self.result(tcp=[{"op": 0x10, "sub": 2, "direction": "s2c", "records": {"two": 3}, **SEEN}])["C"], [])

    def test_a_layout_that_does_not_read_is_listed_with_its_share(self):
        out = self.result(tcp=[{"op": 0x10, "sub": 1, "direction": "s2c", "records": {"one": 2, "NOT DECODED": 1}, **SEEN}])
        self.assertIn("1 of 3 do not read", out["D"][0])

    def test_an_index_without_a_name_shows_its_neighbours(self):
        call = {"class": "C", "name": None, "direction": "s2c", "layout": {"no name": 3}, "payloads": {"1": 3}, **SEEN}
        out = self.result(udp_calls=[{**call, "index": 8}, {**call, "index": 10}])
        self.assertEqual([m for m, _ in out["A"]], ["entered", "NEW"], "index 8 is in the matrix settings")
        self.assertIn("between Alpha (7) and Gamma (9)", out["A"][0][1])
        self.assertTrue(out["A"][1][1].endswith("between Gamma (9)"))

    def test_a_call_by_name(self):
        call = {"class": "C", "name": "Alpha", "index": 7, "direction": "c2s", "layout": {"reads": 2, "does not read": 1}, **SEEN}
        out = self.result(udp_calls=[call])
        self.assertIn("rpc:C.Alpha (phase 8, stub)", out["B"][0])
        self.assertEqual(len(out["D"]), 2, "the direction and the layout")

    def test_control_messages_and_enum_numbers(self):
        out = self.result(
            udp_control=[{"id": 5, "direction": "c2s", **SEEN}, {"id": 40, "direction": "c2s", **SEEN}],
            udp_odd_enums=[{"class": "C", "name": "Alpha", "direction": "s2c", "param": "Kind", "value": 77, **SEEN}])
        self.assertEqual([t.split(": ")[0] for _, t in out["A"]], ["nmt:40:c2s", "rpc:C.Alpha:Kind=77"])

    def test_a_recorded_never_sent_or_refused_row_is_listed_for_reopening(self):
        call = {"layout": {"reads": 3}, **SEEN}
        out = self.result(recording="official-1.pcapng", udp_calls=[
            {**call, "class": "C", "name": "Quiet", "index": 11, "direction": "s2c"},
            {**call, "class": "C", "name": "Asked", "index": 12, "direction": "c2s"},
            {**call, "class": "C", "name": "Alpha", "index": 7, "direction": "s2c"},
        ])
        self.assertEqual(out["F"], [
            "rpc:C.Quiet (never_sent K370, s2c): 3 times, size 1..2, 10:00:00 to 11:00:00 in official-1.pcapng",
            "rpc:C.Asked (refusal K219, c2s): 3 times, size 1..2, 10:00:00 to 11:00:00 in official-1.pcapng",
        ], "a row without a mark is not listed")

    def test_a_never_sent_row_seen_only_in_the_other_direction_is_not_reopened(self):
        call = {"layout": {"reads": 3}, **SEEN}
        out = self.result(udp_calls=[{**call, "class": "C", "name": "Quiet", "index": 11, "direction": "c2s"}])
        self.assertEqual(out["F"], [])
        self.assertEqual(len(out["D"]), 1, "the direction mismatch stays a layout row")

    def test_a_refused_tcp_record_and_a_never_sent_control_message(self):
        self.catalog.tcp[0x10, "s2c"][0]["refusal"] = {"decision": "K219"}
        self.catalog.nmt[5]["never_sent"] = {"decision": "K370"}
        self.catalog.nmt[5]["direction"] = "c2s"
        out = self.result(udp_control=[{"id": 5, "direction": "c2s", **SEEN}])
        self.assertEqual([r.split(":")[0] + ":" + r.split(":")[1].split(" ")[0] for r in out["F"]],
                         ["tcp:0x10", "nmt:Login"])

    def test_reopen_takes_the_marks_off_the_recorded_rows_in_the_catalog(self):
        # K398 (1): a recording that shows a never_sent or refused record opens it again by itself.
        (self.root / "implementation-matrix.toml").write_text("closed_phase = 8\n", "utf8")
        (self.root / "tcp/opcodes/b.toml").write_text("""
[[opcode]]
id = 0x20
name = "blocks"

[[opcode.sub_opcodes]]
sub_id = 1
direction = "s2c"
name = "hidden"
phase = 8
impl = "implemented"
never_sent = { decision = "K398", reason = "never in six sessions" }
source = "table"
status = "guessed"

[[opcode.sub_opcodes.fields]]
name = "value"
""", "utf8")
        (self.root / "udp/nmt.toml").write_text(
            '[[nmt]]\nid = 5\nname = "Login"\nimpl = "implemented"\nstatus = "verified"\nphase = 1\n\n'
            '[[nmt]]\nid = 6\nname = "Failure"\ndirection = "s2c"\nphase = 9\nimpl = "implemented"\n'
            'never_sent = { decision = "K398", reason = "r" }\nsource = "engine"\n\n[[nmt.params]]\nname = "ErrorMsg"\n',
            "utf8")
        rpcs = self.root / "udp/rpcs/c.toml"
        before = rpcs.read_text("utf8")
        call = {"layout": {"reads": 3}, **SEEN}
        tally = {**copy.deepcopy(TALLY), "recording": "official-2.pcapng",
                 "tcp": [{"op": 0x20, "sub": 1, "direction": "s2c", "records": {"hidden": 3}, **SEEN}],
                 "udp_control": [{"id": 6, "direction": "s2c", **SEEN}],
                 "udp_calls": [{**call, "class": "C", "name": "Quiet", "index": 11, "direction": "s2c"},
                               {**call, "class": "C", "name": "Asked", "index": 12, "direction": "c2s"}]}
        path = self.root / "tally.json"
        path.write_text(json.dumps(tally), "utf8")
        args = ["x", str(path), "--catalog", str(self.root), "--reopen"]
        with mock.patch.object(sys, "argv", args), redirect_stdout(io.StringIO()) as printed:
            compare_catalog.main()
        self.assertIn("Reopened in the catalog: 4", printed.getvalue())
        catalog = Catalog(self.root, "b")
        quiet, asked = catalog.rpcs["C", "Quiet"], catalog.rpcs["C", "Asked"]
        hidden = catalog.tcp[0x20, "s2c"][0]
        failure = catalog.nmt[6]
        for record in (quiet, asked, hidden, failure):
            self.assertNotIn("never_sent", record)
            self.assertNotIn("refusal", record)
            self.assertEqual(record["impl"], "none")
            self.assertIn("Reopened by compare_catalog.py --reopen (K398 (1)): official-2.pcapng", record["source"])
        self.assertEqual((quiet["phase"], asked["phase"], hidden["phase"], failure["phase"]), (9, 9, 9, 9),
                         "a closed phase's row moves to the phase in progress")
        self.assertEqual(len(hidden["fields"]), 1, "the sub-tables stay")
        self.assertEqual(catalog.nmt[5]["impl"], "implemented", "an unrecorded row is not touched")
        self.assertEqual(catalog.rpcs["C", "Alpha"]["impl"], "stub")
        after = rpcs.read_text("utf8")
        self.assertEqual(before.split("[[rpc]]")[1], after.split("[[rpc]]")[1], "Alpha's text is unchanged")
        # Nothing is left to reopen.
        self.assertEqual(compare(tally, catalog)["F"], [])

    def test_reopen_after_the_close_of_phase_nine_skips_the_linux_phase(self):
        # K408: phase 10 is the Linux port and owns no record; the recording leftovers stand in phase 11.
        (self.root / "implementation-matrix.toml").write_text("closed_phase = 9\n", "utf8")
        (self.root / "udp/nmt.toml").write_text(
            '[[nmt]]\nid = 6\nname = "Failure"\ndirection = "s2c"\nphase = 8\nimpl = "implemented"\n'
            'never_sent = { decision = "K398", reason = "r" }\nsource = "engine"\n', "utf8")
        done, missing = compare_catalog.reopen(self.root, [("nmt:Failure", "s2c", "never_sent K398", 2)],
                                               "official-3.pcapng")
        self.assertEqual((done, missing), (["nmt:Failure"], []))
        failure = Catalog(self.root, "b").nmt[6]
        self.assertEqual((failure["phase"], failure["impl"]), (11, "none"))

    def test_strict_fails_only_while_a_row_is_not_entered(self):
        def run(index):
            call = {"class": "C", "name": None, "index": index, "direction": "s2c", "layout": {}, **SEEN}
            path = self.root / "tally.json"
            path.write_text(json.dumps({**TALLY, "udp_calls": [call]}), "utf8")
            args = ["x", str(path), "--catalog", str(self.root), "--strict"]
            with mock.patch.object(sys, "argv", args), redirect_stdout(io.StringIO()):
                compare_catalog.main()

        run(8)
        with self.assertRaises(SystemExit):
            run(10)


class Counting(unittest.TestCase):
    def test_a_tally_row_holds_count_sizes_and_times(self):
        t = Tally()
        t.add((1, None), 1.0, 9, records="a")
        t.add((1, None), 0.0, 4, records="a")
        (row,) = t.out(("op", "sub"))
        self.assertEqual((row["count"], row["min"], row["max"], row["records"]), (2, 4, 9, {"a": 2}))
        self.assertLess(row["first"], row["last"])

    def test_an_enum_number_the_catalog_lacks_is_found_at_any_depth(self):
        fields = [{"name": "kind", "type": "u8", "enum": "E"},
                  {"name": "rows", "type": "array:X", "fields": [{"name": "inner", "type": "u8", "enum": "E"}]}]
        values = {"kind": 1, "rows": [{"inner": 1}, {"inner": 9}]}
        self.assertEqual(list(odd_values(fields, values, {"E": {1}})), [("inner", 9)])
        self.assertEqual(list(odd_values(fields, values, {})), [], "an enum the catalog lacks proves nothing")

    def test_the_kind_of_a_connection(self):
        self.assertEqual([classify(x) for x in (b"\x16\x03\x01", b"GET / HTTP/1.1", b"\x01", b"")],
                         ["tls", "http", "other", "no data"])

    def test_an_object_name_finds_its_class(self):
        tables = {"C_C": 0, "Area_C": 0}
        self.assertEqual([of_class(n, tables) for n in ("C_C", "C", "Area_2", "Else")], ["C_C", "C_C", "Area_C", None])


MARK_FILES = {**FILES,
    "implementation-matrix.toml": 'closed_phase = 0\n[current]\nversion = "2.0.0"\nbuild = "b"\nprevious_build = "a"\n',
    "udp/rpcs/c.toml": """
rpc = [
  { class = "C", name = "Alpha", direction = "s2c", phase = 8, impl = "none", status = "verified", params = [{ name = "a", type = "i32" }] },
  { class = "C", name = "Beta", direction = "c2s", phase = 5, impl = "none", status = "guessed" },
  { class = "C", name = "Gamma", direction = "s2c", phase = 5, impl = "none", status = "verified", params = [{ name = "g", type = "struct:S" }] },
  { class = "C", name = "Gone", direction = "s2c", phase = 5, impl = "none", status = "verified" },
]
""",
    "builds/b/udp/rpcs.toml": """
rpc = [
  { class = "C", name = "Alpha", index = 7, status = "observed" },
  { class = "C", name = "Beta", index = 8, status = "guessed" },
  { class = "C", name = "Gamma", index = 9, status = "verified" },
]
""",
    "layers/b.toml": 'old_build = "a"\n[[layer]]\nclass = "Base"\nremoved = ["Gone"]\n',
    "layers/cache-a.json": json.dumps({"classes": {"C": [
        {"kind": "rpc", "name": n, "class": "Base"} for n in ("Alpha", "Beta", "Gamma", "Gone")]}}),
}


def exported(name, flags, *params):
    return {"Type": "Function", "Name": name, "FunctionFlags": "FUNC_Net | " + flags,
            "Outer": {"ObjectName": "BlueprintGeneratedClass'Base'"},
            "ChildProperties": [{"Type": t, "Name": n, "PropertyFlags": "Parm"} for n, t in params]}


class Marks(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        for name, text in MARK_FILES.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, "utf8")
        self.catalog = mark_verified.Catalog(self.root, "b")

    def tally(self, **sections):
        return {**copy.deepcopy(TALLY), "recording": "r", "tcp": [], **sections}

    def call(self, name, layout):
        return {"class": "C", "name": name, "index": 1, "direction": self.catalog.rpcs["C", name]["direction"], "layout": layout, **SEEN}

    def run_tool(self, *args):
        argv = ["x", "--catalog", str(self.root), "--layers", str(self.root / "layers"), *map(str, args)]
        with mock.patch.object(sys, "argv", argv), redirect_stdout(io.StringIO()) as text:
            mark_verified.main()
        return text.getvalue()

    def marks(self):
        found = mark_verified.read(self.root / "verified-on.toml").get("verified", [])
        return [(m["id"], m["version"], m["how"]) for m in found]

    def test_only_a_record_that_reads_every_time_is_proven_by_a_recording(self):
        def proven(records):
            row = {"op": 0x10, "sub": 1, "direction": "s2c", "records": records, **SEEN}
            return list(mark_verified.from_tally(self.tally(tcp=[row]), self.catalog))

        self.assertEqual(proven({"one": 3}), ["tcp:0x10:one"])
        self.assertEqual(proven({"one": 2, "NOT DECODED": 1}), [])

    def test_a_call_needs_a_known_index_and_a_payload_that_says_something(self):
        def proven(name, layout):
            return list(mark_verified.from_tally(self.tally(udp_calls=[self.call(name, layout)]), self.catalog))

        self.assertEqual(proven("Alpha", {"reads": 1, "reads, nothing sent": 2}), ["rpc:C.Alpha"])
        self.assertEqual(proven("Alpha", {"reads, nothing sent": 3}), [])
        self.assertEqual(proven("Alpha", {"reads": 2, "does not read": 1}), [])
        self.assertEqual(proven("Beta", {"reads": 3}), [], "its index is only derived")

    def test_a_control_message_must_read(self):
        def proven(layout):
            return list(mark_verified.from_tally(self.tally(udp_control=[{"id": 5, "direction": "c2s", "layout": layout, **SEEN}]), self.catalog))

        self.assertEqual(proven({"reads": 3}), ["nmt:Login"])
        self.assertEqual(proven({"reads": 2, "in parts": 1}), [])

    def test_the_client_files_prove_calls_of_engine_types_and_name_the_differences(self):
        declared = {("C", n): "Base" for n in ("Alpha", "Beta", "Gamma")}

        def proven(*functions):
            found = mark_verified.functions([json.dumps({"exports": list(functions)})])
            marks, differ = mark_verified.from_exports(found, declared, self.catalog)
            return list(marks), len(differ)

        self.assertEqual(proven(exported("Alpha", "FUNC_NetClient", ("A", "IntProperty"))), (["rpc:C.Alpha"], 0))
        self.assertEqual(proven(exported("Alpha", "FUNC_NetClient", ("A", "StrProperty"))), ([], 1), "another type")
        self.assertEqual(proven(exported("Alpha", "FUNC_NetServer", ("A", "IntProperty"))), ([], 1), "another direction")
        self.assertEqual(proven(exported("Alpha", "FUNC_NetClient")), ([], 1), "a parameter is gone")
        self.assertEqual(proven(exported("Beta", "FUNC_NetServer")), ([], 0), "its index is only derived")
        self.assertEqual(proven(exported("Gamma", "FUNC_NetClient", ("g", "StructProperty"))), ([], 0), "a struct of the game")

    def test_a_run_adds_recordings_renews_the_files_and_keeps_other_versions(self):
        old = [{"id": "rpc:C.Beta", "version": "1.0.0", "how": "test", "evidence": "e"},
               {"id": "rpc:C.Beta", "version": "2.0.0", "how": "recording", "evidence": "e"},
               {"id": "rpc:C.Beta", "version": "2.0.0", "how": "client_files", "evidence": "e"}]
        (self.root / "verified-on.toml").write_text(mark_verified.text_of(old), "utf8")
        tally, classes = self.root / "t.json", self.root / "classes.jsonl"
        tally.write_text(json.dumps(self.tally(udp_calls=[self.call("Alpha", {"reads": 3})])), "utf8")
        classes.write_text(json.dumps({"exports": [exported("Alpha", "FUNC_NetClient", ("a", "IntProperty"))]}) + "\n", "utf8")
        self.run_tool("--tally", tally, "--exports", classes)
        self.assertEqual(self.marks(), [
            ("rpc:C.Alpha", "2.0.0", "recording"), ("rpc:C.Alpha", "2.0.0", "unchanged"),
            ("rpc:C.Beta", "1.0.0", "test"), ("rpc:C.Beta", "2.0.0", "recording"),
            ("rpc:C.Gone", "2.0.0", "removed")])
        text = (self.root / "verified-on.toml").read_text("utf8")
        self.run_tool("--tally", tally, "--exports", classes)
        self.assertEqual((self.root / "verified-on.toml").read_text("utf8"), text, "a second run changes nothing")
        # A patch: one version changes, and every row is open again.
        settings = self.root / "implementation-matrix.toml"
        settings.write_text(settings.read_text("utf8").replace("2.0.0", "3.0.0"), "utf8")
        self.assertIn("to check again       7 of 7 on 3.0.0", self.run_tool("--open"))
        self.assertEqual((self.root / "verified-on.toml").read_text("utf8"), text, "--open writes nothing")

    def test_k398_a_record_seen_in_one_of_the_six_sessions_counts_even_of_a_later_build(self):
        later = self.root / "builds/c/udp/rpcs.toml"
        later.parent.mkdir(parents=True)
        later.write_text('rpc = [\n  { class = "C", name = "Alpha", index = 7, status = "observed" },\n'
                         '  { class = "C", name = "Beta", index = 8, status = "guessed" },\n]\n', "utf8")
        old = [{"id": "tcp:0x10:one", "version": "2.0.0", "how": "recording", "evidence": "first"}]
        (self.root / "verified-on.toml").write_text(mark_verified.text_of(old), "utf8")
        tally = self.root / "s.json"
        tally.write_text(json.dumps({**self.tally(
            tcp=[{"op": 0x10, "sub": 1, "direction": "s2c", "records": {"one": 2, "two": 1, "NOT DECODED": 1}, **SEEN}],
            udp_calls=[self.call("Alpha", {"does not read": 3}), self.call("Beta", {"reads": 3}),
                       {**self.call("Gamma", {"reads": 3}), "direction": "c2s"}]), "build": "c"}), "utf8")
        # vacuum guard: the plain recording rule proves none of these
        self.assertEqual(list(mark_verified.from_tally(json.loads(tally.read_text("utf8")), self.catalog)), [])
        self.run_tool("--seen", tally)
        self.assertEqual(self.marks(), [("rpc:C.Alpha", "2.0.0", "recording"), ("tcp:0x10:one", "2.0.0", "recording"),
                                        ("tcp:0x10:two", "2.0.0", "recording")])
        found = {m["id"]: m["evidence"] for m in mark_verified.read(self.root / "verified-on.toml")["verified"]}
        self.assertEqual(found["tcp:0x10:one"], "first", "a mark of the version stays")
        self.assertEqual(found["rpc:C.Alpha"], "K398 (3): seen in r (build c): 3 times, first at 10:00:00")

    def test_only_what_was_verified_before_stays_verified_by_the_files(self):
        same = {"rpc:C.Alpha": "e", "rpc:C.Beta": "e"}

        def split(marks, **current):
            unchanged, files = mark_verified.split_by_history(same, self.catalog, marks, {"previous_build": "a", **current})
            return list(unchanged), list(files)

        self.assertEqual(split([]), (["rpc:C.Alpha"], ["rpc:C.Beta"]), "Beta was only guessed")
        mark = {"id": "rpc:C.Alpha", "version": "1.0.0", "evidence": "e"}
        self.assertEqual(split([], previous_version="1.0.0"), ([], list(same)), "not verified on 1.0.0")
        self.assertEqual(split([{**mark, "how": "client_files"}], previous_version="1.0.0"), ([], list(same)))
        for how in ("recording", "test", "unchanged"):
            self.assertEqual(split([{**mark, "how": how}], previous_version="1.0.0")[0], ["rpc:C.Alpha"])

    def test_the_state_of_a_record(self):
        state = mark_verified.state
        self.assertEqual([state({"status": "verified"}, {h}) for h in ("recording", "test", "unchanged", "client_files", "removed")],
                         ["verified"] * 3 + ["layout checked", "not in this version"])
        self.assertEqual(state({"status": "guessed"}, {"recording"}), "layout checked")
        self.assertEqual(state({"status": "verified"}, set()), "to check again")

    def test_a_missing_part_is_named(self):
        def refusal(main, *args):
            with mock.patch.object(sys, "argv", ["x", *map(str, args)]), self.assertRaises(SystemExit) as end:
                main()
            return str(end.exception)

        self.assertIn("--readers", refusal(capture_tally.main, "r.pcapng", "t.json", "--readers", self.root / "none"))
        self.assertIn("--layers", refusal(mark_verified.main, "--catalog", self.root, "--layers", self.root / "none", "--exports", "c.jsonl"))
        (self.root / "builds/b/udp/rpcs.toml").unlink()
        path = self.root / "t.json"
        path.write_text(json.dumps(self.tally()), "utf8")
        self.assertIn("--catalog", refusal(compare_catalog.main, path, "--catalog", self.root))
        self.assertIn("--catalog", refusal(mark_verified.main, "--catalog", self.root, "--open"))

    def test_every_file_of_the_recording_is_checked_and_a_missing_one_named(self):
        readers = self.root / "readers"
        readers.mkdir()
        (readers / "zone_tcp.py").write_text("", "utf8")
        first = self.root / "part1.pcapng"
        first.write_bytes(b"")
        missing = self.root / "part2.pcapng"
        args = ["x", str(first), str(missing), str(self.root / "t.json"),
                "--readers", str(readers), "--catalog", str(self.root), "--build", "b"]
        with mock.patch.object(sys, "argv", args), self.assertRaises(SystemExit) as end:
            capture_tally.main()
        self.assertIn("part2.pcapng is missing", str(end.exception))
        self.assertNotIn("part1.pcapng", str(end.exception))

    def test_a_layer_field_without_a_handle_is_counted_not_fatal(self):
        (self.root / "udp/classes").mkdir(parents=True, exist_ok=True)
        (self.root / "udp/classes/n.toml").write_text(
            '[[class]]\nname = "N"\nfields = [{ name = "Hp", type = "i32" }, { name = "Gone", type = "u8" }]\n', "utf8")
        (self.root / "builds/old/udp").mkdir(parents=True, exist_ok=True)
        (self.root / "builds/old/udp/classes.toml").write_text(
            '[[class]]\nname = "N"\nnet_field_count = 2\nfields = [{ name = "Hp", handle = 1 }, { name = "Gone", absent = true }]\n',
            "utf8")
        without = {}
        tables = capture_tally.handle_tables(self.root, "old", without)
        self.assertEqual(tables["N"], (2, {1: ("Hp", "i32", None)}))
        self.assertEqual(without, {"N": 1})
        self.assertEqual(capture_tally.handle_tables(self.root, "old")["N"][1], {1: ("Hp", "i32", None)})

    def test_a_tally_of_another_build_is_refused(self):
        path = self.root / "t.json"
        path.write_text(json.dumps({**self.tally(), "build": "old"}), "utf8")
        with self.assertRaises(SystemExit):
            self.run_tool("--tally", path)

    def test_defaults_alone_prove_no_layout(self):
        self.assertFalse(capture_tally.says_something([{"type": "i32"}, {"type": "bool"}], {"a": None, "b": False}))
        self.assertTrue(capture_tally.says_something([{"type": "i32"}], {"a": 4}))
        self.assertTrue(capture_tally.says_something([{"type": "bool"}], {"a": False}))
        self.assertTrue(capture_tally.says_something([], {}))


class RealCatalog(unittest.TestCase):
    def test_the_catalog_of_this_repository_loads(self):
        build = sorted(p.name for p in (ROOT / "catalog/builds").iterdir())[-1]
        c = Catalog(ROOT / "catalog", build)
        self.assertGreater(len(c.rpcs), 800)
        self.assertGreater(len(c.tcp), 40)
        self.assertIn("MMOPlayerController_C", c.index)
        self.assertGreater(len(capture_tally.enum_values(ROOT / "catalog")), 100)


if __name__ == "__main__":
    unittest.main()
