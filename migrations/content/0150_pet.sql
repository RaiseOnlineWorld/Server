-- Which NPC a pet item brings out (Phase 4 Task 13, G-P4-83). Design: docs/data/tables/pet.md.
-- Imported by ro-import from the client's DT_PetInfoDB: one pet item, one NPC template.
-- A server imported before this table came has no import mark for it, so ro_db::stale_imports names
-- it until `ro-import import` ran once more.

CREATE TABLE content.pet (
    item_id     integer NOT NULL,
    npc_id      integer NOT NULL,
    loot_radius real NOT NULL,
    CONSTRAINT pet_pkey PRIMARY KEY (item_id),
    CONSTRAINT pet_loot_radius_check CHECK (loot_radius > 0)
);
COMMENT ON TABLE content.pet IS 'Rise: DT_PetInfoDB (PetInfoDT); the NPC a pet item brings out';
COMMENT ON COLUMN content.pet.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.pet.npc_id IS 'Rise: PetID';
COMMENT ON COLUMN content.pet.loot_radius IS 'Rise: Radius; unit: UE units (cm)';
