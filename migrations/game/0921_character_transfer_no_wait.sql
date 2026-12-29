-- K404 (5), P9-276 (2026-12-28, user): no wait after a character export. The official export guide and the client's
-- screen count no wait, so the setting of K251 (game 0453) stays and defaults to 0 = no wait. A value an operator
-- already changed is kept.
UPDATE game.server_settings SET
    value = '0',
    description = 'K251, K404 (5): days before a transferred character can be transferred again; 0 = no wait (the default: the official guide and the client show none)'
WHERE key = 'character_transfer_wait_days' AND value = '7';
