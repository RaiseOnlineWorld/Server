-- Phase 2 Task 38 (G-P2-21; user, 2026-12-10, via AskUserQuestion; K46): the values of the
-- character creator's random and preset buttons. The creation check accepts a MorfArray byte within
-- the union of the slider bounds (content.morph_slider_limit, K105) and these tables' bounds and
-- preset defaults (guessed), so a client using its own random or preset button is never refused.
-- Imported by ro-import (docs/data/mapping/morph_random_limit.toml); no foreign key (K109 unchanged).

CREATE TABLE content.morph_random_limit (
    morph_table text NOT NULL,
    morph_key text NOT NULL,
    morph_index smallint NOT NULL,
    morph_slider smallint NOT NULL,
    minimum_value real NOT NULL,
    maximum_value real NOT NULL,
    default_value real NOT NULL,
    CONSTRAINT morph_random_limit_pkey PRIMARY KEY (morph_table, morph_key)
);
COMMENT ON TABLE content.morph_random_limit IS 'Rise: DT_Male_RandomMorphSliderBaseDB, DT_Female_RandomMorphSliderBaseDB, DT_StrongFemale_RandomMorphSliderBaseDB, DT_MaleMorf (MorpshSliderValueBaseDT)';
COMMENT ON COLUMN content.morph_random_limit.morph_table IS 'Rise: DataTable name (DT_Male_RandomMorphSliderBaseDB, DT_Female_RandomMorphSliderBaseDB, DT_StrongFemale_RandomMorphSliderBaseDB, DT_MaleMorf)';
COMMENT ON COLUMN content.morph_random_limit.morph_key IS 'Rise: row name of DT_Male_RandomMorphSliderBaseDB, DT_Female_RandomMorphSliderBaseDB, DT_StrongFemale_RandomMorphSliderBaseDB, DT_MaleMorf';
COMMENT ON COLUMN content.morph_random_limit.morph_index IS 'Rise: row name of DT_Male_RandomMorphSliderBaseDB, DT_Female_RandomMorphSliderBaseDB, DT_StrongFemale_RandomMorphSliderBaseDB, DT_MaleMorf as enum value; enum: EMorfKey';
COMMENT ON COLUMN content.morph_random_limit.morph_slider IS 'Rise: MorphSlider; enum: EMorphSlider';
COMMENT ON COLUMN content.morph_random_limit.minimum_value IS 'Rise: MinValue';
COMMENT ON COLUMN content.morph_random_limit.maximum_value IS 'Rise: MaxValue';
COMMENT ON COLUMN content.morph_random_limit.default_value IS 'Rise: DefaultValue';
