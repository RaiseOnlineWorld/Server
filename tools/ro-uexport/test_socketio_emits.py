#!/usr/bin/env python3
"""Tests of socketio_emits.py: python -m unittest discover -s tools/ro-uexport -p 'test_*.py'

The bytecode below is synthetic: it has the shape CUE4Parse's KismetExpressionConverter writes (`Token`,
`Function`, `Parameters`, `ObjectExpression`, `ContextExpression`, `Variable`, `Value`) with made-up names.
No client data.
"""

import io
import json
import pathlib
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import socketio_emits as se  # noqa: E402


def s(text):
    return {"Token": "EX_StringConst", "Value": text}


def local(name):
    return {"Token": "EX_LocalVariable", "Variable": {"Path": [name], "ResolvedOwner": None}}


def member(name):
    return {"Token": "EX_InstanceVariable", "Variable": {"Path": [name]}}


def call(name, *params, token="EX_FinalFunction"):
    return {
        "Token": token,
        "Function": {"ObjectName": f"Function'Lib:{name}'", "ObjectPath": f"/Script/Lib.Lib:{name}"},
        "Parameters": list(params),
    }


def on(obj, inner):
    return {"Token": "EX_Context", "ObjectExpression": obj, "Offset": 9, "RValuePointer": None, "ContextExpression": inner}


def let(name, value):
    return {"Token": "EX_Let", "Variable": local(name), "Expression": value}


def record(func, bytecode, path="RiseOnline/Content/MMO/Clan/ClanThing.uasset", outer="ClanThing_C"):
    return {"path": path, "func": func, "outer": outer, "offsets": list(range(0, 10 * len(bytecode), 10)), "bytecode": bytecode}


def update_clan():
    """`update` on the clan socket with two keys on the payload object; one reply key read."""
    return record(
        "FuncUpdate",
        [
            let("Json", call("ConstructJsonObject")),
            on(local("Json"), call("SetStringField", s("description"), member("Text"))),
            on(local("Json"), call("SetNumberField", s("min_level"), member("Level"))),
            let("Value", call("ConvJsonObjectToValue", local("Json"), token="EX_CallMath")),
            on(member("SocketIOClient_Clan"), call("Emit", s("update-clan"), local("Value"), s("/"))),
            on(local("Reply"), call("GetStringField", s("max_level"))),
            {"Token": "EX_Return", "ReturnExpression": {"Token": "EX_Nothing"}},
        ],
    )


class Names(unittest.TestCase):
    def test_a_wrapped_object_name_gives_the_function(self):
        self.assertEqual(se.leaf_name("Function'/Script/SIOJson.SIOJsonObject:SetStringField'"), "SetStringField")
        self.assertEqual(se.function_name(call("Emit")), "Emit")
        self.assertEqual(se.function_name({"Token": "EX_VirtualFunction", "Function": "EmitWithCallBack"}), "EmitWithCallBack")

    def test_a_variable_is_named_by_the_last_path_element(self):
        self.assertEqual(se.describe(local("Json")), "Json")
        self.assertEqual(se.describe({"Token": "EX_LocalVariable", "Variable": "Owner.Temp_Json"}), "Temp_Json")
        self.assertEqual(se.describe(s("get-clan")), '"get-clan"')
        self.assertEqual(se.describe({"Token": "EX_Self"}), "self")


class Emits(unittest.TestCase):
    def test_an_emit_gives_its_event_socket_and_the_keys_set_on_its_payload(self):
        result = se.analyse(update_clan())
        self.assertIsNotNone(result)
        [emit] = result["emits"]
        self.assertEqual(emit["event"], "update-clan")
        self.assertTrue(emit["eventIsLiteral"])
        self.assertEqual(emit["socket"], "SocketIOClient_Clan")
        self.assertEqual(emit["namespace"], "/")
        self.assertEqual(emit["statement"], 4)
        self.assertEqual(emit["offset"], 40)
        self.assertEqual(emit["payloadObjects"], ["Json", "Value"])
        self.assertEqual(emit["payloadKeys"], ["description", "min_level"])

    def test_reply_keys_are_reads_not_request_keys(self):
        result = se.analyse(update_clan())
        self.assertEqual([f["key"] for f in result["setFields"]], ["description", "min_level"])
        self.assertEqual([f["key"] for f in result["getFields"]], ["max_level"])
        self.assertNotIn("max_level", result["emits"][0]["payloadKeys"])

    def test_two_emits_in_one_event_graph_keep_their_own_payload_keys(self):
        graph = record(
            "ExecuteUbergraph_ClanThing",
            [
                let("A", call("ConstructJsonObject")),
                on(local("A"), call("SetStringField", s("page"), member("Page"))),
                on(member("Socket"), call("Emit", s("get-members"), local("A"))),
                let("B", call("ConstructJsonObject")),
                on(local("B"), call("SetStringField", s("hash"), member("Hash"))),
                on(local("B"), call("SetNumberField", s("quantity"), member("Count"))),
                on(member("Socket"), call("Emit", s("get-warehouse"), local("B"))),
            ],
        )
        result = se.analyse(graph)
        keys = {e["event"]: e["payloadKeys"] for e in result["emits"]}
        self.assertEqual(keys, {"get-members": ["page"], "get-warehouse": ["hash", "quantity"]})
        self.assertEqual(len(result["setFields"]), 3)

    def test_an_event_name_from_a_variable_is_described_not_invented(self):
        result = se.analyse(record("F", [on(member("Socket"), call("Emit", local("EventName"), local("Msg")))]))
        [emit] = result["emits"]
        self.assertFalse(emit["eventIsLiteral"])
        self.assertEqual(emit["event"], "EventName")
        self.assertEqual(emit["payloadKeys"], [])

    def test_a_bound_event_is_listed_with_its_handler(self):
        result = se.analyse(record("Bind", [on(member("Socket"), call("BindEventToFunction", s("clan-update"), s("OnClanUpdate")))]))
        self.assertEqual(result["emits"], [])
        [bind] = result["binds"]
        self.assertEqual((bind["event"], bind["handler"], bind["socket"]), ("clan-update", "OnClanUpdate", "Socket"))

    def test_a_function_without_socket_calls_gives_nothing(self):
        self.assertIsNone(se.analyse(record("F", [on(local("J"), call("SetStringField", s("a"), s("b")))])))
        self.assertIsNone(se.analyse({"path": "p", "func": "f", "bytecode_error": "x"}))

    def test_a_deep_tree_does_not_hit_the_recursion_limit(self):
        expr = s("x")
        for _ in range(5000):
            expr = call("Wrap", expr, token="EX_CallMath")
        result = se.analyse(record("Deep", [on(member("Socket"), call("Emit", s("deep"), expr))]))
        self.assertEqual(result["emits"][0]["event"], "deep")


class Records(unittest.TestCase):
    def test_the_last_record_of_a_function_wins_and_error_records_are_skipped(self):
        first = record("F", [on(member("S"), call("Emit", s("old"), local("M")))])
        second = record("F", [on(member("S"), call("Emit", s("new"), local("M")))])
        lines = [json.dumps(first), "", json.dumps({"path": "x", "func": "G", "bytecode_error": "boom"}), json.dumps(second)]
        records = se.read_records(lines)
        self.assertEqual(len(records), 1)
        self.assertEqual(se.analyse(records[0])["emits"][0]["event"], "new")

    def test_a_line_that_is_not_json_stops_with_its_number(self):
        with self.assertRaises(SystemExit) as caught:
            se.read_records(["{}", "{oops"])
        self.assertIn("line 2", str(caught.exception))


class Cli(unittest.TestCase):
    def test_jsonl_and_table_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            src = pathlib.Path(tmp) / "kismet.jsonl"
            src.write_text(json.dumps(update_clan()) + "\n", encoding="utf-8")
            out = pathlib.Path(tmp) / "emits.jsonl"
            with redirect_stderr(io.StringIO()):
                self.assertEqual(se.main([str(src), "--out", str(out)]), 0)
            [line] = out.read_text(encoding="utf-8").splitlines()
            self.assertEqual(json.loads(line)["emits"][0]["event"], "update-clan")

            buf = io.StringIO()
            with redirect_stdout(buf), redirect_stderr(io.StringIO()):
                self.assertEqual(se.main([str(src), "--table"]), 0)
            self.assertIn("| `update-clan` | `ClanThing.uasset:FuncUpdate` | SocketIOClient_Clan | `description`, `min_level` |", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
