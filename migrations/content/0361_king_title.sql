-- Phase 7 Task 26: the titles a king gives, and what each gives. Table documents:
-- docs/data/tables/king_title.md, king_title_bonus.md. Approved: K240 (1) (P14 of the Phase 7 plan, changed:
-- the titles have a table of their own and no rule text, see the documents).
-- Server-owned: an import never touches these tables. The 16 titles are the client's list
-- (KingTitleOwnerInfo, EExternalTitleTag; docs/phase-7/re-events.md 7-05). No official text and nothing in
-- the client says what a title gives or who may hold it, so no bonus and no condition is seeded.

CREATE TABLE content.king_title (
    title_id smallint NOT NULL,
    title_name text NOT NULL,
    required_class smallint,
    required_gender smallint,
    CONSTRAINT king_title_pkey PRIMARY KEY (title_id),
    CONSTRAINT king_title_title_id_check CHECK (title_id BETWEEN 1 AND 16),
    CONSTRAINT king_title_title_name_check CHECK (btrim(title_name) <> ''),
    CONSTRAINT king_title_required_class_check CHECK (required_class BETWEEN 1 AND 4),
    CONSTRAINT king_title_required_gender_check CHECK (required_gender IN (1, 2))
);
COMMENT ON TABLE content.king_title IS 'Rise: SDK KingTitleOwnerInfo, EExternalTitleTag; the titles a king gives';
COMMENT ON COLUMN content.king_title.title_id IS 'Rise: EExternalTitleTag';
COMMENT ON COLUMN content.king_title.title_name IS 'server: new';
COMMENT ON COLUMN content.king_title.required_class IS 'server: new; enum: ClassType';
COMMENT ON COLUMN content.king_title.required_gender IS 'server: new; enum: ECharacterGender';

CREATE TABLE content.king_title_bonus (
    title_id smallint NOT NULL,
    bonus_type integer NOT NULL,
    value integer NOT NULL,
    is_percent boolean NOT NULL,
    CONSTRAINT king_title_bonus_pkey PRIMARY KEY (title_id, bonus_type),
    CONSTRAINT king_title_bonus_title_id_fkey FOREIGN KEY (title_id) REFERENCES content.king_title (title_id) ON DELETE RESTRICT,
    CONSTRAINT king_title_bonus_bonus_type_check CHECK (bonus_type BETWEEN 1 AND 50)
);
COMMENT ON TABLE content.king_title_bonus IS 'Rise: SDK ExternalTitleBonuses; single bonuses of a title of the king';
COMMENT ON COLUMN content.king_title_bonus.title_id IS 'server: new';
COMMENT ON COLUMN content.king_title_bonus.bonus_type IS 'Rise: Tag; enum: EExternalBonusTypes';
COMMENT ON COLUMN content.king_title_bonus.value IS 'Rise: Value';
COMMENT ON COLUMN content.king_title_bonus.is_percent IS 'Rise: IsPercent';

INSERT INTO content.king_title (title_id, title_name)
VALUES
    (1, 'King'), (2, 'Queen'), (3, 'Prince'), (4, 'General'), (5, 'Warlord'), (6, 'Archmage'),
    (7, 'Healer'), (8, 'Guard Captain'), (9, 'Bounty Hunter'), (10, 'Gatherer'), (11, 'Crafter'),
    (12, 'Gambler'), (13, 'Trader'), (14, 'Greedy'), (15, 'Scholar'), (16, 'Foolish');
