"""python test_masking.py: no text of a recording can be shown by a script that uses the readers."""

import json
import pickle
import struct
import unittest

from layouts import Layouts
from masking import OPEN_FIELDS, Hidden, mask
from zone_tcp import Bad, Decoder
from zone_udp import Bits

SECRET = "MadeUpSecret42"


def text_fields(fields):
    for f in fields:
        if f["type"] in ("string", "bytes"):
            yield f
        yield from text_fields(f.get("fields", []))


class Masking(unittest.TestCase):
    def shown(self, value):
        return [str(value), repr(value), "%s" % value, "{}".format(value), f"{value:>40}", str([value]), str({"a": value})]

    def test_a_hidden_text_shows_its_length_only(self):
        for text in self.shown(Hidden(SECRET)):
            self.assertNotIn(SECRET, text)
            self.assertIn("14 bytes", text)
        for write in (json.dumps, pickle.dumps):
            with self.assertRaises(TypeError):
                write(Hidden(SECRET))
        with self.assertRaises(TypeError):
            bytes(Hidden(SECRET))
        with self.assertRaises(TypeError):
            list(Hidden(SECRET))

    def test_it_can_be_compared_and_searched_for(self):
        self.assertEqual(Hidden(SECRET), Hidden(SECRET.encode()))
        self.assertEqual(len({Hidden(SECRET), Hidden(SECRET), Hidden("other")}), 2)
        self.assertTrue(Hidden(SECRET).found_in(b"..MadeUpSecret42.."))
        self.assertFalse(Hidden(SECRET).found_in(b"nothing"))
        self.assertEqual(Hidden("Item Bad slot!").known(["Item Bad slot!"]), "Item Bad slot!")
        self.assertIsNone(Hidden(SECRET).known(["Item Bad slot!"]))

    def test_every_text_field_of_every_tcp_record_is_masked_unless_named(self):
        checked = 0
        decoder = Decoder()
        for subs in decoder.subs.values():
            for sub in subs:
                for f in text_fields(sub.get("fields", [])):
                    schema = [{"name": f["name"], "type": f["type"], "len": {"prefix": "u16"}}]
                    data = struct.pack("<H", len(SECRET)) + SECRET.encode()
                    try:
                        values, _ = decoder.fields(schema, data, 0, {})
                    except Bad as error:
                        self.fail("%s: %s" % (f["name"], error))
                    if f["name"] not in OPEN_FIELDS:
                        self.assertIsInstance(values[f["name"]], Hidden, f["name"])
                        self.assertNotIn(SECRET, repr(values))
                        checked += 1
        self.assertGreater(checked, 50)

    def test_names_keys_and_hashes_are_never_open(self):
        for field in OPEN_FIELDS:
            for word in ("name", "key", "token", "hash", "crc", "guid", "account", "user", "player"):
                if field not in ("event_name", "ZoneName"):
                    self.assertNotIn(word, field.lower())

    def test_the_texts_of_the_udp_calls_are_masked(self):
        raw = struct.pack("<i", len(SECRET) + 1) + SECRET.encode() + b"\0"
        layouts, checked = Layouts(), 0
        for rpc in layouts.rpcs.values():
            for p in rpc.get("params", []):
                if p["type"] == "fstring" and p["name"] not in OPEN_FIELDS:
                    value = layouts.value(Bits.of(raw), "fstring", None, p["name"])
                    self.assertIsInstance(value, Hidden, p["name"])
                    checked += 1
        self.assertGreater(checked, 50)
        self.assertIsInstance(layouts.value(Bits.of(raw), "fstring"), Hidden)  # a field without a name

    def test_a_field_named_open_is_text(self):
        self.assertEqual(mask("gold", b"78611"), "78611")


if __name__ == "__main__":
    unittest.main()
