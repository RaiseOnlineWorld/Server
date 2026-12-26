-- K309 (2) (2026-12-24, user decision): an e-mail address belongs to one account only. The address is the
-- way back to a forgotten account password (docs/phase-8/web-panel.md, section 7), so two accounts on one
-- address would let the owner of the mailbox reset both, and the reset could not tell them apart.
--
-- Compared without case, as the login name is (`account_login_name_key`): the domain of an address has no
-- case (RFC 5321 2.4), and the mail providers deliver `Ali@example.org` and `ali@example.org` to the same mailbox, so
-- for "one account per address" they are one address. The panel already compares them so at the reset.
-- `account_email_check` holds printable ASCII only, and the "C" rules fold exactly A-Z, as for the names.
-- A unique index, not a constraint: a constraint cannot hold an expression. NULL (no address) stays free
-- for every account.
--
-- Existing rows are never changed here: when two accounts already share an address, the migration stops
-- with the count and leaves the decision to the operator (which account keeps it). The addresses are
-- personal data, so the message names none (R-SEC-1); the query in the message lists them.

DO $$
DECLARE
    shared bigint;
BEGIN
    SELECT count(*) INTO shared
    FROM (
        SELECT 1 FROM game.account
        WHERE email IS NOT NULL
        GROUP BY lower(email COLLATE "C")
        HAVING count(*) > 1
    ) AS duplicates;
    IF shared > 0 THEN
        RAISE EXCEPTION 'K309: % e-mail address(es) stand on more than one account of game.account (compared without case); an address may belong to one account only. Nothing was changed. Find them with: SELECT lower(email COLLATE "C"), array_agg(account_id) FROM game.account WHERE email IS NOT NULL GROUP BY 1 HAVING count(*) > 1; then set the address of every account but one to NULL and migrate again', shared;
    END IF;
END
$$;

CREATE UNIQUE INDEX account_email_key ON game.account (lower(email COLLATE "C"));
