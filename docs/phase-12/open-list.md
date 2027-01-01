# Phase 12 — open items collected at the close of Phase 11 (2027-01-01)

Phase 12 is **not started**. This page collects everything left open when Phase 11 stopped, so the next phase can begin from one list. User decisions are in `docs/brainstorm/2026-12-06-decision-log.md` (up to K424).

## 1. Code state at the handover

| Branch | Head | State |
|---|---|---|
| `phase-11-ahead` | see `git log` (BATCH24 merged, a17b0ec13 or later) | Green (CI affected + heavy). The working code. |
| `phase-11/batch25` | castle lever via `ServerRecvObjeTrigger`, nameless Say/Yell in the castle war room | **Merged** into `phase-11-ahead` (4e637f0e9) after 7946 tests and the codegen checks passed. |
| `phase-11/b26-game-events` | review fixes (items-1 test-shop pool, event-1/2/3, r2-lifecycle-1/2/5, r2-client-input-2, r2-tick-2/3/4) | Written, **not compiled or tested** (low RAM). Hand-written `.sqlx` file for `end_detached_stay`. |
| `phase-11/b26-game-world` | review fixes (world-1/2, instance-1, game-rest-1/2, r2-persistence-1/3, r2-tick-1) | Written, not compiled or tested. |
| `phase-11/b26-db-moderation` (8b177edbf) | db-3, auth-web-3, r2-persistence-4/5, r2-lifecycle-3, r2-events-time-2, K423 (3) (ban counts only registration events), K423 (5) note | Written, not compiled or tested. Hand-written `.sqlx` files (run `cargo sqlx prepare` if the codegen check differs). |
| `phase-11/b26-auth-social` (b42f5095d) | auth-web-1/2, social-desks-1..4, r2-gm-auth-1 (2FA session held until the code), r2-gm-auth-2 (pending 2FA key bound to its panel session), K423 (1)/(2) (password change clears the pending key; switching on asks the password) | Written, not compiled or tested. Security-relevant: test first in Phase 12. Hand-written `.sqlx` file. |
| `phase-11/b26-content-rows` (cecc065b9) | content-protocol-1 (Thunderbreath-only random loot), tools-1, P11-028 code, 4 open-list rows closed | Written, not compiled or tested; needs heavy. |

Phase 12 step 1: join batch25, then the five b26 branches into one batch, run generate + sqlx prepare + `ci -Scope affected,heavy,codegen` + the legacy import rerun, fix the reds, merge, deploy.

## 2. Decisions to implement (not yet in code)

- **K424 (1)** migrate clans with application_type 0 to 1 (Request).
- **K424 (2)** a king's running event survives a new reign; the new king cannot start a second one of the same kind (needs a by-nation query of running events).
- **K424 (4)** the New Year broken-item pool also refuses expiring and bound items.
- **K424 (5)** a disbanding castle holder's former allies outside the ranking are put out.
- **K424 (6)** saved skill-bar profiles follow the live bar on class and nation change.
- **K423 (4)** persistent monument/portal spawns only in the zone 6000 levels: needs a seed rule in `tools/ro-import` level_spawner, a content migration and heavy count updates (not started).
- **K423 (6)** a whole-clan nation change moves members' characters on their old nation's maps to Dorion: needs the `NationMapExit` from ro-game in `ro-db repo/clan/nation.rs`, the memory repo, and moving online members in-game (not started).
- **K424 (3)** and **K423 (5)** need no code (readings recorded).

## 3. Review of the Phase 11 code

- Round 1 (10 slices, 24 agents): 20 confirmed findings, all fixed on the b26 branches (pending test). Results: `.superpowers/sdd/notes/p11-review-2027-01-01.json` (local, not in git).
- Round 2 (10 lenses): 24 findings, most verified and fixed on the b26 branches; `r2-events-time-3` was not a bug. The arithmetic lens found nothing. The **tests** and **protocol** lenses were finishing at the handover; their results are in `.superpowers/sdd/notes/p11-review-lens-{tests,protocol}.json` and become Phase 12 fix items.

### Protocol lens results (partial, stopped at the handover)
- **proto-1 (medium)**: `crates/ro-social/src/skill_bar.rs` sends each saved skill-bar profile entry's `data` as a JSON array, but the client reads it with `GetObjectField("data")` (RE batch17b Q1, RE-3.1 part 2): a loaded profile rebuilds nothing, and the 10-minute load wait is used up. Fix: send an object.
- **proto-2 (low)**: the item-recovery list's `type` carries our own values "1"/"2"/"3" (guessed); the RE gives only its JSON type. Needs a user decision or a recording.
- **proto-1 confirmed by RE (2027-01-01)**: each `results[i].data` of the load reply must be a JSON object (`GetObjectField`); an array faults. The save emit most likely carries the whole slot in one `data` array, so replacing the stored slot per emit is right; if a capture shows several `saveskillbar` emits with the same `index` in one save, switch to accumulating.
- Not yet reviewed by this lens: kingdom window `options`/`buffs`/`manage`, lucky draw join `items`, party board `seek_open`, clan `application_type` values, the `magic_trigger_execute` writer, the event-notify writer (seconds and -1), `catalog/http/*` and `catalog/socketio/facts.toml` changes, the portal/monument writers, the new clan-bank enums and economy reasons.

### Tests lens results (partial, stopped at the handover)
Untested Phase 11 behaviour to cover first in Phase 12:
- **lens-tests-1 (medium)**: `ro-db/src/repo/lucky_box.rs` — a winner whose My Orders box is full: the prize or refund should go to the pending reward store; no test fills the box.
- **lens-tests-2 (medium)**: `ro-game/src/instance/kill_coin.rs` — the Kill Coin party share and the "bag full, no coin" branch; the only test has a lone killer.
- **lens-tests-3 (medium)**: `ro-game/src/instance/inventory.rs` — the kingdom tax through an instance (NPC purchase charges it, the KingdomTax report fills the treasury).
- Not yet matched to tests: instance/event (death_valley, temple, sevenfold_*, five_clan), instance/broken_pool, world/event/service (castle_tax, registration, world_sevenfold), magic/teleport_area, ai/tower, ro-server nameless_chat / sevenfold_gate / event_ban, ro-login gm_two_factor.

## 4. Open-list rows carried over

The Phase 11 open list (`docs/phase-11/open-list.md`) holds **74 open rows** (43 answered). The RE peer's full deep pass (`docs/phase-11/re-full-2027-01-01-verdict-table.md` on the RE branch) classifies them: 36 already settled, 17 need an official recording, 11 need a live client session, 8 partly settled, 3 need build work.

### Needs a live client session on our server
- P11-015 the runtime opcode → handler map: walk `MMOClinetObjectMng` → socket → `+0xf190` with the dumper (recipe in the P11-015 doc; 12 handlers already decoded statically).
- P11-109 Dragon's Lair gates and lift (a lone full GM may enter, K422).
- P11-100 the castle lever's real reach and chat names during the preparation.
- K419 the second-notice dedupe via a zone arrival.
- Death Valley portal FX after SpawnInit, gate checksum, MeteorLocation handle 72, RocoMoniment open; towers' isGuardTower after NpcType 62.
- P11-022 GM test command, P11-023 buff effect on gathering/fishing, P11-026 the 0x03/0x05 inner_sub 1 tail.

### Needs an official recording (plan R1–R10)
Market/stall flows, party rolls and loot, trade, dungeons, combat records (buff end on death, magic trigger clear types 0–3), clan bank, king treasury, shout-monsterinfo, clan rename result texts (codes 0–5), Lucky Draw timing, HTTP goldens, disconnect and two-client tests, zone 0x35 values, official rates and timings, **R10 a successful fishing cast** (P11-057 bite half).

### Measurements on our own server
P11-077/082/084/087/088 are partly settled from client data (Thunder Shock stun, boss AI turn columns, Narun Tower roster, craft speed sources, gold cap 2,100,000,000); the rest of each needs a measured value.

## 5. Environment notes

- The test queue runs **one build slot** (slot 2; `test-queue/pause.txt` = `3 4 5`). Free RAM was 0.2–2 GB during Phase 11's last day; builds and heavy tests are slow and a build dir can exceed 30 GB.
- Subagents: at most 3 at a time, default settings, no workflows (user, 2027-01-01).
- The dev server ran build 0295456b6 at the handover; `a17b0ec13` (BATCH24) is merged but not yet deployed.
