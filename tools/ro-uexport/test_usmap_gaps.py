import struct
import unittest

import usmap_gaps


def usmap():
    names = ["Actor", "Fish", "Root", "Spline", "Mesh", "Kind", "None", "Rods"]
    body = struct.pack("<I", len(names)) + b"".join(struct.pack("<H", len(n)) + n.encode() for n in names)
    body += struct.pack("<I", 1) + struct.pack("<IHQI", 5, 1, 0, 6)
    actor = struct.pack("<IIHH", 0, 0xFFFFFFFF, 1, 1) + struct.pack("<HBIB", 0, 1, 2, 4)
    fish = struct.pack("<IIHH", 1, 0, 4, 3) + struct.pack("<HBIB", 0, 1, 3, 4) + struct.pack("<HBIBBI", 1, 1, 4, 26, 0, 5)
    fish += struct.pack("<HBIBB", 3, 1, 7, 8, 4)
    body += struct.pack("<I", 2) + actor + fish
    return b"\xc4\x30\x04" + bytes(4) + b"\0" + struct.pack("<II", len(body), len(body)) + body


def shape(data):
    return {c: (n, [(p, name) for _, p, name in rows]) for c, (_, n, rows) in usmap_gaps.structs(data).items()}


class Gaps(unittest.TestCase):
    def test_reads_every_kind_of_type(self):
        self.assertEqual(shape(usmap()), {"Actor": (1, [(0, "Root")]), "Fish": (4, [(0, "Spline"), (1, "Mesh"), (3, "Rods")])})

    def test_moves_only_what_is_behind_the_gap(self):
        gap = {"class": "Fish", "position": 1, "slots": 5, "before": "Spline", "after": "Mesh"}
        out = shape(usmap_gaps.widen(usmap(), [gap]))
        self.assertEqual(out, {"Actor": (1, [(0, "Root")]), "Fish": (9, [(0, "Spline"), (6, "Mesh"), (8, "Rods")])})

    def test_a_gap_at_the_end_moves_only_the_parent_classes(self):
        gap = {"class": "Fish", "position": 4, "slots": 2, "before": "Rods", "after": ""}
        self.assertEqual(shape(usmap_gaps.widen(usmap(), [gap]))["Fish"], (6, [(0, "Spline"), (1, "Mesh"), (3, "Rods")]))

    def test_two_gaps_of_a_class_are_both_written_with_old_positions(self):
        gaps = [{"class": "Fish", "position": 0, "slots": 1, "before": "", "after": "Spline"},
                {"class": "Fish", "position": 3, "slots": 2, "before": "", "after": "Rods"}]
        self.assertEqual(shape(usmap_gaps.widen(usmap(), gaps))["Fish"], (7, [(1, "Spline"), (2, "Mesh"), (6, "Rods")]))

    def test_a_stored_slot_gets_a_type_and_a_name_without_a_meaning(self):
        gap = {"class": "Fish", "position": 1, "slots": 1, "before": "Spline", "after": "Mesh", "read_as": "array object"}
        out = shape(usmap_gaps.widen(usmap(), [gap]))
        added = (1, "slot 1 added by the patch, meaning not known")
        self.assertEqual(out, {"Actor": (1, [(0, "Root")]), "Fish": (5, [added, (0, "Spline"), (2, "Mesh"), (4, "Rods")])})

    def test_refuses_other_neighbours(self):
        gap = {"class": "Fish", "position": 1, "slots": 5, "before": "Mesh", "after": "Rods"}
        with self.assertRaises(SystemExit):
            usmap_gaps.widen(usmap(), [gap])


if __name__ == "__main__":
    unittest.main()
