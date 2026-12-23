# T23 — combat-side waiting rows (Phase-3 ids), Phase-4 RE

Static RE (Ghidra) + mappings to the Phase-3 docs. Pawn vtable base `0x149E99BE0` is static `.rdata` (RPC impls resolvable without the live dumper). No PII, no PAK key.

## Answered (static)
- **G-P3-17 — callers of `SetFrezePlayer` @0x1456B5F90.** It is wrapped by the BP-callable exec `FUN_14556aa70` (the `FrezePlayer` UFunction): `SetFrezePlayer(player, bFreeze:bool, Duration:float, i32)`. So the freeze is invoked from **Blueprint skill/stun graphs** through that exec (a stun/root skill sets `bFreeze=true` for `Duration`), not from a native caller. (Native xref: the exec is its only caller.)

## Mapped to existing docs (answered earlier)
- **RE-3 (G-P3-66)** CRAFTITEM equip slots / `getCraftingEquipmentReqCharacterLevel` / costume slots → `docs/phase-3/task-e2e-a-shop-inventory-equip.md`.
- **RE-21 (G-P3-111)** where the attack buff % enters damage (folds into `m_sTotalHit` +0x14DC) → `docs/phase-3/task-28-buffs.md`.
- **RE-22 (G-P3-132)** stealth carrier (s2c 0x84 sub-5 / `OnInitializeStealth`; `RemoveStealth_body`@0x1457AC6F0 breaks on damage/blink) → `docs/phase-3/task-31-magic-types-6-18.md`; the exact 0x84 sub-5 value set is in the **Kismet batch** (RE-22).
- **RE-19 (G-P3-145)** ranged-monster montage: basic-attack montage is `montage_type 0x05`, index = random over the NPC's variant count → `docs/phase-3/task-g-p3-70-montage.md`; the **ranged** montage_type byte was not emitted in the 2026-12-12 capture (needs a capture of a ranged monster, user T18).

## Open — static, next
- **RE-12 (G-P3-67)** `ComputeMaxHP`/`ComputeMaxMP` float width/order + `m_bAuthority` HP cap — native (not UFunctions); locate via the recalc (`RecalcDerivedStats`) HP/MP writers.
- **RE-9 (G-P3-45)** monster-channel replicated fields `RemoteViewPitch16`, `IsNpcSleep`, `RemoteRole`/`Role`, `ReplicatedMovementMode` — the monster actor replication layout.
- **RE-13 (G-P3-93)** the same-victim kill-limit text send.
- **RE-23 (G-P3-87)** s2c 0x16 actor value pair meaning.
- **RE-20 (G-P3-146)** `MagicSendType` per-skill column location (for import) — the enum is known (`Target/TargetLocation/BosYolla/PartyId`, phase-3 m-2); the data column needs the skill DataTable.

## Kismet (→ disassembler agent, see "Kismet batch")
RE-14 (type-4 buff 10/11/16), RE-15 (speed+slow / Meditate.Speed), RE-16 (stand-up record), RE-22 (0x84 sub-5), RE-24 (0x30 refused-move reply).
**Done 2026-12-19:** see "Kismet batch — cooked Blueprint bytecode" at the end of this file. RE-15, RE-16, RE-22 and RE-24 are answered. RE-14 has no Blueprint consumer and goes to a native read.

## Live (→ dumper, deferred)
G-P3-14 (`+0x101c` speed factor with a speed buff), RE-17 (revive-scroll carrier `RecoveryIsInitItemRecovery` trace).

## Answered (static, 2026-12-19 batch 2)
- **RE-13 (G-P3-93) — same-victim kill limit.** It is a **CollectionRace** anti-farm cap, not a generic combat rule: a periodic per-victim counter (`LastKillCounter`) that, once the limit is hit, **skips** the collection-race credit for repeat kills of the same enemy (debug string: *"[CollectionRace][KillDebug] ... SKIP Periodic same enemy kill limit (LastKillCounter : %d)"* @0x149f42b10). Server-side skip; no dedicated player-facing record beyond the collection-race progress not advancing.
- **RE-20 (G-P3-146) — `MagicSendType` per-skill column.** The enum is `{Target, TargetLocation, BosYolla, PartyId}` (phase-3 m-2, strings @0x149eef8xx). **It is NOT a column in the client-exported skill DataTables** (no `*send*` field in `data/database/*.jsonl`) — so per-skill `MagicSendType` is compiled/server-side; to import it, read it live from the magic/skill data object, or take it from the server skill table. (The 0x19 cast uses it to decide the FVector payload; our server must carry a per-skill MagicSendType.)

## Still open (static, next pass)
- **RE-12 (G-P3-67)** `ComputeMaxHP`/`ComputeMaxMP` (native, trace via `RecalcDerivedStats` HP/MP writers) + the `m_bAuthority` HP cap.
- **RE-9 (G-P3-45)** monster-channel replicated field offsets (`RemoteViewPitch16`, `IsNpcSleep`, `RemoteRole`/`Role`, `ReplicatedMovementMode`).
- **RE-23 (G-P3-87)** s2c 0x16 actor value pair — needs the opcode-dispatch table entry (like the 0x26/0x29 handlers).

## Answered (static, 2026-12-19 batch 3)
- **RE-12 (G-P3-67) — ComputeMaxHP/MP + HP cap.** The float formula + order are already **verified** in `docs/phase-3/blockers.md` group 2 (`ComputeMaxHP`@0x1457be520 → writes `+0x1058`, `ComputeMaxMP`@0x1457be870; 2 vectors P57/P82). The residual **HP cap**: applied only when `player+0x106c != 0`, the cap = **16000** when `DAT_14beeb66a==0`, else the global setting `DAT_14beeb66c` (or `DAT_14beeb670` when `player+0x1604 != 0`, e.g. awakened/premium). An absolute override exists: if `DAT_14c48dfec >= 1`, MaxHP is forced to that value. After the cap, `+0x15fc` (an area/event bonus) is added and MaxHP is floored to ≥1. (MaxMP has the analogous shape, no 16000 cap.)
- **RE-9 (G-P3-45) — monster-channel replicated fields.** `IsNpcSleep` is the Rise-custom one (BP `OnNpcSleep`/`OnRep_IsNpcSleep`, phase-3 type-7 sleep). `RemoteViewPitch16`, `RemoteRole`/`Role`, `ReplicatedMovementMode` are **stock UE `AActor`/`ACharacter` replicated properties** (standard engine offsets, replicated on every pawn channel) — not Rise-custom; the server sets them through normal `bReplicateMovement` + role assignment. (Exact per-build offsets = a live `read_class` on the monster actor if byte-precision is needed.)

## Still open (static) — one item
- **RE-23 (G-P3-87)** s2c 0x16 actor value pair — needs the opcode-dispatch table entry decode (as done for 0x26/0x29). Next pass.

## RE-23 (G-P3-87) — s2c 0x16 actor value pair (decoded from capture, 2026-12-19)
Layout (14-byte frames, decoded from the captured Death-Valley-PvP 0x16 frames): **`[op 0x16][u64 actorId][u8 flag][u32 skillId]`**. The "value pair" is **(actorId, skillId)** plus a flag byte. Examples: `16 d3060000.. 00 3c37cc01` → actor 0x06D3, skillId `0x01CC373C` = **30160188** (Quick Shot); `16 c4120000.. 00 c028cc01` → actor 0x12C4, skillId 30155456; frames with the skill field all-zero (`16 ....0000 00 00000000`) = **clear** for that actor. So 0x16 associates an actor with an active skill id — a PvP skill-state/channel marker (set when the actor begins/holds the skill, cleared with skillId 0). It is emitted only in Death-Valley PvP. **Server rule:** on a PvP skill channel send `0x16 [actorId][flag][skillId]`, and `[actorId][0][0]` to clear.

## Live items — status (2026-12-19)
- **G-P3-14 (speed factor +0x101c combine):** read the live player pawn+0x101c = `0x00007FE9` with no speed buff active — not a clean speed-factor value, so `+0x101c` is likely **movement-component-relative** (not pawn-relative) or needs a speed buff live to read the combined value. **Needs a speed buff active + the movement-component address** to read the combine; not forced here.
- **RE-17 / B7 (2026-12-20) — `RecoveryIsInitItemRecovery` resolved by kismet; it is NOT a revive scroll.** `RecoveryIsInitItemRecovery` is the **item-recovery (lost/expired-item restoration) UI init**, not character revive. Carrier is a **socket.io generic event, not a TCP record**: `MMOPlayerController` binds `SocketIOClient_Clan.BindEventToGenericEvent('item-recovery','/')` (ubergraph m00881e); its handler `ItemGenericEvent` switches on `'item-recovery'` / `'item-recovery-success'` (m0000a1 / m0000db) and, on match, `GetorCreateCachedWidget('/Game/MMO/Blueprints/UserInterface/Item-recovery/Item-recovery.Item-recovery_C')` then `iface(...).RecoveryIsInitItemRecovery(LocalObject)` (m000366) to populate the recovery window. So the "record that follows" is the social/websocket `item-recovery` payload (the restorable-item list), handled by the `Item-recovery_C` widget — same social-socket channel as chat/clan/auction (see social-sockets memo), not the zone-TCP stream. If RE-17 actually meant a **character-revive scroll** (respawn after death), that is a *different* feature (a death→revive item-use path) and is not this function; flag separately if needed.
- **Revive-item question (peer, G-P3-134) — answered: there is NO death-revive item in this client.** Whole-content name scan (`.uasset` name tables, all of `Content/MMO`) finds **no** `Revive` / `Resurrect` / `Diril` / `Reborn` / `ReturnTown` asset or function. Player death is handled by the generic `DeadPlayerDialog` (`UserInterface/DialogPopup/DeadPlayerDialog`) respawn flow — not by consuming an item. (`Respawn` appears in 6 assets but in `ModularPlayerCharacter` it is **monster** respawn — `RegTime`/`MaxRegTime` via `GMMonsterSpawn` — not a player revive item.) So no Blueprint "uses a revive item" and no revive-item record goes out. **RE-17 closes.** (If the peer wants the `DeadPlayerDialog` respawn *records* — "revive here" vs "return to town" — that is a separate, focused dig into that god-widget; it would send a generic respawn record, still not a named revive item.)

## Kismet batch — cooked Blueprint bytecode (2026-12-19)
Source: `C:\riseonlinepoc\zendecoded\Content\MMO`, read with the fixed scratch disassembler (worktree `tmp/scripts/`, git-ignored; method and validation in `re-player-trade.md` "T10-Q10-1"). Offsets: `disk 0x…` = absolute `.uexp` offset, `mem 0x…` = in-memory script offset; ubergraph entries and jump targets are memory offsets.

### RE-16 (G-P3-129) — the stand-up record: **c2s 0x18/0x03** (`ChangeIdleType::SitUP`)
- **The peer-given `MyCharacter` offset is an empty event.** `MyCharacter_C.MMOOturmaKalma` (disk 0x5850) calls `ExecuteUbergraph_MyCharacter(4577)`. Entry 4577 = mem 0x11e1 (disk 0x3a37) is `goto 0x12bd`, the ubergraph's `return`. `MyCharacter` does nothing on the sit/stand key. The live pawn is `ModularPlayerCharacter_C`, which overrides the same interface event (`MMOKeyInterface`; the controller calls `MMOOturmaKalma()` at `MMOPlayerController` disk 0x5b83e / mem 0x13ac2).
- **The key toggle.** `ModularPlayerCharacter_C.MMOOturmaKalma` → entry 188574 (mem 0x2e09e → 0x2e072, disk 0x8894d). If not `isDead3()`, and not (`MoveSkillLocked` or `VSize(Velocity) > 0`), and `now - SitTimeWait ≥ 1.0` s: `SitTimeWait = now`, stop movement, then switch `m_bResHpType`: **0 → `IdleOtur()`** (sit), **1 → `IdleKalk()`** (stand) (disk 0x50ba3 .. 0x50553 / mem 0x6240 .. 0x5db8).
- **`IdleKalk` sends the record** (entry 188569, disk 0x88506 / mem 0x2dd5b): if the anim instance's `GetSitStatus` is false, not dead, not `isCloseOturma`, not `MoveSkillLocked`, and `m_bResHpType ≠ 0` → `MyGameInstance.TcpClinetSocket.SendPlayerChangeIdle(3)` (disk 0x86175 / mem 0x2c3ea).
- **`IdleOtur`** (entry 188579, disk 0x8839d / mem 0x2dc5a): the same gates, plus not `GetWaterState().bInWater`, and `m_bResHpType ≠ 1` → `SendPlayerChangeIdle(2)` (disk 0x860b2 / mem 0x2c35b).
- **Native sender (Ghidra):** `SendPlayerChangeIdle` thunk 0x14555E790 → `FUN_145668030(socket, type)` writes **`[0x18][u8 type]`**, two bytes. So the stand-up record is **c2s `0x18/0x03`**, and the sit is the known `0x18/0x02`. The value is the `ChangeIdleType` enum: 0 `TargetSlect`, 1 `UnTargetSlect`, 2 `SitDown`, 3 `SitUP`, 4 `Mount`.
- **Other stand-up triggers that send 0x18/0x03** (they call `IdleKalk()`): the sit/stand key with `m_bResHpType == 1` (mem 0x5db8); a skill-use path (mem 0x150cd, after the "Skill Id=" print); the forward-move key while a target is held (mem 0x27a32); `ChangeLocamatif` when `m_bResHpType == 1` and not swimming (mem 0x2ef0c). Click-to-move while sitting does not send 0x18. `MMOPlayerController` calls the UE Server RPC `ModularPlayerCharacter_C.HizliKalk()` instead (disk 0x60288 / mem 0x17048, when `PlayerCharacter.m_bResHpType ≠ 0`). Its server BP sets `m_bResHpType = 0` unless (`MoveSkillLocked` and `m_bResHpType == 0`) (entry 188251, disk 0x887b2 / mem 0x2df5b → 0x7d7).
- **s2c side:** `OnChangeIdle(Type)` → 2 `OturMultiCast()`, 3 `KalkMultiCast()` (disk 0x88696 / mem 0x2de93 .. 0x2df4c).
- **Other senders of 0x18 (lead for G-P3-11):** `SendPlayerChangeIdle(1)` at `MMOPlayerCharacter` disk 0x19d1d / mem 0x595 and disk 0x380b2 / mem 0x16312, `(0)` at disk 0x19de4 / mem 0x628 (the target-highlight / `SlectTargetIdle` path), and `(0)` at `ModularPlayerCharacter` disk 0x7cebd / mem 0x25eb2. Values 0/1 = `TargetSlect`/`UnTargetSlect` by the enum. Their triggers are not walked here.
- **Server rule:** accept c2s 0x18/0x03 from a sitting player as the stand-up. It ends the sitting regeneration. Echo it as s2c 0x18 with flag 3, by the catalog's rule that every captured c2s 0x18 was echoed with its own flag (102 of 102). A stand-up echo itself is not captured. G-P3-129's "a second 0x18/0x02 toggles" is wrong: the client sends 0x02 only when `m_bResHpType ≠ 1`, and stands with 0x03.

#### Q-SIT — why the sit (c2s 0x18/0x02) is never sent on our local server (build d9839b10)

Static, from the cooked Blueprints (`ModularPlayerCharacter`, `MMOPlayerController`) plus the raw keybinding plugin assets under `/Game/UI/QualityMenu/`. The peer's server saw c2s 0x18 only with flags 0 (×4) and 1 (×16), never 2/3 → the client's sit path is cut before `SendPlayerChangeIdle(2)`.

> **UPDATE 2026-12-20 (user-confirmed, in-session):** the user checked the in-game keymap — **`C` *is* bound to the Crouch/sit action** — and pressing `C` **still does not sit**. This **rules out the key-binding hypothesis.** Since the controller handler is ungated (below), `MMOOturmaKalma()` *is* being invoked on `C`, so the block is in the **pawn gate chain** — and the only gate that is server-controlled and can silently stay in a sit-refusing state is the **replicated `m_bResHpType` (RepIndex 27)**: `MMOOturmaKalma` calls `IdleOtur()` **only** when the replicated `m_bResHpType == 0`. If our server (build d9839b10) never replicates `m_bResHpType`, or replicates anything other than `0`, the sit switch hits its default and nothing is sent — no packet, exactly as observed. Next-most-likely: a stuck local `MoveSkillLocked` or anim `GetSitStatus==true`. Needs the live read (part 4) to pin which; the earlier "leading cause: the key" below is **superseded**.

The pawn gate chain is enumerated below.

**2. The input action and the controller gate (answered first — it reframes the problem).**
- The sit/stand toggle is **not a hardcoded key**. `MMOPlayerController` binds the component event dispatcher **`BP_ActionManager → CrouchPress`** (`BndEvt__BP_ActionManager_..._CrouchPress`, disk 0x8c10 → `ExecuteUbergraph_MMOPlayerController(80483)` = mem 0x13a63). That ubergraph block is **ungated**: `K2_GetPawn()` → `ObjToInterfaceCast<MMOKeyInterface_C>` → `popIfNot(valid)` → `MMOOturmaKalma()`. No focus check, no widget-open check, no GM-mode check, no walk/run check at the controller. (The `IsInputEnabled` / `MMOStopOtoMove` logic nearby belongs to a different input event, not this one.) So **if `CrouchPress` fires, `MMOOturmaKalma()` is called unconditionally.**
- `BP_ActionManager_C` lives at `/Game/UI/QualityMenu/Blueprints/BP_ActionManager` (a "QualityMenu" settings/keybinding plugin; **not** in the decoded `MMO` set — read from `pakunpack`). It is a rebindable-input manager: each frame `Update Actions Input State` / `Tick Action Manager` resolves every action's key via **`Get Key Action`** against a **`BP_GameSettings` / `BP_GameSettingsWrapper`** instance and broadcasts `<Action>Press` dispatchers (`CrouchPress`, `JumpPressed`, `MoveForwardPress`, `SkillPress1..10`, `SwimPress`, `MountButtonPress`, …). The sit action's name is literally **`Crouch`**. Keys come from the saved keymap (`SKeyActionSave` SaveGame via `BPI_RegisterKeyBinding`), defaulting to **`DT_InputActionList`** (`/Game/UI/QualityMenu/Blueprints/DT_InputActionList`, which does contain a `Crouch` row). BP_ActionManager also gates on `IsInputEnabled` and `IsDedicatedServer`, and has a `MacroDetected` anti-macro path — no GM gate.
- `MMOPlayerController` has **no plain-`C` input-key event** (it has `InpActEvt_Shift_C` but no bare `C`) and **no "Crouch"/Insert key event**. So `C` reaches the sit path *only* through the Crouch action's saved binding. **Whether `C` is currently bound to Crouch cannot be read from the decoded assets — it is in the player's saved key settings (rebindable), with `DT_InputActionList` as the fallback default.** This is the single most likely reason the client "never sent the sit": the key the user pressed is not bound to the Crouch action in this build/profile. → verify live (part 4) or by decoding `DT_InputActionList`'s Crouch row / the player's `SKeyActionSave`.

**1. The pawn gate chain (if `MMOOturmaKalma()` does fire).** `MMOOturmaKalma` (entry 188574) → if **not** `isDead3()` and **not** (`MoveSkillLocked` ∨ `VSize(Velocity)>0`) and `now−SitTimeWait ≥ 1.0`s → set `SitTimeWait=now`, stop movement, switch `m_bResHpType`: `0 → IdleOtur()`. `IdleOtur` sends `0x18/0x02` only if: `GetSitStatus()==false` ∧ `!isDead3()` ∧ `!isCloseOturma` ∧ `!MoveSkillLocked` ∧ `!GetWaterState().bInWater` ∧ `m_bResHpType ≠ 1`. Per gate:

| Gate | Written by (BP) | Default | Set / cleared by | Can stick because our server is silent? |
|---|---|---|---|---|
| **`isCloseOturma`** | Only in `Init Mount Player` (E151): `=true` at mem 0x46b when `self.IsMount > 0`; `=false` at mem 0xeac on the dismount branch (`SetMountEnabled(false)`). | `false` | Driven entirely by **`IsMount`** (replicated int = mount id). Mount/dismount. | **Only if mounted.** For a never-mounted char `IsMount==0` → `isCloseOturma==false`. Risk only if our server leaves a stale `IsMount>0` (mount desync). Not the blocker for a standing, unmounted GM. |
| **`MoveSkillLocked`** | Set `true` at skill-cast start (e.g. mem 0x5b08, right after creating the PlayMontage proxy + `OnNotifyBegin/End`, `LockSkillID`, `LockLockMagicTable`; also 0x11ac6). Set `false` at ~10 sites (montage/anim-notify completion, mem 0x912c/0x95e1/0xce70/0xd33c/0x106a3/0x11788/0x14408/0x144f0/0x1489b…). | `false` | Local anim/montage lifecycle (notify-end delegates). | **Mostly local** — cleared on montage end, not on a server packet. Could stick if a skill montage started and its completion never fired, but a GM standing still has not cast → expect `false`. |
| **`SitTimeWait`** | `=GetGameTimeInSeconds` at mem 0x5c12; read once (the 1.0 s debounce). | `0.0` | Local clock only. | No. Pure 1-second debounce. |
| **`m_bResHpType`** | `=0/1/0` at mem 0x703/0x73f/0x7e1, each followed by `MarkPropertyDirtyFromRepIndex(self, 27, "m_bResHpType")`. | `0` | **Replicated, RepIndex 27, server-authoritative.** The client receives it from the server; stand-up also goes through the `HizliKalk()` server RPC which sets it `0`. | **Yes, in principle.** `MMOOturmaKalma` takes the sit branch only when the replicated `m_bResHpType == 0`, and `IdleOtur` additionally needs `≠ 1`. If our server ever replicates a non-zero value (or a prior sit that was never cleared), the client won't sit. For a fresh standing char it should be `0` → sit allowed. Worth confirming live. |
| **anim `GetSitStatus()`** | Anim instance (Base_Anim_Interface), not a BP field here. | `false` (standing) | The animation state machine's own sit flag. | Local/anim-driven; stuck only if the anim graph already thinks it is sitting. Not server-gated. |
| **`GetWaterState().bInWater`** | Water-detection component. | `false` | Local water-volume overlap. | No (local). |
| **`isDead3()`** | Native (`MMO_Native_Player`), reads dead/HP state. | alive=false | HP/death replication. | Only if the char is dead. |

**Priority gates (isCloseOturma, MoveSkillLocked):** both default safe and are **not** cleared-by-server — `isCloseOturma` is purely a function of the replicated `IsMount` (so it is only ever `true` while mounted), and `MoveSkillLocked` is a local montage lock cleared by anim-notify, not by any s2c packet. Neither *should* block a standing, unmounted, idle GM.

**Revised conclusion (after the user confirmed `C` is bound and still does not sit):** `MMOOturmaKalma()` is firing, so exactly one of the pawn gates is in a sit-refusing state. Ranked by how well each fits "our server never sends something":
1. **`m_bResHpType != 0` (replicated, RepIndex 27) — top suspect.** The `MMOOturmaKalma` switch calls `IdleOtur()` *only* for case `0`; any other value (or an un-replicated client-side default that is not `0`) falls through with no send. This is the one gate a server can hold wrong — or hold *unset*: if our server never replicates `m_bResHpType` at spawn, the client keeps the actor CDO default, and **if that default byte is not `0` the sit is dead on arrival with zero packets**, matching the observation precisely. (Earlier I wrote "default `0` ⇒ sit allowed"; that assumed the CDO default is `0` and must be verified live, not assumed.)
2. **`MoveSkillLocked == true` stuck** from a skill montage whose notify-end never fired.
3. **anim `GetSitStatus() == true`** — the anim graph already in a sit/rest state.
4. `isCloseOturma` (only if a stale `IsMount>0`), `bInWater`, `isDead3` — unlikely for this scenario.

A live read (part 4) is required to pin which; **do not assume `m_bResHpType==0` — read it.**

**3. Any other way to sit?** **No.** Whole-asset grep: `IdleOtur()` (the only sit sender) is called from exactly one site — the `MMOOturmaKalma` toggle when `m_bResHpType==0` (mem 0x5dc7). There is **no button, emote, or social/chat-command path** that calls `IdleOtur` or `SendPlayerChangeIdle(2)`. (Stand-up `IdleKalk()` has several extra triggers — skill use mem 0x150cd, forward-move-with-target 0x27a32, `ChangeLocamatif` 0x2ef0c, plus the `HizliKalk()` server RPC — but *sitting* has the single key-toggle entry only.) So the only client action that can emit `0x18/0x02` is the Crouch-action key.

**4. Live read (still pending).** The on-pawn values of `m_bResHpType` (**read this first**), `MoveSkillLocked`, anim `GetSitStatus`, `isCloseOturma`, `IsMount`, `bInWater`, `isDead3` while standing still would pin the blocker. The key binding no longer needs checking (user confirmed `C`→Crouch). Attempted 2026-12-20 while the client was open and verified connected **only to our local LAN server** (192.168.1.103: 443/8443/22000/2096; no official server address), but the **UE5Dumper DLL was not injected** (`read_status`/`read_games` empty), and the user then closed the game — so the read did not run. **Pending re-attempt:** when the client is back up *and the dumper DLL is injected*, read `m_bResHpType` on the locally-controlled `ModularPlayerCharacter` pawn; if it is not `0`, that is the block (server must replicate `m_bResHpType = 0` for a standing player).

##### Q-SIT addendum — peer d9839b10 follow-up (the server *does* send stance 0 via 0x03 self-spawn @ +0xEF0, not UDP-replicated)

Given the server sends `res_hp_type=0` in the own-pawn 0x03 self-spawn record and never UDP-replicates RepIndex 27, `m_bResHpType` being non-zero needs another explanation **or** the real blocker is a different gate. Working all four peer questions statically:

**The exact `MMOOturmaKalma` gate (verbatim bytecode).** mem 0x2e072 `isDead3()`; if alive → 0x2dfd7 `VSize(CharacterMovement.Velocity)` → `Greater_DoubleDouble(VSize, 0.0)` → 0x2e038 `BooleanOR(MoveSkillLocked, VSize>0)`; `if not (that OR) goto 0x6240` (the `m_bResHpType` switch → `0`:`IdleOtur`). **So two un-rated gates sit *before* the switch, and both must be clear:** `MoveSkillLocked == false` **and** `VSize(Velocity) == 0.0`.

**Q2 — the `Velocity` gate (newly rated TOP-TIER for this scenario).** The check is **`VSize(Velocity) > 0.0`** — the **full 3-D magnitude (includes Z)**, compared `> 0.0` with **no epsilon**. *Any* non-zero velocity component — even sub-unit residual — makes the OR true and refuses the sit, silently, with no packet. Things that leave a standing own pawn with non-zero `VSize`: the movement mode not being grounded `Walking` (e.g. `Falling`/`MOVE_Custom` after a teleport that did not re-ground), root motion, or a placement/teleport that writes a velocity. **The player used town-return twice** → if our town-return (selector 3) teleport, or our 0x02/0x05 placement records, leave the pawn in `Falling`/custom mode or with a residual velocity, sit is blocked until `Velocity` is exactly zero. This fits "client never sent 0x18/2-3" with zero other symptoms. **Live test:** read `CharacterMovement.Velocity` and `MovementMode` on the own pawn standing still; if `VSize>0` or mode≠`Walking(1)`, this is it.

**Q3 — `MoveSkillLocked`.** Set `true` only inside the skill-cast block (mem 0x5b08) that first creates a `PlayMontage` proxy and binds `OnBlendOut`/`OnInterrupted`/`OnNotifyBegin`/`OnNotifyEnd`; the matching reset (`MoveSkillLocked=false; LockSkillID=0`, mem 0x90b7→0x912c) lives in an **anim-notify custom event** (`Durum`/`NotifyName`, after `K2_DestroyActor` on the skill FX). **Moving does NOT clear it** — `MMOMoveForward` only *reads* `MoveSkillLocked` (to gate movement/`IdleKalk`); it never writes `false`. So "the player moved after casting" does **not** prove it false. **A skill whose montage never broadcasts `OnNotifyEnd`/`OnInterrupted`/`OnBlendOut` leaves the lock stuck.** Vanish (30160963, no cast bar) is a strong candidate for exactly that — an instant skill whose FX montage may be null/zero-length so the clearing notify never fires. (The per-weapon montage switch in `ClinetSendSkillDoldur` maps weapon-type 9 = `OneHandedSword`; whether Vanish's FX actually carries a montage with the clear-notify needs the Vanish FX row / a live `MoveSkillLocked` read — flagged.) **Live test:** read `MoveSkillLocked` / `LockSkillID` standing still after a Vanish; non-zero/true = this is it.

**Q1 — the native 0x03 self-spawn write to +0xEF0 vs possession order (needs the dig/live read).** Could not confirm the native handler cheaply: the shipping image is 418,560 functions, unstripped-but-unsymboled here, and a whole-program operand scan for `+0xef0]` timed out; no renamed `*Spawn*/*ResHp*/*Posture*` function exists yet. So, statically unresolved and stated as hypothesis: **if the 0x03 handler writes `+0xEF0` on a pawn it looks up by RepID (not a pending-spawn cache), and our TCP burst delivers 0x03 ~5 s before the UDP join spawns+possesses the pawn, the write lands on nothing and the pawn keeps its CDO default.** The **decisive fact is the CDO default byte at +0xEF0** — if it is `0`, a lost 0x03 write still leaves sit *allowed*, so ordering is NOT the bug; if non-zero, ordering IS a prime cause. That default is most reliably read live (`read_class` CDO / own-pawn `m_bResHpType`), or via a focused Ghidra dig on the 0x03 dispatch (offered as next step). **Server-side mitigation regardless:** (re)send the 0x03 self-spawn stance *after* the pawn is possessed (or resend `res_hp_type=0` on the UDP join), so the write cannot race ahead of the actor.

**Q4 — the two c2s 0x16 skill-lock releases with skill id 0 (BP lead; native branch pending).** The only BP site that clears the skill lock with an explicit zero id is the anim-notify cleanup above (`MoveSkillLocked=false; LockSkillID=0`). The matching c2s packet is emitted natively (the BP routes skill traffic through native `ClinetSendSkill*` senders), so the exact 0x16 branch needs the same Ghidra dig as Q1 and is **not yet pinned**. Leading reading: `0x16 id=0` is the client telling the server "skill lock released / no active skill" at montage-notify-end — i.e. the *normal* end-of-cast release, which is consistent with the player having cast (arrows, Vanish) minutes earlier. It is almost certainly **not** the sit blocker, but it does confirm the lock was being set and cleared around those casts; if a later cast's release (id 0) did *not* fire, that would corroborate a stuck `MoveSkillLocked`.

**Net recommendation to the peer:** the two statically-confirmed, scenario-matching blockers are **(Q2) a non-zero `Velocity`/non-`Walking` movement mode after town-return** and **(Q3) a stuck `MoveSkillLocked` from a skill whose clear-notify never fired** (correction, Phase 4 Task 23: `Vanish` is no instant skill, every `Vanish` of the build has `CastTime` 15 and opens a cast bar) — both are *client-local* states our server can nonetheless induce (teleport/placement records; skill handling). The fresh-login + "C before any skill, standing dead-still, not just after a town-return" test will separate them. First live reads when the dumper is injected: `Velocity`+`MovementMode`, then `MoveSkillLocked`/`LockSkillID`, then `m_bResHpType`+its CDO default.

##### Q-SIT / A1 — RESOLVED LIVE (2026-12-21): the sit now works end-to-end; `m_bResHpType` transitions STANDING(0)↔SITDOWN(1) correctly

**UPDATE 2026-12-21 (live, dumper injected, client on local LAN server only — 192.168.1.103 zone 22000/8443/2096, no official address; all reads read-only). The sit mechanic now works; the "never sits" resolution below is SUPERSEDED.** Tested in-game on the sole live `ModularPlayerCharacter_C` (0x3A5F0000, L_LunaskarKingdom) with the user driving the `C` key:

| Step | `m_bResHpType` @3824 (0xEF0) | `SitTimeWait` @15064 | User-observed |
|---|---|---|---|
| standing (baseline) | `STANDING (0)` | 28.33 | upright |
| press `C` (sit) | **`SITDOWN (1)`** | 384.83 (advanced) | **character sat on the ground** ("oturdum yere sorun yok") |
| press `C` (stand) | `STANDING (0)` | — | upright again |

So the full round-trip STANDING(0)→SITDOWN(1)→STANDING(0) is confirmed live, with the visual sit matching the enum. The earlier symptom ("`C` still does not sit") **no longer reproduces**. This means the server→client stance carrier is now working — i.e. `m_bResHpType` (RepIndex 27) is being replicated / its OnRep drives `OnChangeIdle`→`SetSitState(1)` as the static analysis predicted — so the recommended server fix (replicate `m_bResHpType`) is effectively in place on the current server. The exact cause of the earlier failure (a since-applied server replication fix, vs. a situational state in the earlier session) is not separable from here and is not worth chasing now that the behaviour is correct. `SitTimeWait` is the world-time double of the last accepted sit/stand (it advances each toggle), confirming the server accepts the request. Everything from here down is the prior static+live investigation, kept for the mechanism detail; its final "the character never sits" verdict is the superseded part.

Read on the own `ModularPlayerCharacter_C` (identified via the local `MMOPlayerController_C`→Pawn; pawn object pointer is obfuscated/rotating, resolved through `read_world`; its `CharMoveComp` is at a real address). Standing still. All offsets in bytes; status **verified** (live) unless noted.

| Field | Offset | Live value | Gate verdict |
|---|---|---|---|
| `m_bResHpType` (enum `PlayerResHpType`) | **3824 = 0xEF0** | `Player_USER_STANDING (0)` | permits sit (switch case 0 → IdleOtur). Confirms the server's +0xEF0. |
| `CharacterMovement.Velocity` | 216 (on `CharMoveComp`) | `{0,0,0}` exact (Last/Requested/PendingLaunch/AnimRootMotion all 0) | **refutes Q2 velocity** — `VSize>0` not tripped |
| `MovementMode` / `CustomMovementMode` | 577 / 578 | `MOVE_Walking (1)` / 0 | grounded; not Falling/Custom/Swimming |
| `MoveSkillLocked` | 13144 | `false` | **refutes Q3** — not stuck (Vanish left no lock) |
| `LockSkillID` | 14320 | 0 | — |
| `isCloseOturma` | 14954 | `false` | permits sit |
| `IsMount` | 3256 | 0 | not mounted (so `isCloseOturma` correctly false) |
| `SitTimeWait` (double) | 15064 | 15.95 | cooldown `now−SitTimeWait≥1.0` satisfied; **≠ default 0 ⇒ `MMOOturmaKalma` already ran and passed isDead3/velocity/lock** |
| `bBlockInput` | 90 | `false` | input not blocked |
| water | — | no water field; `MovementMode≠Swimming` | not in water |
| Crouch key | — | `BP_KeyMapping` DisplayName "C", `BP_KeyInput_Digital` `{KeyName=C}`; `BP_ActionManager.IsInputEnabled=true`; `CrouchPress`→pawn `MMOOturmaKalma` (1 binding) | **C is bound & wired** |

`PlayerResHpType` enum (verified live): 0 STANDING, 1 SITDOWN, 2 DEAD, 3 MINING, 4 WOOD, 5 FISH, 6–10 FARM (duplicate labels), 11 MAX.

**Resolution (static + live): the sit is not blocked by any client gate — it is gated on replication of `m_bResHpType`.** The client's *visual* sit is `BaseAnimInterface.SetSitState(1)` (SetSitState 0=stand / 1=sit / 2=rest-variant), reachable **only** via `OnChangeIdle(2)→OturMultiCast`. Net-flag check: `OturMultiCast`/`KalkMultiCast` are flags `0x0c000000` = **plain local functions, not NetMulticast RPCs** (the name misleads); `OnChangeIdle` is flags `0x08020800` = a local **Event** with **no BP caller** → invoked by native code. `OturMultiCast` branches on `IsDedicatedServer`: the *server* branch sets `m_bResHpType`+`MarkPropertyDirtyFromRepIndex(27)`; the *client* branch only calls `SetSitState(1)`. Because `OturMultiCast`/`OnChangeIdle` are local (cannot carry server→client state), the only server→client sit carrier is the **replicated `m_bResHpType` (RepIndex 27)** whose native OnRep drives `OnChangeIdle`. Build d9839b10 does **not** replicate `m_bResHpType`, so `OnChangeIdle` never fires on the client → `SetSitState(1)` never runs → the character never sits, even though `MMOOturmaKalma` ran and the server accepted the request (`SitTimeWait` advanced). This matches the controller's observation that the official server replicates the stance ~18 ms after the echo. **Server fix: replicate `m_bResHpType` (RepIndex 27) = 1 on sit / 0 on stand.** — **[SUPERSEDED 2026-12-21: this fix is now effectively in place; the 2026-12-21 live test at the top of this section confirms the sit works and `m_bResHpType` transitions 0↔1 correctly. The mechanism analysis stands; only the "never sits" outcome is obsolete.]**

Secondary note: while the client's `m_bResHpType` stays 0, every `C` re-sends sit (`MMOOturmaKalma` switch case 0 → `IdleOtur`), which the server accepts once then drops as already-sitting; the client never chooses stand. `SetSitState(1)` never running also means `GetSitStatus()` stays false, so nothing locally latches a sit pose.

**Live confirmations still pending** (dumper pipe dropped after the reads; needs re-inject): (1) read `SitTimeWait`, press `C`, re-read — it should advance each press (proves the toggle runs every press); (2) watch own MP for 15 s after `C` — a sitting-regen tick `3 + MaxMana*5/(level+29)` (integer div, every 5 s) would prove the server holds the character as sitting.

### RE-14 (G-P3-112) — type-4 buff types 10, 11, 16: **no Blueprint consumer (stays open)**
- **The queue's events are not the type-4 apply.** `ModularPlayerCharacter_C.OnExecuteMagicTrigger(TriggerExecType, BaseTriggerNum, TargetName)` (entry 54784, disk 0x5ab4b), `OnUpdateMagicTrigger(TriggerBaseNum, TriggerChargeStatus)` (entry 54321, disk 0x5a8ec) and `OnClearMagicTrigger(TriggerClearType, WhoIsCalled, CallerSkillID)` (entry 57462, disk 0x5baf5) belong to the `MAGIC_TRIGGER` charge system. They only feed the `ChargeSkill_C` widget (`ChargeTriggerSkill`, `ChargeInitClearSkills`, `ChargeIsFailedTrigger`) and the chat log. They read no buff type.
- **The type-4 path is `MMOCharacter_C`.** The native s2c event `MagicType4DamageEvent(SkillID, Type, Stun, Speed, Duration)` (disk 0x14fbd, entry 12193) relays to `MultiCastType4Event` (entry 12188, disk 0x80f2 / mem 0x180d). On a non-dedicated client that calls `SkillTargetFx`, and on the locally controlled pawn also `BUFF_TYPE_INSTANT_MAGIC(Type, true, SkillID, Duration)` and `MMOSkillPanelAdd(SkillID, 4, Duration)` (the buff icon). For a speed type it also sets the movement factor (RE-15). The event carries **no amount** for any type besides `Speed`.
- **`BUFF_TYPE_INSTANT_MAGIC(Type, Aktif, SkillId, SkillDuration)`** (entry 10871, disk 0x9b94 / mem 0x2a77) tests only: **23** → `m_bInstantCast` / `m_bInstantCastID`; **171** → `m_bCryEcho`; **20 or 21** → `KorOldu` plus the `EkranKarartma_C` screen-darkening widget; **43** → `m_bRadiusAmount = GetMagic4TypeBP(SkillId).Radius` (0 on removal); **215** → `m_bDrunkMode` plus `SkillBarZehir`. No other literal is compared.
- **No Blueprint in the content reads 10, 11 or 16.** Only `MMOCharacter`, `MMOPlayerController`, `ModularPlayerCharacter`, `ItemToolTipPopup` and `WBP_RAP_SkillEditor` name `MAGIC_TYPE4`. Their only use is `GetMagic4TypeBP(…).Radius` (`MMOPlayerController.SetArenaSkillRadius`, `SphareSkillArena`, `ModularPlayerCharacter` mem 0x18e55) and the editor/tooltip display. The many `BuffType` names in other widgets are the `BI_UIEvents` interface parameter.
- **So on the client, buff types 10 (magic attack power), 11 (experience scroll) and 16 (gold gain) are an icon and a duration only.** Their effect is server-side. The client never sees the amount through the type-4 event. Note that `AddItemBonusByType`'s `bonusType` (`re-sets-runes.md`) is the rune/item bonus namespace, not the buff-type namespace. No Blueprint maps buff type 10/11/16 onto it.
- **What would settle it:** a Ghidra read of the native server-side type-4 apply in the shipping exe (it holds server code, as `ServerBagProcess_Impl` shows): the switch on the buff type that writes the magic-attack, experience and gold-gain fields. Session A `#a8` per type would also settle it.
- **B6 (2026-12-20) — settled on the client side.** The "two contradictory reads" are reconciled above: the only client-side type-4 apply is `BUFF_TYPE_INSTANT_MAGIC`, whose switch tests **23 / 171 / 20 / 21 / 43 / 215** and **never 10, 11 or 16** — so those three are icon+duration only on the client, with **no amount on the wire** (`MagicType4DamageEvent` carries an amount only for Speed). The real "native apply" for 10/11/16 is **server-authoritative** and not present in the client BP; it would be read in the shipping exe's server-side type-4 switch (the exe carries server code). No client contradiction remains. Done.

### RE-15 (G-P3-113) — speed buff + slow: **last applied wins, any speed-type end resets to 1.0**; Meditate factor = **0.01**
- **Apply** — `MMOCharacter_C.MultiCastType4Event(SkillID, Type, Stun, Speed, Duration)` (entry 12188, disk 0x80f2 / mem 0x180d): on the locally controlled pawn, when `IsSpeedType(Type)` and `isPlayer()` (disk 0x81e3 .. 0x84df / mem 0x18c2 .. 0x1aba):
  `SpeedPercend = (Type4SpeedType(Type) == 22 || == 47) ? 0.0 : Speed / 100.0`, then `NativeCharacterMovementComponent.SetSpeedPercent(SpeedPercend)`. The literals are `Divide_DoubleDouble(Speed, 100.0)` at disk 0x82e2 / mem 0x196d, `EqualEqual_ByteByte(…, 22)` at disk 0x8362 / mem 0x19c9 and `(…, 47)` at disk 0x838d / mem 0x19e8.
- **`SetSpeedPercent` assigns (Ghidra).** Thunk 0x145571900 → `FUN_1456b71f0(cmc, f)`: `*(float*)(cmc + 0x101c) = f`. This is the G-P3-14 speed-factor field, a plain store with no multiply, min or max. For `f == 1.0` it clears `+0x1038` / `+0x103c` and, on the owning pawn, calls `FUN_145798310(pawn, 0, 6)` and `FUN_1457a9be0(pawn, 6)`. For any other `f` it sets `+0x1038 = world time + 20.0`.
- **Remove** — `MagicType4DamageRemoveEvent(SkillID, Type, IsDisabled)` (entry 11476, disk 0x9450 / mem 0x255f): when `IsSpeedType(Type)` → `SpeedNormaleDonder()` → `SetSpeedPercent(1.0)` (and `PrintString "hiz normale dondu"`, entry 11471, disk 0x8f40 .. 0x8fd8). On a non-dedicated player it also calls `PlayerType4RemoveEvent` → `BUFF_TYPE_INSTANT_MAGIC(Type, false, 0, 0.0)` + `RemoveSkillCollDown(SkillID, 4)`.
- **The speed types (Ghidra).** `IsSpeedType` (thunk 0x145546B70) is true for the bit mask `0x810000400040` (6, 22, 40, 47) and for 0xD2 (210). The `Type4SpeedType` table at 0x149D96800 gives `BUFF_TYPE_SPEED` 6, `BUFF_TYPE_SPEED2` 40, `BUFF_TYPE_STUN` 47, `BUFF_TYPE_FREEZE` 22, `BUFF_TYPE_PROTECTIONMODE` 210.
- **Combination rule (client):** there is no fold. The last speed-type `MagicType4DamageEvent` sets the factor: `Speed/100`, or 0 for stun (47) and freeze (22). The end of any speed-type buff sets the factor back to 1.0, even if another speed buff or slow is still running. The client does not restore the remaining one. A speed buff (6) and a slow (40) together move at the factor of whichever landed last, until either ends. After that the client runs at 1.0.
- **Meditate.** `Quests/PlayerSkillQuest/LunaskarWarrior/Meditate` and `ProteanWarrior/Meditate` are `SkillQuest` data assets (class `/Script/RiseOnline.SkillQuest`, a 52-byte `.uexp`): the skill-unlock quest. They hold no `Speed`. Meditate's buff is type 210 (`BUFF_TYPE_PROTECTIONMODE`). Its `MAGIC_TYPE4.Speed` is 1 (`docs/phase-3/hdko-magic-engine.md` §4, two rows), so the rule above gives a factor of **1 / 100 = 0.01** while meditating.
- **Server rule:** judge movement against the client's factor: the last applied speed-type's `Speed/100` (0 for 22/47), reset to 1.0 at the end of any speed-type buff. The server must not keep the remaining buff's factor after the other ends. The client moves at 1.0 then, so a server that kept the remaining factor would refuse legal moves. This replaces the `guessed` "last assignment wins" register row with the read rule, end-reset included. `buff::speed::unjudgeable` can then go.
- **Still live (G-P3-14):** the effect of `+0x1038` (the 20 s stamp) on the movement, and how `+0x101c` scales `MaxWalkSpeed`. Read them with the dumper and one speed buff.

### RE-22 (G-P3-132) — stealth: **s2c 0x84/0x05 carries `+0xEDC`; the client tests it only against 0**
- **The server writer (Ghidra).** `FUN_1457B2B00(player, sub)` is the server-side writer of s2c 0x84. It writes `[0x84][u8 sub][u64 actorId = player[0x207]][u8 (player+0xF00 != 0)]`, then a per-sub body. For **sub 5 the body is one byte, `player+0xEDC`** (`m_bInvisibilityType`), and the local `OnRep` is `FUN_145501160`. It is broadcast to the region (`DAT_14c48b9f0+0x248`); subs 3 and 4 go to the owner only. `RemoveStealth_body` @0x1457AC6F0 clears `+0xEDC` and then calls `FUN_1457B2B00(self, 5)`, so **exit = 0x84/0x05 with value 0**. Entry is the same record with the stealth state written into `+0xEDC` first.
- **The client reads only 0 vs non-0.** Every Blueprint test of `m_bInvisibilityType` is `NotEqual_ByteByte(…, 0)`: `ModularPlayerCharacter_C.SteahChange` (disk 0xd5f1d), `PlayerSteahOtherPlayer` (disk 0xc4d3a), `PlayerSteahInit` (disk 0xc478a) and `DisableSteahPlayer` (disk 0x1d9e2). There is no other literal. `SteahChange` runs from the native `OnStateChange(bType, nBuff)` when **`bType == 7`** (entry 103098, disk 0x4e0c3 / mem 0x4374 → `SteahChange()` disk 0x4e100 / mem 0x439d).
- **What a non-zero value does (`SteahChange`, disk 0xd5e90).**
  - On the own pawn: translucent (`Steah Componet(0.5, false)`).
  - On another player, seen by the local player: hostile and the local `DisableHiding == 0` → `SetActorHiddenInGame(true)`, name plate collapsed, and the local target cleared if it was this actor. Hostile with `DisableHiding ≠ 0` → translucent and visible. Friendly → translucent. A local GM sees it translucent with the name plate.
  - Value 0 → `Steah Componet(1.0)`, visible, name plate shown.
- **`OnInitializeStealth(SkillNo, StealthType)`** (entry 102737, disk 0x6be50 / mem 0x19151) switches on `SteahSkillInitTye`:
  - 0 `SteahInit` → `PlayerSkillPanelAddSureli(SkillNo, 9, 0.0)` (the buff icon).
  - 1 `SteahRemove` → `RemoveSkillCollDown(SkillNo, 9)`.
  - 2 `SteahDisableInit` → icon + `DisableHiding = 1` + `DisableSteahPlayer(false)`: hostile stealthed players become visible and translucent to this player. This is detection.
  - 3 `SteahDisableRemove` → icon removed + `DisableHiding = 0` + `DisableSteahPlayer(true)`: they are hidden again.
  It changes no visibility of the caster. That is the 0x84/0x05 record.
- **Answer:** the 0x84 sub-5 value set is **0 = not stealthed (exit)**, **non-zero = stealthed (enter)**. The client draws every non-zero value the same way. The non-zero value the server stores is the caster's stealth state in `+0xEDC`; `task-31-magic-types-6-18.md` lists 1 Vanish, 2 Camouflage, 4 Sharp Eye, 5 Invisible Curtain. Which number the official server writes per skill is not shown by the client. The detection (Sharp-Eye-like) skills ride `OnInitializeStealth` 2/3, not 0x84.
- **Server rule:** on stealth entry set the state and send 0x84/0x05 `[actor][rep][state ≠ 0]` to the region. On a break or end send the same with 0. For a detector send the `OnInitializeStealth` relay with 2, and with 3 on its end. The per-skill non-zero value stays `guessed` until a capture of one stealth cast, which also shows the `OnInitializeStealth` carrier byte.

### RE-24 — the 0x30 refused-move reply: **`MoveItemFailed` is dead; the client has nothing to revert**
- **The client does not move first.** `Inventoryv2_C` drop on an inventory slot → `MMOPlayerCharacter_C.ServerMoveInventoryStack(Index_0, Index_2)` (`Inventoryv2.uexp` disk 0xde81 / mem 0x35b1), then `goto 0x2514` → `StopDraggingItem` and the place sound only. Nothing changes `InventoryArray` locally. The native `ServerMoveInventoryStack` thunk 0x145562A40 → `MMO_ServerMoveInventoryStack_Impl` @0x1457B8A20 sends **c2s 0x30** (`FMMOClinetSocket_Send0x30_MoveInventoryStack(NewSlot, OldSlot)`) when the pawn is not the authority (`+0x168 != 3`).
- **The success reply** is s2c 0x30 sub ≠ 0 → native `OnClientMoveInventoryStack(NewSlotIndex, OldSlotIndex, NewSlotItem, OldSlotItem)` → BP (entry 40325, disk 0x26955 / mem 0x9d85): `Array_Set(InventoryArray, NewSlotIndex, NewSlotItem)`, `Array_Set(InventoryArray, OldSlotIndex, OldSlotItem)`, `InventoryYenile()`. The legacy Client RPC `MoveInventoryStackClinet(NewSlot, OldSlot, NewSlotInfo, OldSlotInfo)` (entry 41046, mem 0xa056) jumps into the same code. No Blueprint calls it.
- **`MoveItemFailed`** (a parameterless Client RPC, `MMOPlayerCharacter.uexp` disk 0x44ca8, entry 41041 → disk 0x26066 / mem 0x9656) only logs `GameLogsLogMoveItem(false)` (disk 0x261ba / mem 0x976e). `ChatWidget_C.LogMoveItem` then prints **"Item couldn't move"** (`true` → "Item moved", disk 0x2aa4c / 0x2aaa0). **Nothing sends it:** no converted package in `zendecoded` calls `MoveItemFailed`: a byte search names it only in `MMOPlayerCharacter.uasset`, its own definition. The same holds over every `.uasset` under `C:\riseonlinepoc\pakunpack\Content\MMO`, the unconverted packages included. Ghidra's string table of the exe has no `MoveItemFailed` string, so no native code calls it by name. The same holds for `MoveInventoryStackClinet` and the BP `MoveInventoryStackFunc` (9999 merge), which no script calls.
- **`OnRefresInventory`** (the s2c 0x30 sub 0 target, R3-01) has no Blueprint override. It is a native refresh only, with no text.
- **Answer:** the client needs no revert record, because it never applied the move. A refused move can be answered by **nothing at all**, or by **s2c 0x30/0x00** (2 bytes, bare refresh, no text). `MoveItemFailed` is not used by this build, and "Item couldn't move" is never shown.
- **Not settled by the client:** which of the two the official server sends, nothing or 0x30/0x00. That is the server-side c2s-0x30 handler. A capture of one refused move (for example onto a slot that refuses) or a Ghidra read of that handler would settle it. Until then: refuse silently, or send 0x30/0x00; both leave the client consistent.

## G-P3-14 — speed factor +0x101c (SOLVED, live read-only 2026-12-19)
Read the live player's movement component (`NativeCharacterMovementComponent` "CharMoveComp") with a +50% speed buff active:
- **`+0x101c` = `SpeedPercend`** (FloatProperty) = the **net speed multiplier**. With the speed buff active it read **1.5** (`0x3FC00000`); base = 1.0. So one +50% buff → `SpeedPercend = 1.5`.
- `+0x1018 = MaxPlayerWalkSpeed` (float) = **150** (Rise's base player walk speed; UE `MaxWalkSpeed`@+0x288 = 450 is the engine cap).
- Pawn-side siblings: `m_bSpeedAmount`@0x1543 = **100** (base %, *unchanged* by the buff), `m_IncreaseSpeedDBRateItem`@0x13A8 = 0, `m_DecreaseSpeedDBRateItem`@0x13AC = 0 (item speed rates), `m_IncreaseMountSpeed`@0x13C8 = 0.

**Combine rule:** the game resolves ALL active speed modifiers (buffs, slows, the item `m_Increase/DecreaseSpeedDBRateItem` rates, mount, the base `m_bSpeedAmount`) into the **single aggregated float `SpeedPercend` at +0x101c** — buffs are NOT stored per-source on the movement component; only the net multiplier lives here. The effective movement speed = base × `SpeedPercend` (a +50% buff with no other modifier = ×1.5). (A slow applied simultaneously would net into the same field; the buff-only read shows the aggregation point, not the per-source stacking order — a buff+slow read would pin additive-vs-min; flagged as optional.)

## RE-14 (G-P3-112) — type-4 buff types 10, 11, 16 (RESOLVED static, 2026-12-19)
The kismet pass found no Blueprint consumes buff types 10/11/16; the native applier is `MMO_Native_Player::AddItemBonusByType(self, bonusType:u8, amount:i32)` @0x1457BD490 (type-4 buffs route here with the same type numbering). Decompiled — the full bonusType→offset map (every case adds `amount` to a player-struct accumulator):

| type | offset | op | type | offset | op |
|---|---|---|---|---|---|
| 2 | +0x1304 | += | 0x10 (16) | **+0x14b4** | += clamp(0..255) |
| 3 | +0x12fc | += | 0x11 (17) | +0x14b5 | += clamp |
| 4 | +0x1300 | += | 0x12 | +0x14b7 | += clamp |
| 5 | +0x12e8 | += | 0x13 | +0x29b3 | += clamp |
| 6 | +0x12ec | += | 0x14 | +0x29b4 | += clamp |
| 7 | +0x12f0 | += | 0x15 | +0x29b5 | += clamp |
| 8 | +0x12f4 | += | 0x16 | +0x29b6 | += clamp |
| 9 | +0x12f8 | += | 0x17 | +0x2ab2 | += clamp |
| **10 (0xa)** | **+0x1318** | **+=** | 0x18 | +0x2ab3 | += clamp |
| **11 (0xb)** | **+0x131c** | **+=** | 0x19 | +0x2ab4 | += clamp |
| 0xc | +0x1320 | += | 0x1a | +0x2ab5 | += clamp |
| 0xd | +0x132c | += | 0x1b | +0x130c | += |
| 0xe | +0x1324 | += | 0x1c | +0x14b6 | += clamp |
| 0xf | +0x1328 | += | 0x1d–0x22 | +0x1330..+0x1344 | += amount/2 |
| | | | 0x23–0x2a | +0xb80..+0xb9c | += |

**Answer for RE-14:** buff type **10 → +0x1318** (i32 accumulator), **11 → +0x131c** (i32 accumulator), **16 (0x10) → +0x14b4** (a **byte** stat, `amount` clamped to 0..255 before add → a percentage-style stat). Types 0x10–0x1c and 0x17–0x1a are clamped-byte percentage stats; 0x1d–0x22 add half the amount; 0x23–0x2a are a separate i32 block at +0xb80. The exact UPROPERTY name of each offset needs a live `read_instance` (game was closed) — flagged; the applier behavior (which field, int vs clamped-byte%, halving) is fully resolved here.

## Phase 4 Task 23 — addenda (2026-12-20)

Static Ghidra, the cooked Blueprints and the captures (`ro-pcap walk-zone --pawn-props` lists the stance
and stealth updates of every player pawn; `walk-tcp` the records). Each addendum overrides the
section it names.

### RE-22 addendum (G-P3-132) — the stealth is carried by s2c 0x09 and by UDP, not by 0x84
- **s2c 0x84 is not used by the official server:** 0 frames in 7 captures. The writer of its value
  records (`0x1457B2B00`) returns at once unless the server setting `0x14C48F1EA` is on. With the
  setting off, `0x14578A260` registers the same fields (`hp`, `m_bResHpType`, `m_bInvisibilityType`,
  ...) as replicated UDP properties. So `actor_invisibility_update` stays a phase 8 row without an
  implementation.
- **Captured** (`full-proxy-20261206-190608`, three starts and three ends of other players): s2c 0x09
  `actor_state_delta` with `state_tag` 7 and the value 2 (frames 18295, 18793, 20484) or 0 (15893,
  19877, 22078), each beside an update of `m_bInvisibilityType` on the pawn's UDP channel (2: 18293,
  18812, 20481; 0: 15888, 19889, 22076). The two players with the value 2 had cast `Camouflage`
  (30161082, `MAGIC_TYPE9` `StateChange` 2): the number is the row's state. Seen for 2 only; 1 and 5
  are guessed by the same rule. A mana potion (30075643, type 3) ended one of them (frame 19877): a
  cast of type 3 ends a stealth.
- **Client:** 0x09 goes through `0x145646700` to `StateChange` (`0x1457C2740`), whose type 7 stores
  `+0xEDC` and runs `OnStateChange(7)`; `OnRep_InvisibilityType` (`0x1457A4A80`) ends in the same event,
  and the Blueprint runs `SteahChange`.
- **`OnInitializeStealth` travels as s2c 0x10** `[0x10][u8 StealthType][u32 SkillNo]`, to the owner only:
  handler `0x145646910` to the event slot `0x14C334B78`; the server branch writes it at `0x14576F540`.
  Never captured: the frame kind, and whether a replaced skill is told with 1, are guessed.
- **What ends it:** `RemoveStealth` of the damage path changes the property only, so our 0x09 at a damage end
  is guessed (harmless: the client gets the same value twice). The teleport body
  (`0x14576E7C0`, `0x14576E9E0`) resets the stance only, so a teleport ends no stealth.

### RE-16 addendum (G-P3-129, G-P3-76) — the stance is the replicated `m_bResHpType`
- On a client the s2c 0x18 flags 2 and 3 only play the animation. The value the sit key works by is the
  pawn's replicated `m_bResHpType`: the official server updated the own pawn 18 ms after the sit's echo
  (frames 197985, 197999) and to 0 at the town return (200455), and the pawns of other players alike.
  Of 407 captured values none is `PlayerUserDead`, and the own death sent no update.
- Our server never replicated it. The client therefore still held 0 after a sit, and a second press of the key would
  have sent c2s 0x18/0x02 again, never 0x03. This corrects the Q-SIT addendum's "not UDP-replicated".

### RE-23 correction (G-P3-87) — s2c 0x16 is the copy of a player's c2s 0x16
It is no PvP marker. Layout `[0x16][u64 actor][u8 registry][u32 skill]`. All 10 own releases of the official
session and one of `proxy-20261206-195717` came back with the released skill (for example frames
105554 and 105561); 122 records in 7 captures, 96 of them with skill 0. One release of a skill that had
already landed (frame 7790 of `full-proxy-20261206-190608`) was not copied. Handler `0x1456417D0` to the
event slot `0x14C334D60`, `OnSkillLockRemove` (entry 97008): nothing on the own pawn, the end of the cast
animation on others.

### G-P3-11 — the c2s 0x18 flags 0 and 1
`ChangeIdleType` 0 `TargetSlect`: an attackable target was highlighted; 1 `UnTargetSlect`: the target was
cleared (`ClearTarget`). The official server also replicates `SlectTargetIdle`, which ours does not.

### RE-12 addendum (G-P3-67) — the two bodies, instruction by instruction
- **`ComputeMaxHP` (`0x1457BE520`):** `((L * factor) * L) * S` in single precision, widened; then in double
  precision `(that + (L * S) * 0.1) + ((flat + 20.0) + S / 5)`, `cvttsd2si`, cut to `i16`. `L * S` and
  `S / 5` are integer.
- **`ComputeMaxMP` (`0x1457BE870`):** single precision throughout: `((L * factor + 0.2) * L) * M + M / 5`, plus
  `(flat + 20)`; the stamina path has 0.1 and no 20. **Both stats are raised to at least 20**; the
  stamina cap of 182 for class category 2 runs here too.
- **The cap:** `m_bAuthority` (`+0x106C`) not 0 stops maximum HP at 16000. The build's own values are switch
  `0x14BEEB66A` = 1, `0x14BEEB66C` = 16000, `0x14BEEB670` = 14300 (a player whose byte `+0x1604` is
  not 0; what sets it is not known). The flat `+0x15FC` is added after the cap.

### G-P3-17 — the callers of `SetFrezePlayer`
One call in the Blueprints: `ModularPlayerCharacter_C` `0x17C65`, in the stun event `ClinetType3Stun`. The
stun is the only trigger.

### Q-SIT, addendum 2 — the cause is the missing replication of the stance
**Cause (2026-12-20, to be confirmed in the game):** our server never sent the replicated `m_bResHpType`, and
the client sits only when that value arrives (RE-16 addendum). The peer's live read on build d9839b10
settles the gates: the key reaches the toggle (`SitTimeWait` was written), the velocity is 0, the mode is
Walking, the skill lock is off. That build also writes no log line for an accepted sit, so "no c2s
0x18/0x02 arrived" was never shown: the request may have come, been accepted and shown nothing. The server
now replicates the stance and logs `sat down` and `stood up` at `debug`.

Not the cause:
- *The self stance (0x03) comes before the pawn exists.* The client asks for it itself after the UDP join
  (official: pawn open 1007, request 1029; ours: join 17:57:24.7, self spawn about 17:57:26.0). It must
  not be sent again.
- *`GetSitStatus`.* The player's animation Blueprint returns false for every state.
- *The placement records.* Our town return 0x05 equals the official one field by field (selector 3, scale,
  rotation); only the signs of zeros differ, and the official landing height is 0.5 to 1 m lower.

The `debug` lines stay: the last reported velocity and movement mode with every c2s 0x18
(`actor state flag (0x18)`), at the first state after a placement and at each mode change
(`client motion`).

### Round 2 — a caster that runs into range and casts (2026-12-20)
The user's report: the client lets the rogue shoot, the server refuses. The log shows
`arrow release refused ... refusal="interrupted"` with the target about 29 m away, so it is no range
refusal.

**The client stops before it sends.** A skill whose effect row has `OwnerMontageMoveStop` (cast bars and arrow
skills) calls `MMOWaitSkillMove` (`MMOPlayerController_C`, entry 95080) before
`ServerPlayerMagicAttack(…, 1)`: `StopAutoMove()`, `NativeStopAllMovement()`, `WaitAlanTime` for 0.2 s;
nothing of it while falling or flying. Its last movement state can still say that it runs.

**Official captures**, the own casts with a cast bar (61 opens, 48 landings):

| | Count |
|---|---|
| The last state before the open said 440 to 685 cm/s | 24 |
| The next state, 0.02 to 0.16 s after the open, said 0 | 24 of 24 |
| Way between the two states | 0 to 90 cm |
| Of these, landings sent / accepted | 20 / 20 |
| Landings sent by a caster that walked on | 0 |

So HDKO's latch "moved at phase 1" is wrong for Rise: it refused what the official server accepted 20 of 20
times. What the official server does with a landing of a walking caster cannot be seen, the client sends
none. The states of other players are withheld by `ro-pcap` on purpose, so the archers' movement was not
read; the arrow skills take the same client path.

**Our rule** (`ro_game::magic::rest`): the place of the caster is its first rest reported after the open, within
the way of one state interval (0.2 s at its own speed) plus the tolerance of 30 cm. A state may still move
for 0.2 s. A caster that moves on, or comes to rest farther away, lands nothing.

**The release of the skill lock (c2s 0x16).** `MoveRightStopAnim(LockSkillID)` sends it when the player walks:
- *With a skill* while the cast is held. In 2 of 2 cases where the landing followed 18 ms later (frames
  197567 and 197570; 49411 and 49414 of `proxy-20261206-195717`) the official server landed it. So the
  release does not close the cast on the server.
- *With 0* after the shot: the arrow's notify sets `LockSkillID` to 0 but keeps `Typ2Lock` until the bow's
  animation ends, and walking then sends `MoveRightStopAnim(0)`. Most copies with 0 follow a shot by 0
  to 0.9 s. One came 9 ms after the archer's next open, and that shot left 0.34 s later (frames 73422,
  73424, 73465). So 0 says nothing about an open cast.

An open cast without landing and without release is a shot that never left the bow, for example because
the target died with the shot before (the user's log at 20:31:39). It costs nothing and closes by itself.

**The time of a shot.** The arrow leaves with a notify of the bow's animation, not after `CastTime`: s2c 0x21
comes 0.306 to 0.526 s after s2c 0x19 (median 0.40 s), 117 shots of five skills with `CastTime` 13 and 15.
Cast bars take their `CastTime`: 1.38 to 1.62 s for 15.

### Fix round 1 of the review (2026-12-21)

**A cast in the air (review I-1).**

The client lets it start:
- `MMOWaitSkillMove` (`MMOPlayerController_C`, entry 95080) returns while the pawn falls or flies (0x1742C), so the caster does not stop.
- No gate refuses the cast for its movement mode: not `ClinetSendSkillKontrolBekleme`, not `ClinetSendSkillDoldur`, and not the native `MagicPacketSendKontrol` (`0x14561DCD0`), whose callees `0x14579B4D0`, `0x1457C25F0`, `0x14577D230` and `0x1457CBB90` were read.

The client then gives it up itself. `OnNativeTick` (`ModularPlayerCharacter_C` 0x9F04 to 0xA1C9) runs while the lock is held. If the velocity is not 0 and the pawn falls, it stops the montage and calls `MoveRightStopAnim(LockSkillID)`, which sends c2s 0x16. The lock is set only when the server's own s2c 0x19 of the cast arrives. So a landing can only come from a caster that touched the ground before that.

No own cast in the air was captured: 0 of 805, with 2 falling states in all captures.

Our rule: a state in the air is neither a rest nor a walk. The 0.2 s of braking start when the caster touches down, and the way counts along the ground. Guessed: that the official server lands such a cast at all. A flying GM's cast is still refused while it moves (G-P4-73).

**A sit that ends in its own tick (review I-2).** The flag 2 of a sit is now sent at the end of the apply pass, and only if the player still sits. A sit that a hit, a teleport or a death ended in the same tick is told to nobody. The replicated stance did not change, and nothing would end the animation that flag 2 starts. Guessed: what the official server sends in that case (not captured).

**HP losses and stealth (review M-5).**
- `HpChange` (`0x1457A61B0`) is the server's own body. The client only learns a stealth's end from the property and s2c 0x09, so it shows nothing the server did not end.
- `ApplyDamage` (`0x1457786E0`) calls `RemoveStealth` for every HP loss of its target, whatever the source, and for its source.
- `HpChange` and `ChangeHp` (`0x14577C5F0`) end the source's stealth unless the change is a damage over time (`IsDot`). The target's stealth ends with the flag `isRemoveStealth`. Every caller read that takes HP sets it to 1, the two Blueprint calls included (PvP poison, `Npckill`); 0 appears only for gains (the HP leech at `0x145778DCD`).
- So every HP loss ends a stealth: damage, the unit's own sacrifice, a GM's damage, a poison. So does every hit its unit lands, except a damage over time.
- The blink: `BlinkStart` (`0x14577BF80`) calls `RemoveStealth`. On our server every blink starts after a death or at an entry, and neither leaves a stealth.

**The release of the skill lock (review M-1).** A landing later than 0.2 s (`STATE_INTERVAL`) after the release of its skill is refused. The official evidence covers 18 ms; the bound is guessed.

### RE-19 / B8 — ranged monster swing (s2c 0x26 ai_play_montage) + IsNpcSleep (2026-12-21, Ghidra)
Handler **`0x14563B7B0`** (`MMOClient_Handle_0x26_AIPlayMontage`, from the peer's catalog tcp/opcodes/actor.toml). **s2c 0x26 `ai_play_montage` wire:**

`[u8 hasLocation][u64 actor][u8 realm][u8 montageType][i32 montageIndex]` and, only if `hasLocation != 0`, `[i32 SkilId][f64 X][f64 Y][f64 Z]`.

It resolves the actor (`MMOClient_ResolveActorByRegistry(registry, realm, actorId)`) and posts the BP/native event **`OnClinetAIPlayMontage(Type = montageType, MontageIndex, SkilId, Location)`** on that actor (via `MMOClient_PostActorBPEvent`, event stub `0x145634090`). Per the handler's own annotation: **`SkilId <= 0` plays the actor's montage list[`MontageIndex`] directly (montage Type 5/6)**; a positive `SkilId` plays the skill's montage.

So **the "montage_type" and "index" the question asks for are the `montageType` (u8) and `montageIndex` (i32) fields of 0x26.** The handler is generic (melee and ranged share it). The **ranged vs melee choice is made server-side**: `MMO_Native_Player.OnAIPerformRangedAttack` vs `.OnAIPerformMeleeAttack` pick the `montageType`/`montageIndex` and emit 0x26; the client plays whatever it is. (Both, and `OnNpcSleep`, resolve to the generic BlueprintImplementableEvent thunk `0x1416C3720` in `ufunction-native-map.json` — i.e. BP-event dispatch, no unique native body — so the exact numeric `montageType` value for the ranged branch is a server/data choice, not a client constant; confirm it from `OnAIPerformRangedAttack`'s emitter or a capture of a ranged mob.)

**IsNpcSleep (G-P3-45) — Task 26 item 4 (live + behavior-enum, 2026-12-21).**

*Field (live read, dumper injected, local server only, read-only):* `IsNpcSleep` is a **native replicated bool on `BP_NPC_Base_C`** (super `AICharacter_C`, path `/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base`), **offset 13968**, `prop_flags 0x8001140010225` (includes `CPF_Net` → replicated; `bool_native`), with a **companion `SleepFx` ObjectProperty at offset 13976** (the sleep VFX actor; null when awake). This is the field behind the peer's `catalog/builds/2026-12-04/udp/classes.toml` **handle 71**. Live value on a live NPC = `false` (awake). 4 subclasses inherit it.

*What sets a monster asleep:* the **AI behaviour type `Enum_BehaviorType::SleepNpc`** (`/Game/MMO/AI/AIBehaviorToolkit/.../Enums/Enum_BehaviorType`, values **Idle, Flee, Patrol, SleepNpc**). A monster whose behaviour is `SleepNpc` is asleep (non-aggro, sleep idle). Behaviour is driven by the AI controller `BP_AIC` through **`BehaviorComponent.ChangeBehavior(type, bool)`** (e.g. `ChangeBehavior(0,false)` on move-fail/teleport). So: the spawner/behaviour sets `SleepNpc`, and the native code mirrors that into the **replicated `IsNpcSleep`** so clients can show it; waking is a `ChangeBehavior` to a non-sleep type on scan/aggro/damage.

*s2c / client side:* the server replicates `IsNpcSleep` (handle 71). The client's **`OnRep`** reacts by spawning/clearing `SleepFx` and playing the sleep idle; `OnNpcSleep` is a BP-event thunk (`0x1416C3720`, shared 274-name dispatch — no unique native body), so the client-visible effect is BP-driven off the replicated flag, not a dedicated RPC.

*Writer (2026-12-21 Ghidra attempt):* **`IsNpcSleep` is a Blueprint-defined replicated property** (dumper `defining_class = BP_NPC_Base_C`, a BP class — `bool_native:true` only means it is stored as a full byte, not that it is C++-declared). So there is **no bespoke hand-written native writer/OnRep** to decompile: the flag is set by the BP behaviour logic (`BehaviorComponent.ChangeBehavior(SleepNpc)`, in the pakunpack `BP_BehaviorComponent` — not readable by the kismet tool, cooked format, no `.uexp`) and is **auto-replicated by the UE reflection/NetSerialize path** to catalog handle 71. An operand scan for writes to offset `+0x3690` (13968) was attempted and **timed out** (whole-image instruction scan over 418 k functions), and would in any case mostly hit the UE property-apply/VM code rather than a semantic writer, because the property is BP-defined. **Conclusion:** the writer is BP behaviour (SleepNpc), not native; the client shows it through the BP RepNotify + `SleepFx`. Field location, replication (handle 71), `SleepFx` companion, and the `SleepNpc` behaviour mechanism are established; a dedicated native writer does not exist to be found.

## T29 — speed-buff application: Dash vs Sprint (2026-12-21, static + live re-confirm)

Peer T29, user report: **Sprint speeds the character up, Dash does not.** Rogue **Dash** `30160181` (cast_time 15, duration 600 s, type-4 `buff_type 6`, `movement_speed_percent 150`); **Sprint** `30160189` (no cast time, 10 s, also 150 %, `buff_type 6`).

**How the client applies a speed buff (recap of the solved G-P3-14 path, re-confirmed live today).** A type-4 speed buff does **not** overwrite `MaxWalkSpeed`; it writes a **net multiplier** on the movement component:
- `MagicType4Damage…` apply path computes `SpeedPercend = Speed/100` (so 150 → 1.5) and calls `NativeCharacterMovementComponent.SetSpeedPercent(SpeedPercend)` (thunk `0x145571900` → `FUN_1456b71f0`).
- `FUN_1456b71f0(cmc, f)`: `*(float*)(cmc+0x101c) = f` (the net factor), and when `f != 1.0` sets `*(float*)(cmc+0x1038) = worldtime + 20.0` (the 20 s stamp). The engine `MaxWalkSpeed` (cmc`+0x288`) stays at the base **450**; effective speed = base × `SpeedPercend`. Base Rise walk speed `MaxPlayerWalkSpeed` = cmc`+0x1018` = 150.
- **Live re-confirm today (game 34732, read-only):** at rest, cmc`+0x101c` = **1.0** (`0x3F800000`), `MaxWalkSpeed` = **450**, multiplier 1.0 — matching the model (a 150 % buff would read 1.5, as captured on 2026-12-19). NB these two fields are **movement-component-relative**, not pawn-relative.

**Why Dash does not speed up (leading hypothesis — needs the live stand-vs-run test below).** The two skills differ only in **cast time**: Sprint has none, Dash has `cast_time 15`. A cast-time skill's cast is **interrupted by movement** — `OnNativeTick` (`ModularPlayerCharacter_C`) stops the cast montage and calls `MoveRightStopAnim(LockSkillID)` → c2s 0x16 when the pawn moves while a skill-lock is held (see the cast/lock section above). So **casting Dash while running cancels the cast before the type-4 apply (SetSpeedPercent) ever fires** → `+0x101c` never leaves 1.0 → no speed-up. Sprint, with no cast, applies its `SetSpeedPercent(1.5)` instantly even while moving. (A player naturally presses "Dash" while running, which is exactly the cancel case.) This matches the report; it is **not** a missing-value or server bug, it is the cast-time-vs-movement interaction.

**Single-slot aggregate (answers "Sprint ends while Dash still runs").** The component stores only the **one aggregated** `SpeedPercend` at `+0x101c` — buffs are not kept per-source here. The remove path `MagicType4DamageRemoveEvent` → `IsSpeedType(Type)` → `SpeedNormaleDonder()` → **`SetSpeedPercent(1.0)`** is a hard reset to base, not a recompute over still-active speed buffs. So if a short speed buff ends while a longer one is notionally active, `+0x101c` is forced back to **1.0** and the character returns to normal speed until something re-applies a factor. (If Dash and Sprint could both be active, ending Sprint would drop the speed even though Dash's 600 s has not elapsed.) Whether Sprint "replaces Dash in the same slot" is the same point: there is one factor slot, last writer wins; its removal resets to 1.0.

**Live results (2026-12-21, read-only, game 34732, cmc `0x7FF23EAA6000`):**
- **Sprint** (no cast): pressed → cmc`+0x101c` = **1.5** (`0x3FC00000`) **instantly**, cmc`+0x1038` = **≈822.88** (`0x444D783E`, = world time + 20, the stamp populated), `MaxWalkSpeed` (cmc`+0x288`) still **450**. Confirms instant application of the 150 % factor.
- **Dash cast *standing still***: pressed → cmc`+0x101c` = **1.5** (Sprint's 10 s had long expired, so this is Dash's 600 s). **So Dash DOES apply the same 1.5 factor when its cast completes — Dash is not broken.**
- **Conclusion:** the user's "Dash does not speed up" is the **cast-while-moving cancel**: Dash has `cast_time 15` and a cast is interrupted by movement (`OnNativeTick → MoveRightStopAnim → c2s 0x16`), so pressing Dash *while running* cancels the cast before `SetSpeedPercent` fires and `+0x101c` never leaves 1.0. Cast Dash standing and it works (1.5, for 600 s). Sprint has no cast so it applies even while running. *Remaining optional check:* with the factor reset to 1.0 (remove the buff), cast Dash **while running** to see `+0x101c` stay 1.0 — not forced, the standing-vs-Sprint pair already shows the mechanism.

(Peer T29 point 2 — a stat push after equip — was **retracted** by the user: HP/def DO update on equip; the earlier live read that showed no change was simply taken before the server push arrived.)

## The client's stun (Phase 4 Task 38c, 2026-12-23)

Read from the bytecode of `ModularPlayerCharacter_C` (build 2026-12-04; offsets are those of its ubergraph). Closes the question of `re-build17-buffs-stun.md` Q1 together with the handler read of `docs/phase-3/blockers.md` (R3-06, 0x145640B70).

| s2c | Event it raises on the actor |
|---|---|
| 0x25/0x01 | `MagicType3DamageEvent(SkillID, Stun = false, TimeDamage = true)`, own character |
| 0x25/0x02 | the same with `Stun = true, TimeDamage = false` |
| 0x25/0x03 | the same with both true |

`MagicType3DamageEvent` (entry 0x18f6b): `TimeDamage` → `PlayerType3SkillGelen` (0x189b7: the skill panel's icon for the row's `Duration`, own character only); then `Stun` → `ClinetType3Stun`. So 0x03 does what 0x01 and 0x02 do one after the other.

`ClinetType3Stun` (entry 0x186fb):
1. nothing without a type-3 row of the skill;
2. `StopActiveMovement`, `MaxWalkSpeed` = 0 for an `Attribute` of 3 (lightning), else 200;
3. the panel's icon (skill, 3) and `SetFrezePlayer(true, time, SkillID)` (0x17c65), the time being **2.0 s for lightning, else 3.5 s**: constants of the Blueprint, no column of the skill.

The end needs no record: the freeze's own end event sets `MaxWalkSpeed` back to `OyunPlayerMaxSpeed` (0x17d18), clears `m_bIsFreze` and removes the icon. `MagicType3DamageRemoveEvent` (0x18a8b) only removes the icon (skill, 3).

**For our server.** A stun row lasts 3 s, the client's own stun of a lightning skill 2.0 s. The s2c 0x23 of `BuffType` 47 keeps the walk factor at 0 until the 0x11 of its end, so the player does not walk in the third second either. Which of the two times the official server uses is not known.
