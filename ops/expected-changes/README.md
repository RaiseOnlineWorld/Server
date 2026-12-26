# Releases that change what players own, on purpose (K237 (4))

`scripts/deploy.sh` compares gold, Cash, points, levels and items before and after a release and takes the
release back when anything differs. A release that is meant to change them needs a file here, **approved by the
user before the release is built**. The deployment then accepts exactly that change and nothing else.

One file per change, `<name>.sql`, never edited after the approval:

```sql
-- approved: K999
-- in words: every living character gets 100 gold
UPDATE game.character SET gold = gold + 100 WHERE deleted_at IS NULL;
```

- `approved:` names the decision in the decision log. `in words:` is the text the user approved, in one line.
- The SQL says what the change does to the **old** database, written from the approved words and not copied from
  the migration: two people making the same mistake is less likely than one making it twice. Rows the migration
  adds to `game.economy_log` or another existing table belong in it too.
- Deployment: `deploy.sh run <release> --expected-change <name>`. It applies the file to a throw-away copy of the
  database of that very moment, reads the figures there, and the changed database must have the same ones: per
  account, per character, per item serial.
- Without the option nothing may differ, whatever files lie here. With it, a release that does **not** make the
  change is taken back as well.
