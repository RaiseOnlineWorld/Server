-- K374 (4) (2026-12-26, question P8-N4-1, approved as recommended): the crafting recipe list a server offers is
-- its own number, game_server_id, as the client's crafting window takes it (`Set_DBInfo` of the widget Crafting:
-- MMOInstance.ServerId, the ID of /servers; docs/data/tables/crafting_recipe_list.md 1c). This column overrides it
-- for one server; NULL = the server's own game_server_id. It replaces the setting CraftingRecipeListServer of
-- content.mechanic_setting, which all servers of one database shared (G-P8-63, data review N-4; removed by
-- content 0554). Read with the server's row at boot (crates/ro-db/src/repo/game_server.rs); a change applies at the
-- next start. Additive.
-- The numbers the window has a list for: 0 Default, 1 AArvad, 2 Tournament, 3 test server, 4 to 7 Galantis; any
-- other number shows none, so an override outside them would refuse every profile recipe.
ALTER TABLE game.game_server
    ADD COLUMN crafting_recipe_list smallint,
    ADD CONSTRAINT game_server_crafting_recipe_list_check CHECK (crafting_recipe_list IS NULL
        OR crafting_recipe_list BETWEEN 0 AND 7);
COMMENT ON COLUMN game.game_server.crafting_recipe_list IS 'server: new (K374); the server number whose crafting recipe list this server offers (Rise: Set_DBInfo 0 Default, 1 AArvad, 2 Tournament, 3 test server, 4 to 7 Galantis); NULL = game_server_id';
