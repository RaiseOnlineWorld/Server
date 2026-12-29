"""The text of the generated migration. Every statement changes a value only where the database still holds the
value this repository wrote before; a row that holds anything else is an operator's own and is named in a WARNING.
"""

from base import GENERATED
from rules import FAMILY_DAY
from values import PLACEHOLDER, REALS


RULE_DAY = "2026-12-22"  # the decision K244; a migration of rule values alone is dated with it


def quoted(text):
    return "'%s'" % str(text).replace("'", "''")


def cell(value):
    return "NULL" if value is None else quoted(value) if isinstance(value, str) else str(value)


def table(rows):
    return ",\n".join("    (%s)" % ", ".join(cell(v) for v in row) for row in rows)


CHANCES = """\
CREATE TEMPORARY TABLE official_chance (
    drop_table_id integer, slot_number smallint, item_id integer, drop_group_id integer,
    old_rate integer, new_rate integer, verified_on date
) ON COMMIT DROP;
INSERT INTO official_chance VALUES
%s;

UPDATE content.monster_drop_slot AS s SET drop_rate = v.new_rate, verified_on = v.verified_on
FROM official_chance AS v
WHERE s.drop_table_id = v.drop_table_id AND s.slot_number = v.slot_number
  AND s.item_id IS NOT DISTINCT FROM v.item_id AND s.drop_group_id IS NOT DISTINCT FROM v.drop_group_id
  AND s.drop_rate IN (v.old_rate, v.new_rate);

"""

PLACEHOLDERS = """\
-- K238 (2): every other slot at the placeholder of K172 drops nothing until a recording measures it.
UPDATE content.monster_drop_slot AS s SET drop_rate = 0
WHERE s.drop_rate = %d AND s.verified_on IS NULL
  AND NOT EXISTS (SELECT FROM official_chance AS v
                  WHERE v.drop_table_id = s.drop_table_id AND v.slot_number = s.slot_number AND v.new_rate = %d);

""" % (PLACEHOLDER, PLACEHOLDER)

CHANCE_WARNING = """\
DO $$
DECLARE r record;
BEGIN
    FOR r IN SELECT s.drop_table_id, s.slot_number, s.drop_rate, v.new_rate
             FROM official_chance AS v JOIN content.monster_drop_slot AS s USING (drop_table_id, slot_number)
             WHERE s.drop_rate IS DISTINCT FROM v.new_rate ORDER BY 1, 2
    LOOP
        RAISE WARNING 'drop table % slot %: keeps its own chance % (official: %)', r.drop_table_id, r.slot_number, r.drop_rate, r.new_rate;
    END LOOP;
END $$;

"""

VALUES = """\
CREATE TEMPORARY TABLE official_value (
    npc_id integer, column_name text, old_value double precision, new_value double precision,
    value_status text, value_basis text, is_applied boolean DEFAULT false
) ON COMMIT DROP;
INSERT INTO official_value (npc_id, column_name, old_value, new_value, value_status, value_basis) VALUES
%s;

"""

ONE_COLUMN = """\
WITH changed AS (
    UPDATE content.npc_stat AS s SET {column} = v.new_value
    FROM official_value AS v
    WHERE v.column_name = '{column}' AND v.npc_id = s.npc_id
      AND (s.{column} IS NOT DISTINCT FROM v.old_value::{kind} OR s.{column} = v.new_value::{kind})
    RETURNING s.npc_id
), marked AS (
    UPDATE official_value AS v SET is_applied = true FROM changed AS c
    WHERE v.npc_id = c.npc_id AND v.column_name = '{column}'
)
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT v.npc_id, v.column_name, v.value_status, v.value_basis, TIMESTAMPTZ '{day} 00:00:00+00'
FROM official_value AS v JOIN changed AS c USING (npc_id) WHERE v.column_name = '{column}'
ON CONFLICT (npc_id, column_name) DO UPDATE
SET value_status = excluded.value_status, value_basis = excluded.value_basis, recorded_at = excluded.recorded_at;

"""

VALUE_WARNING = """\
DO $$
DECLARE r record;
BEGIN
    FOR r IN SELECT v.npc_id, v.column_name, v.new_value
             FROM official_value AS v JOIN content.npc_stat AS s USING (npc_id)
             WHERE NOT v.is_applied ORDER BY 1, 2
    LOOP
        RAISE WARNING 'monster % %: keeps its own value (official: %)', r.npc_id, r.column_name, r.new_value;
    END LOOP;
END $$;

"""


def migration(chances, values, first, header, marker=GENERATED):
    """`chances`: [(row, old)], `values`: [(row, old)]; both only real differences. `marker`: the first line's
    generator (tools/monster-calibration writes its migration with these statements too, K400)."""
    out = [marker + "; not edited by hand (data/official-values/README.md).\n--\n",
           "".join("-- %s\n" % line for line in header), "\n"]
    if chances:
        out.append(CHANCES % table((r["drop_table_id"], r["slot_number"], r["item_id"], r["drop_group_id"], old, r["chance"], r["verified_on"])
                                   for r, old in chances))
        if first:
            out.append(PLACEHOLDERS)
        out.append(CHANCE_WARNING)
    if values:
        out.append(VALUES % table((r["npc_id"], r["column_name"], old, r["value"], r["status"], basis(r)) for r, old in values))
        day = max([RULE_DAY, *(FAMILY_DAY for r, _ in values if r["confidence"] == "family"),
                   *(d for r, _ in values for d in r["capture_dates"].split(";"))])
        for column in sorted({r["column_name"] for r, _ in values}):
            out.append(ONE_COLUMN.format(column=column, kind="real" if column in REALS else "integer", day=day))
        out.append(VALUE_WARNING)
    return "".join(out).rstrip("\n") + "\n"


def basis(row):
    if row["confidence"] == "decision":
        return "decided: %s" % row["basis"]
    if row["confidence"] == "rule":
        return "K244 (3), rule: %s" % row["basis"]
    if row["confidence"] == "family":
        return row["basis"]  # starts with "K355 " (tools/monster-family/estimate.py)
    if row["confidence"] == "calibrated":
        return row["basis"]  # starts with "K400 " (tools/monster-calibration/calibrate.py)
    interval = "" if row["low"] in ("", None) or row["low"] == row["high"] else ", interval %s to %s" % (row["low"], row["high"])
    return "K238 %s: %s; %s observation(s)%s; recorded %s, client build %s" % (
        row["confidence"], row["basis"].rstrip("."), row["observations"], interval,
        row["capture_dates"].replace(";", ", "), row["builds"].replace(";", ", "))
