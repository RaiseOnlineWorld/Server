-- After content 0290, which adds the column (migrations run in number order). Naming standard N-24 as group 14i checks it (tools/ro-import/tests/group_14i/schema.rs): a column of ours carries
-- the comment 'server: new' (with unit and enum only). Content 0290 gave content.gathering_item_group.verified_on its
-- meaning in the comment; the meaning stays in docs/data/mapping/gathering_item_group.toml.
COMMENT ON COLUMN content.gathering_item_group.verified_on IS 'server: new';
