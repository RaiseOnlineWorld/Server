# ReloadMagicClinet — the client re-reads skill tables from its local SQLite DB (BP, 2026-12-26)

Resolved live + offline: ReloadMagicClinet is a paramless Blueprint event on **SocialSystemComponent_C**
(confirmed via the live client, build 3794 — the UFunction has no native code, outer =
SocialSystemComponent_C). Its ubergraph handler (statement/offset 20059) and the c2s counterpart
`ReloadMagicServer` (offset 20070) both call exactly one function:

> **`SqlLiteBlueprintFunctionLibrary::LoadSkillMain()`** — paramless.

## Answer
On ReloadMagicClinet the client **re-loads its skill/magic tables from its local SQLite database** (the
`SqlLiteBlueprintFunctionLibrary` reads the client-side Content/Database SQLite — the KGG-encrypted game-config
DB, see memory `db-pak-cipher-cracked`). It is:
- **NOT** a server-sent table — the RPC is paramless, it carries no data.
- **NOT** a mere cache clear — it actively calls `LoadSkillMain` to reload the main skill table from the DB.
- a re-read of the client's **own local SQLite** skill data.

So `/ReLoadMagic` works as the user described: the server reloads its DB skill tables, then broadcasts
`ReloadMagicClinet` to clients; each client re-runs `LoadSkillMain()` to re-read its local SQLite skill table
so run-time skill-value changes take effect without a restart. `ReloadMagicServer` is the c2s trigger that
runs the same reload on the caller.

Implication for our server: we can trigger the client re-read by sending `ReloadMagicClinet` (paramless), but
the values the client then shows come from the client's OWN local SQLite skill DB — so a server-side skill
value change is only reflected on the client if the client's local DB carries it (the RPC does not ship the
new values). Which SQLite table `LoadSkillMain` reads (SKILL_MAIN / MAGIC_*) is in the native
`LoadSkillMain` body (a one-function decompile when the disassembly lands), but the mechanism — local-DB
reload, not server push — is settled.
