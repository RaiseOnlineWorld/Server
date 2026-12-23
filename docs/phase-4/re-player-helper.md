# Player helper — "ROW Assistant" (T33, static RE 2026-12-21)

## What it is
Rise's **ROW Assistant** (a.k.a. the player-helper / auto-hunt companion): an assisted-combat mode the player toggles with the **`ROWAssistantPress`** input (`MMOPlayerController_C` E50 → `GetChaterHelperComponet` E110). Two faces:
- **Client auto-combat driver** on the player's own pawn: the `CharacterHelperComponent` picks a target, walks to it and casts skills for you.
- **`is_player_helper` actor flag** (`MMO_Native_Player.IsPlayerHelper`, bool @0x1050 / bit `0x20A*8`): marks an actor as a **server-driven AI player-helper pawn** (an AI stand-in companion) rather than a real player. 0 for real characters, 1 only for helper AI pawns. Set on the wire by the `0x83` sub-opcode `0x08` (below). The "12m left"/timer UI (`re-speed-blink-rowa-skillbar`) is the helper's remaining time.

Component: **`AdvancedHelperSystem/CharacterHelperComponent`** (`CharacterHelperComponent_C`).

## Records
**c2s (UDP RPCs on `CharacterHelperComponent_C`):**
- **`StartHelperServer(NewIsStart: bool, TownForce: bool)`** — start/stop the helper; `TownForce` relates to the town restriction (helper can't run in a town / force flag).
- **`ServerGetStatus()`** — request the current helper status.
- **`SetParytTargetServer(Rowtaget)`** — set the helper's target/row selection (party-target for the assist).

**s2c (UDP RPCs, client handlers):**
- **`StartHelperClinet(NewIsStart: bool, Mode, Detay, ErrorMessage)`** → `OnStartHelper` (E8): the start result — whether it started, the `Mode`+`Detay` (the active helper configuration) and an `ErrorMessage` on refusal. Fires `OnStartHelperUI` delegate.
- **`ClinetGetStatus(Mode, Detay, IsShow, Rowtaget)`** → `OnClinetGetStatus` (E7): the status push — current `Mode`, `Detay`, whether the UI shows (`IsShow`), and the row target. Fires `OnStatusHelperUI` delegate.
- **`0x83` / sub `0x08` = `actor_player_helper_flag_update`** (TCP actor-update, handler `0x1457AA380`): sets an actor's `is_player_helper` flag (`+0x1050`). Never captured (owning phase 4, K112). This is how observers learn a pawn is a helper AI.

`Mode`/`Detay` = the helper configuration pair (mode + detail: e.g. skill-rotation / hunt options); `Rowtaget` = the selected target row.

## Client flow (auto-combat driver)
`CharacterHelperComponent` events: `StartHelperBP(NewStart)` → sends `StartHelperServer`; on `OnStartHelper` the client enables the loop. While active it drives the pawn locally:
- **`GetCurremtTarget` / `SetTarget`** — pick/track the current monster target.
- **`GetIsAnim`**, **`MoveBegin`** — gate on animation state, move toward the target.
- **`ChangeNormalAtack`** — toggle auto normal-attack.
- **`SendAtackSkill(SkillID, IsAlanSend)`** — cast an attack skill (`IsAlanSend` = area/ground-targeted), **`SendPartSkill`** (party/support skill), **`SendSelfSkill`** (self buff) — these feed the normal skill-cast c2s path (MAGIC cast), so the helper's attacks ride the same combat records a manual cast does.

So the client is the auto-pilot: it chooses targets and issues the ordinary move/skill c2s; the server validates each as usual. The start itself is server-gated (`StartHelperServer` → `StartHelperClinet` with an `ErrorMessage` on refusal, e.g. in a town / no time left).

## Server part (for the reimpl)
- Accept **`StartHelperServer(NewIsStart, TownForce)`**: check the player may run the helper (not in a restricted zone unless `TownForce`; helper time remaining > 0; not already running), then answer **`StartHelperClinet(NewIsStart, Mode, Detay, ErrorMessage)`** — `NewIsStart=true` + the Mode/Detay on success, or `NewIsStart=false` + an `ErrorMessage` code on refusal.
- Answer **`ServerGetStatus` → `ClinetGetStatus(Mode, Detay, IsShow, Rowtaget)`** with the live helper state; push it again when it changes.
- Honour **`SetParytTargetServer(Rowtaget)`** (store the chosen target row).
- The auto-combat itself needs no new combat records — the client sends ordinary move/skill c2s while the helper is on. Only the **helper lifetime/timer** and the **start gate** (town, time) are server logic.
- The **AI player-helper pawn** variant (`is_player_helper`): if the official server spawns an AI companion pawn, it is an ordinary replicated actor with `IsPlayerHelper=1` (pushed via `0x83/0x08`); otherwise the flag is unused for the client-driven auto-hunt. (Which of the two the live server uses is a capture/server question; the client supports both.)

## Open / needs capture
- The `Mode`/`Detay` value enumerations (hunt modes / detail bitfield) and the `ErrorMessage` codes — not enum-bound in the BP (plain ints/strings); come from the server/DB.
- `0x83/0x08` exact field layout is client-disassembly-only (never captured); `is_player_helper` flag offset `+0x1050` confirmed.

## LIVE map (2026-12-22, PID 16944, local server, read-only) — ROWA = "Automatic Attack"
The ROW Assistant is the client **"Automatic Attack"** auto-combat bot. UI windows: **`Automatic_Main_C`** (main panel) + **`AutomaticAttack_C`** (`WBP_RowaPanel`). The component is `CharacterHelperComponent_C` (on the PC); the logic is the **native `CharacterHelperSystem`** class.

**Live component (`CharacterHelperComponent` @PC, props_size 1808) — runtime state:**
- `IsStart` (bool @212) = false (not running now); `IsForceStop` (byte @214).
- `NativeOwnerController` @400 (the PC), `ServerNativeGameState` @408 (`SocialGameState_C`), `OwnerNativePlayer` @416 (the pawn).
- `CurrentTarget` (Object @424), `BeginLocation` (Vector @432 = where the helper started), `TargetLocation` (Vector @456).
- Delegates: `OnStartHelperUI` → `AutomaticAttack_C::StartHelperUIEvent`; `OnStatusHelperUI` → `Automatic_Main_C::CustomEvent` + `AutomaticAttack_C::StatusHelperEvent`.
(The `Mode`/`Detay`/`Rowtaget` are RPC params passed through, not stored as reflected fields; the persisted config is the native helper-settings struct below.)

**Native `CharacterHelperSystem` surface (ufunction-native-map) — the full ROWA map:**
- **Lifecycle:** `StartHelperServer` @0x1455751C0 (c2s start), `StartHelperClinet` @0x145574F70 (s2c start result), `StartHelper` @0x145574EE0 (apply), `ServerGetStatus` @0x145561DF0 (c2s status req), `ClinetGetStatus` @0x145517570 / `OnClinetGetStatus` @0x1455520E0 (s2c status), `OnStartHelper` @0x1455554D0, `TownForce` @0x145576340 (town restriction), `IsPlayerAI` @0x142DDCCC0 (is this an AI helper pawn).
- **Settings (persisted):** `GameManeger.GetCharacterHelperSettings` @0x145525490 / `UpdateCharacterHelperSettings` @0x1455769D0 (server-stored config), `SetHelperSetting` @0x14556B040. (The settings struct = what the bot casts / pots / recovers; Mode/Detay select a preset.)
- **Targeting:** `GetCurremtTarget` @0x145526900, `SetTarget` @0x145572060, `SetTargetParty` @0x1455720F0, `SetParytTargetServer` @0x14556F560 (c2s party target), `ResetTarget` @0x14555A720, `CheckTargetSkill` @0x14550EA70, `MoveBegin` @0x14554E5C0, `GetBowDistance` @0x145524F70, `GetIsAnim` @0x14552AB30.
- **Skill casting (the bot's actions):** `SendNormalAtack` @0x14555E200 / `ChangeNormalAtack` @0x14550D8D0, `SendAtackSkill` @0x14555CB70, `SendPartSkill` @0x14555E220, `SendPartTeleportSkill` @0x14555E320, `SendSelfSkill` @0x14555EEA0 — these feed the normal MAGIC-cast c2s (the bot casts via the same combat path a player does).
- **Decision predicates:** `IsAtackSkill` @0x1455421D0, `IsTargetSkill` @0x145546DA0, `IsPartSupport` @0x145545300, `IsPartyRecovery` @0x145545390, `IsRecoverySelf` @0x145545E80, `IsPotHP` @0x145545A80, `IsPotMP` @0x145545B10 — so the bot auto-uses **HP/MP pots**, **self/party recovery**, **support skills**, and attack/target skills per the settings.
- **Party assist:** `CreatePartyFrame` @0x14551BFB0, `InsertPartyFrame` @0x1455414C0, `RemoveParytUser` @0x145559FC0, `OnPlayerUserStatusUpdate` @0x145554510 — ROWA can run as a **party-assist** (heal/support party members), not only solo auto-attack.

**So ROWA exists and is complete client-side:** start/stop (server-gated by town/time), a persisted settings preset (attack/support/pot/recovery rules), client-driven target selection + MAGIC-cast skill sends, and optional party-assist. The server owns only the start gate + helper lifetime + the settings store; the combat rides ordinary c2s. (The `is_player_helper` AI-pawn flag, §above, is the separate server-AI-companion variant.)

## LIVE — authoritative helper RPC param layouts + MMOPlayerHelperDb (#2, read_functions on CharacterHelperSystem, 2026-12-22)
The "shared-thunk" helper calls, with real UFunction params (class `CharacterHelperSystem` @0x7FE8DDFB5620):
- **`ServerGetStatus(IsShow: bool)`** (c2s) — request the helper time budget; IsShow = whether to show the UI. (Corrects the earlier no-param guess.)
- **`ClinetGetStatus(Mode: FMMOPlayerHelperStartMode, Detay: MMOPlayerHelperDb)`** + **`OnClinetGetStatus(Mode, Detay)`** (s2c) — the status reply; carries the Mode tier + the full time-budget struct.
- **`StartHelperClinet(NewIsStart: bool, ErrorMessage: FString, Mode: FMMOPlayerHelperStartMode, Detay: MMOPlayerHelperDb)`** (s2c) — the start result: whether it started, an error string, the tier, and the time budget.
- **`StartHelperServer(NewIsStart: bool, TownForce: bool)`** (c2s, from earlier) — start/stop request.
- **`SetParytTargetServer(Rowtaget: ...)`** (c2s), **`OnPlayerUserStatusUpdate(Type: enum, Status: enum)`** (party-member status).

**`FMMOPlayerHelperStartMode`** (the `Mode`): FreeMode 0, PremiumMode 1, StopMode 2.

**`MMOPlayerHelperDb`** (the `Detay`, 64 B — the real ROWA time accounting):
| field | off | type |
|---|---|---|
| FreeBegin | 8 | DateTime (8B) |
| PremiumBegin | 16 | DateTime (8B) |
| HelperTotalMinutes | 24 | int |
| HelperPowerTotalMinutes | 28 | int |
| HelperFreeCurrentMinutes | 32 | int |
| HelperPremiumCurrentMinutes | 36 | int |
| HelperPremiumPowerCurrentMinutes | 40 | int |
| HelperFreeLimit | 44 | int |
| HelperPremiumLimit | 48 | int |
| HelperPremiumPowerLimit | 52 | int |
| HelperTotalDailyMinutes | 56 | int |
| IsUpdate | 60 | bool |
| IsActive | 61 | bool |

**CORRECTION to the "12m left is a design placeholder, never sent" note (see [[re-speed-blink-rowa-skillbar]]):** the real ROWA time budget IS sent — it rides `MMOPlayerHelperDb` in `ClinetGetStatus`/`StartHelperClinet` with three tiers (Free / Premium / PremiumPower), each with a Current-minutes field + a Limit, plus a daily total and Free/Premium begin-timestamps. **Per the official captures (T33, 20 `ClinetGetStatus` observed): the `...CurrentMinutes` fields are minutes REMAINING (not elapsed), and the `...Limit` fields were 0 in those captures. Observed values: `HelperFreeCurrentMinutes`=117, `HelperTotalMinutes`=338, `HelperPremiumCurrentMinutes`=455 (= 117+338, i.e. the sum).** So the UI shows the `CurrentMinutes` value directly (minutes left); it is not `Limit − Current`. (Capture evidence supersedes my earlier `Limit − Current` inference.)

## LIVE while ROWA actively OPEN + auto-box running (2026-12-22, PID 37500, Dorion, local server, read-only)
Observed with the player's own ROW Assistant panel open and "auto-box" (auto-loot) active — the first capture of the live widget tree while running:

**Runtime state (still) reads idle at the reflected layer:**
- `CharacterHelperComponent` (@0x…, on the PC): `IsStart`@212 = **false**, `IsForceStop`@214 = **0**, `CurrentTarget`@424 = **null**, `TargetLocation`@456 = {0,0,0}, `BeginLocation`@432 = a real world pos (set once at start).
  - **Caveat on the `IsStart`=false reading (peer):** I read this in **"Dorion 2" (channel 2)**, whereas the peer's server log shows the assistant actively casting/killing around 15:50–15:53 in **channel 1**. So at the instant of my read the assistant may not have been on an active hunt tick (different channel/moment). **This reading does NOT prove `IsStart` is never set while the bot runs** — it only shows it can read false while the panel is open and the character is idle in another channel. Whether `IsStart` tracks the active hunt needs a read taken during a confirmed active tick on the same channel.
- `AutomaticAttack_C` (`WBP_RowaPanel`): `isTimer`@3044 = **0**, `SetTimer`@3048 TimerHandle = **0** (no client countdown running), `Is New Start`@3040 (native bool) = **true**. Confirms the time budget is server-authoritative, not a client timer (consistent with the MMOPlayerHelperDb-over-RPC model above).

**Widget UI map (`AutomaticAttack_C`, props_size 3106) — the live panel controls:**
- **Time displays (TextBlocks):** `TimeLeftAll` / `TimeLeftAll_2`, `ServerFreeTime` ×4 (`ServerFreeTime`, `_1`, `_2`, `_3`), `DropTime`.
  - `TimeLeftAll.Text` = the template **`"Total Minutes : {1}\r\nPower Up Total Minutes : {2}\r\nTime spent with Magic Puppet : {3}\r\nTime spent with Power : {4}"`** — the four `{n}` are filled at runtime from `MMOPlayerHelperDb`. **CORRECTION (peer):** "Magic Puppet" is **not** a pet companion — it is a **consumable item that adds hours to the assistant's time balance** (7 h each; the "Power Up" item adds 3 h). So {1}/{2} = total (normal / power-up) minutes of balance, {3} = minutes contributed by Magic-Puppet items, {4} = minutes contributed by Power(-Up) items. (This is the ROWA time-budget accounting of `MMOPlayerHelperDb`, not a pet counter.)
  - `ServerFreeTime.Text` = **`"Ücretsiz haklar günlük olarak sıfırlanır (22:00 Sunucu Saati UTC +3 )"`** — the **free ROWA allowance resets daily at 22:00 server time (UTC+3)**. (New concrete fact; not previously documented.)
- **Auto-potion thresholds (EditableTextBox + CheckBox pairs):** `HpeditableTextBox_1` + `Hpblock_CheckBox1`/`_2`/`_1`, `MpeditableTextBox_2` + `MPblock_CheckBox_11` — HP/MP % threshold entry + enable toggles (the bot pots below the typed %). (The `Is*HP/MP` predicates in the native surface above read these.)
- **Skill config (WrapBox slot containers):** `WrapBox_Attack` (attack skills), `WrapBox_Support` (self support), `PartySkillsWrapBoxSupport` + `PartyRecoveryWrapBoxSupport` (party assist skills). These back the `IsAtackSkill`/`IsPartSupport`/`IsPartyRecovery` predicates.
- **Codes:** `PartyCodeeditableTextBox` (party join code), `TpCodeeditableTextBox_3` (a TP/teleport code box).
- Buttons: `StartButton` (`hoveredButton2_C`) here; `Start_Button`/`Settings_Button`/`Info_Button` on the `Automatic_Main_C` window; status line `RichTextBlock_52`.

**So "auto-box" (oto kutu) is a panel toggle inside this same `AutomaticAttack_C` widget**, driven client-side off the same helper tick; it is not a separate component. Nothing in the reflected state gates it beyond the server start/time budget already documented.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
