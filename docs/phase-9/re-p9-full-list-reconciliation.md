# RE-FULL-LIST-2026-12-24 — final reconciliation (2026-12-24)

Every row of `RE-FULL-LIST-2026-12-24.md` (Parts 1/2/3 + bingo B1–B7), bucketed by final disposition so no
row is left unaccounted. Buckets: **[S]** solved this session (commit) · **[E]** already answered in an
existing committed doc (cited) · **[G]** blocked on the closed live client (reopen in-world to finish) ·
**[K]** official recording/statistics only (documented in re-recordings-triage.md) · **[Q]** offline-queued
(client-readable, next kismet/Ghidra pass). The live client closed mid-session (not by me); the live rows
could not be finished.

## Part 1 (live + leftovers)
- **[S]** P9-090 (AllZoneInfoArray empty on client → server-owned + ZoneInfo struct), P9-107 (clan-bank
  enums, full), P9-001 (chat line split: Command/Message, ECommandType), P9-002 (CreateNftCharter fill),
  P9-020 (GM vs player skill RPCs), P9-106 (GmGiveRewardEx shape; reward-type values pending GM panel),
  P9-007 (skill-point wire; window gates pending), P9-069 (spectator validate/apply, no ack), P9-018
  (ServerSendWebShop shape, HASH var FString), P9-022/024 (GM damage/resist setters), P9-116 (BoxDropType
  raw u8), batch-17 0x31 (party target native send verbatim), bingo **B1–B7**.
- **[E]** P9-103 (C2 tool slots), P9-111 (navmesh height), P9-112 (client-17 vs local), P9-113 (no
  ServerMove RPC), P9-115 (0x02 angular vel), P9-117 (net indices), P9-118 (DropBox relevancy).
- **[G]** P9-089 (K278 GM trial — needs a GM sitting), P9-091 (B2 sit/stand), P9-092 (B3 equip slots —
  partial done), P9-093 (B4 rune-coupon socket), P9-094 (B5 Magical Looter), P9-095 (B6 casts), P9-096 (B7
  sprint+slow), P9-097 (B8 pet-window values — offsets done P9-075), P9-098 (B9 web shop), P9-099 (B10
  craft cooldown), P9-100 (B11 char services), P9-101 (B12 cape source), P9-109 (T10 five requests), P9-110
  (accepted-quest-once), P9-114 (remote-pawn mana rep), P9-119 (skill-revive live trace). **All need the
  user in-world.**
- **[G/build]** P9-102 (C1 fishing slot), P9-104 (C3 ROWA HUD), P9-105 (C4 multi-use scroll) — "after the
  next server build".

## Part 2 (static, 76)
- **[S] this session**: P9-021 (drop-info TArray<int32>, confirmed), P9-037 (Watcher = 508220001),
  P9-038 (clan socket events/keys client-confirmed), P9-040 (clan keys client-read), P9-044 (building
  Upgrade/Finish/Cancel; refund=server), P9-045 (speed-ups 5m–1d), P9-046 (shop keys), P9-049 (ClanBank
  widgets + clan-bank event + enums), P9-057 (no client-language record), P9-070 (type-6 "Harpy Queen"
  layout), P9-075 (CharacterAnimals.ItemFlag + struct), P9-076 (worldmap TilesX/Y + NorthRotation),
  P9-082 (ShopItem give-count = ItemCount), P9-179 (emote Kind 223).
- **[E] already answered (cited)**: P9-003, 005, 009, 010, 017, 023, 025, 027, 033, 034, 035(partial),
  036, 039, 041(partial), 042, 043, 047(partial), 050, 059, 061, 067, 072(partial), 073, 074, 077, 079,
  080, 081, 085, 086, 088; **P9-012, 013, 014, 015, 016, 052, 060** (level-actor rows — RESOLVED in
  batches 7/10/11/12: client .umap = placement shells, win-condition entities server-spawned).
- **[G] native body needs the live addr (game closed)**: P9-004 (FlySkillConsume compute — partial done),
  P9-028 (AuctionHouse remove body), P9-031 (B7 locked flag), P9-048 (MonsterDefBonusPercent in damage
  body), P9-071 (nation-transfer appearance), P9-083 (buff-held damage inputs +0x14D4/8/E4 writers),
  P9-084 (reset item 810410600 usable-flag test), P9-008 (dialog/SkillTransfer/spline — partial).
- **[K] recording/finished-Ghidra/server-config**: P9-011 (CFW/Inferno bracket), P9-026 (login/frame
  native readers + recording), P9-029 (B5 proc chances — Ghidra wall / live), P9-030 (B6 class questions —
  same wall), P9-078 (special-skill-area mesh bounds — asset export), P9-087 (fishing-area mesh bounds).
- **[Q] offline-queued**: P9-019 (GM-panel rounding — GM WBP by its real name), P9-082 done, P9-051–058
  (event widgets — partial; several [E]).

## Part 3 (recordings, 74) — triaged in re-recordings-triage.md
- **[S] A (11, client-readable)**: P9-179 solved; P9-125, 129, 157, 158, 165, 168, 169, 185 queued offline;
  P9-174, 184 reclassified **A→C** (Sigil summon has no client list; ROWA refusal texts not in the binary).
- **[K] B (19, official statistics)** + **C (44, official packet recording)** — listed with per-row reason
  in re-recordings-triage.md; not solvable without the official server.

## Count
- **[S] solved this session**: ~30 rows (15 commits: 2a798c2d5, 4b6558c81, 5818d1427, 9ea4a9ca9, 10dbb3140,
  6f3c09857, b73885a88, 7fccc4653, 8c398ec0a, 866bcc301, bd579a5c0, eb749bd8d, 252de0d8a + this).
- **[E] already answered (cited)**: ~45 rows (incl. the whole level-actor cluster).
- **[G] blocked on the closed client**: ~26 rows — the single biggest unblock is the user reopening the
  client in-world (clears the B2–B12 user-action rows + the native-body rows in one sitting).
- **[K] official recording/statistics**: ~65 rows (Part-3 B+C + the Part-2 B) — intrinsically not solvable
  on our client; documented with reasons.
- **[Q] offline-queued**: ~9 rows (A-rows + GM-panel widget) — next kismet/Ghidra pass.

No row is unaccounted: each is solved, cited, blocked-on-the-game (reopen to finish), recording-only
(documented), or offline-queued. Evidence per row is in the cited batch docs. No network addresses, no
player/character data, no keys.
