-- Phase 4 Task 20 (final review of the phase). Two settings:
--   * K65 (27-A): which of the five profile lists of content.crafting_recipe_list this server offers.
--     The client's crafting window takes the list of the server number it entered (Set_DBInfo of the
--     widget Crafting: MMOInstance.ServerId, the ID of /servers), so the value is that number. A
--     different value would refuse recipes the player sees. docs/data/tables/crafting_recipe_list.md 1c.
--   * the wait between two switches of the active premium, until now a constant of the server.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('CraftingRecipeListServer', 1, 'count', 'verified', 'client Crafting widget, Set_DBInfo: the list follows MMOInstance.ServerId, the ID of /servers; K65 27-A', 'the server number whose recipe list is offered: 0 Default, 1 AArvad, 2 Tournament, 3 test server, 4 to 7 Galantis; the same number as game.game_server'),
    ('PremiumSwitchCooldownMs', 60000, 'ms', 'guessed', 'ours (Phase 4 Task 14): the client only says to wait for a while', 'the least time between two switches of an account''s active premium; 0 = no wait');
