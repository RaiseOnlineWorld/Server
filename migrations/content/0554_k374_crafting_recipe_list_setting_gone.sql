-- K374 (4) (2026-12-26, question P8-N4-1, approved as recommended): the setting CraftingRecipeListServer (content
-- 0102, K65 27-A) is removed. All servers of one database shared it, so a second server would have offered the
-- first one's recipe list (G-P8-63, data review N-4). The list a server offers is its own number, overridden for one
-- server by game.game_server.crafting_recipe_list (game 0561). The code no longer knows the key, and the loader
-- refuses a key it does not know (crates/ro-content/src/mechanic.rs), so the row goes. Data only.

DELETE FROM content.mechanic_setting WHERE setting_key = 'CraftingRecipeListServer';
