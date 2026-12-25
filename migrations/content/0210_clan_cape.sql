-- Phase 6 Task 3 (Task 13 imports): the capes a clan can wear. Table document:
-- docs/data/tables/clan_cape.md. Approved 2026-12-22 (K231).
-- Imported from the client's DT_CloakSkinBonusTable. The bonus structs of that table are not stored: every
-- one of their members is 0 in all 87 rows of the build of 2026-12-04.

CREATE TABLE content.clan_cape (
    cape_id           smallint NOT NULL,
    required_grade    smallint NOT NULL,
    grade_index       smallint NOT NULL,
    grade_color_index smallint NOT NULL,
    name              text NOT NULL,
    price             bigint NOT NULL,
    pay_type          smallint NOT NULL,
    CONSTRAINT clan_cape_pkey PRIMARY KEY (cape_id),
    -- the wire carries the id in one byte (clan_membership_set.player_cape_skin_id); 0 is "no cape"
    CONSTRAINT clan_cape_cape_id_check CHECK (cape_id BETWEEN 1 AND 255),
    CONSTRAINT clan_cape_price_check CHECK (price >= 0)
);

COMMENT ON TABLE content.clan_cape IS 'Rise: DT_CloakSkinBonusTable (ItemSkinBase); the capes a clan can wear';
COMMENT ON COLUMN content.clan_cape.cape_id IS 'Rise: ID';
COMMENT ON COLUMN content.clan_cape.required_grade IS 'Rise: Grade';
COMMENT ON COLUMN content.clan_cape.grade_index IS 'Rise: GradeIndex';
COMMENT ON COLUMN content.clan_cape.grade_color_index IS 'Rise: GradeColorIndex';
COMMENT ON COLUMN content.clan_cape.name IS 'Rise: SkinInfo.SkinName';
COMMENT ON COLUMN content.clan_cape.price IS 'Rise: SkinInfo.Price';
COMMENT ON COLUMN content.clan_cape.pay_type IS 'Rise: SkinInfo.PayType; enum: SpinBoardPriceType';
