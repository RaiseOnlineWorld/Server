-- content.gathering_tool_bonus becomes an imported table (K265 (1)): its rows are GATHERING_TOOLBONUS of the
-- client's game database file (Content/Database/pakchunk0-game.pak, read by tools/ro-gamedb, snapshot origin
-- gamedb), from client build 2026-12-17 on (mapping key first_build). Design: docs/data/tables/gathering_tool_bonus.md.
--
-- The key Id is the tool's item number (all 704 rows of build 2026-12-17 are an Id of GATHERING_TOOLS), so the
-- column is named as in content.gathering_tool. The bonuses apply to gathering until a recording decides
-- (K265 (1)); GATHERING_TOOLS, which the client shows, has other bonuses for 497 of the tools.
-- No foreign key to content.gathering_tool: the mapping checks the reference instead, so a later build may
-- carry a tool in one table before the other.

ALTER TABLE content.gathering_tool_bonus RENAME COLUMN gathering_tool_bonus_id TO item_id;

COMMENT ON TABLE content.gathering_tool_bonus IS 'Rise: GATHERING_TOOLBONUS';
COMMENT ON COLUMN content.gathering_tool_bonus.item_id IS 'Rise: Id';

-- The server asks for an import of the table (an imported table without its row here).
DELETE FROM content.import_meta WHERE table_name = 'content.gathering_tool_bonus';
