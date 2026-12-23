# Build 17.0.0 — live reflection globals + the premium clock (2026-12-23)

Source: UE5CEDumper attached live to the running build-17 client (pid 26868, `RiseOnline-Win64-Shipping.exe`, DLL build **3794**, UE **5.8** / version 508, module_base **0x140000000**, 187,397 objects, scan done). The native code addresses below are module-relative (base 0x140000000) and therefore STABLE across runs and **map 1:1 onto the Ghidra build-17 exe** (confirmed: each decompiles to a sensible body). The `0x7FE8…` UObject addresses are this session's heap allocations — **session-only, not stable** (re-resolve by name each run). This answers the peer's HIGH clock question and documents the globals the user asked for.

## Engine globals (stable, module-relative — from read_status)
| Global | Address | How found |
|---|---|---|
| GObjects | `0x14C31BBD0` | aob GOBJ_V13 @ scan `0x141569F7E`, adj 0 |
| GNames | `0x14C269880` | aob GNAM_IWB_1 @ scan `0x1414D7C90`, adj −8 |
| GEngine | `0x14C3A96A8` | aob GENG_X1 @ scan `0x14346B6A0` (pos 10); pattern `48 83 EC 2? 48 8B D1 48 8B 0D ?? ?? ?? ?? E8 …` |
| GWorld | `0x14C3A65B8` | aob GWLD_G42_3 @ scan `0x144332179` (pos 12); pattern `48 8B 40 30 48 85 C0 75 ?? 48 8B 05 …` |
| SparseDelegates | `0x14BFA0110` | aob SPARSE_X1 @ scan `0x1416BF2CA` |

Item layout: `unpacked57`, item_size 24, obj_offset 8, packed=false. pe_hash `30C4855313F42000`.

## Premium / server-time UFunctions (native code addr = Ghidra address)
Outer classes (session UObject addrs): time/premium helper lib `0x7FE8DDFC3B10`; premium-info manager `0x7FE8DDFB7720`; player-controller-ish `0x7FE8DDFC8FA0`; `0x7FE8DDFCC330`.

| UFunction | native code addr (Ghidra) | notes |
|---|---|---|
| GetDayToTimeDiff | `0x145577A30` | formats a day/H:M:S duration string from 5 components (takes the diff as input — does NOT read the clock itself) |
| GetCachedServerTime | `0x1455752B0` | **the clock** — see below |
| Client_UpdateServerTime | `0x1456320B0` | s2c exec thunk; unpacks the server time param → calls vtable `+0x1040` which stores it into the cached-time global |
| GetPremiumInfoEx | `0x145582100` | premium record lookup |
| GetPlayerPremium / GetPremiumInfo / Server_SwitchPremiumType / Client_SwitchPremiumResult / Client_PremiumStateChange | resolve native via read_function_code when needed | reflection present |

Other server-time UFunctions seen: GetCachedServerTime, Client_GetServerTime, OnGetServerTime, Server_GetServerTimes, OnServerTimeUpdated, FixServerTimeReSpawn.

## Clock globals (stable) + the answer to the peer's HIGH question
`GetCachedServerTime` (0x1455752B0) returns a **server-anchored** clock, not PC wall-clock:
- **`_DAT_14C65E518`** = cached server time (FDateTime ticks, 100 ns). Set from the server by `Client_UpdateServerTime` (s2c).
- **`_DAT_14C65E520`** = last local-monotonic sample.
- **`FUN_141470100`** = local MONOTONIC clock (FPlatformTime-style cycles → ticks), used ONLY to interpolate between server updates: `cached = (cached − lastMono) + nowMono; lastMono = nowMono`. Validity flag out = `(_DAT_14C65E518 > 0)`.
- Param: an int hour-offset added as `hours × 36000000000` ticks (36e9 = 1 hour in 100 ns ticks). Callers can shift the returned time by whole hours — **this is the only place a ±3 h could be injected**, so audit who passes a nonzero offset.

**Answer:** the client's premium/time comparisons run on **server time** (anchored to `Client_UpdateServerTime`, interpolated with a LOCAL MONOTONIC delta — never the PC's wall-clock / timezone). So the "TR players' premium expires ~3 h early because the client compares local time" risk does **not** originate in the client clock. A 3-hour skew can only appear if (a) the server sends the time in UTC+3 while premium end-times are stored/compared in UTC (or vice-versa) — a server/data consistency issue — or (b) a caller passes a nonzero hour-offset to GetCachedServerTime. `GetDayToTimeDiff` itself just formats a duration it is handed; it does not read a clock. Net: fix is server-side time-zone consistency, not a client-clock change.

Open (needs the premium-active comparison site): confirm the premium end-time is compared against GetCachedServerTime (expected) and in the same tick/zone basis; find any caller passing a nonzero hour-offset.

## MMO_Native_Player native address map (build-17, via live dumper → Ghidra)
The native player base class (this session UObject `0x7FE8DDFC4560`) declares the combat/skill/market native UFunctions. Native code addresses (stable, = Ghidra):
| UFunction | native code addr | status |
|---|---|---|
| ServerPazarKurNative | `0x1455B1FC0` | exec thunk reads (bool, array) → calls vtable `+0xBD8` (kontrol; 0 → error UNK_149ffcc28) then vtable `+0xBE0` (the actual stall set-up). **PazarType 1/2/3 routing lives in the +0xBD8/+0xBE0 vtable methods** — resolve those next. |
| ServerPazarKurNativeV2 | `0x1455B21C0` | second variant |
| ServerPazarKurNativeBluprint | (resolve via read_function_code) | BP-facing wrapper |
| ServerBuyPazarKurNative | (resolve) | buy-order set-up |
| MagicType3DamageEvent | (none — BP only) | code_addr empty → it is a Blueprint event implemented in ModularPlayerCharacter; the NATIVE side fires it by ProcessEvent from the s2c TCP dispatch. So the **stun opcode (0x23 vs 0x25/02 vs 0x25/03)** is in the TCP s2c opcode switch, NOT this UFunction — trace the dispatch that ProcessEvents "MagicType3DamageEvent". |

Method to resolve any build-17 native function: UE5CEDumper `read_search_objects <name>` → `read_function_code <UObject addr>` gives the native code addr (base 0x140000000) → Ghidra `decompile_function` at that addr. UObject (0x7FE8…) addrs are session-only; native code addrs are stable.

## B5 (partial) — critical multiplier by gear score (Ghidra static, 2026-12-23)
`getCriticalSkillMultiplierWithGearScore` (exec 0x1455C9BC0 → impl RO_CritMultByGearScore_BracketTable 0x1457D9D60) is a **gear-score → multiplier BRACKET table**, NOT a formula:
- Gated by enable flag `g_RO_CritGearScoreBracketTable` (byte 0x14C0B7602); if 0 → returns the default const (float at 0x148FF5818).
- Otherwise it walks **6 brackets**, each a `[min,max]` gear-score range with its own float multiplier, and returns the first bracket's multiplier whose range contains the input gear score (bracket globals at 0x14C0B7604..0x14C0B7644; min0 is at 0x14C6602AC). Out of all ranges → default const.
- The bracket bounds + multipliers live in those globals (populated at runtime from a DataTable); exact values need a live read of the globals or the source table. Structure = 6 gear-score tiers → crit-skill multiplier, with a master enable + default fallback.
This is the gear-score crit scaling referenced in B5 (crit chance/multiplier) and ties to the Phase-7 reward-bracket (SavedGearScore tiers). The per-skill slow/stun/pin CHANCE and the MAGIC_TYPE1 AddDamage/ComboDamage readers are separate native functions (next B5 steps).

## B5 crit bracket table — EXACT values (live global read, 2026-12-23)
`RO_CritMultByGearScore_BracketTable` globals read live (table enabled, flag @0x14C0B7602 = 1). Gear-score → crit-skill multiplier:
| Bracket | Gear score range | Multiplier |
|---|---|---|
| 0 | 0 – 3499 | 0.5 |
| 1 | 3500 – 3999 | 0.6 |
| 2 | 4000 – 4299 | 0.7 |
| 3 | 4300 – 4599 | 0.8 |
| 4 | 4600 – 4899 | 0.9 |
| 5 | 4900 – 100511 | 1.0 |
(min0 @0x14C6602AC = 0; trailing const float 5000.0 @0x14C0B764C; default const @0x148FF5818 for out-of-range.) So a player's crit-SKILL effect scales 0.5×→1.0× with gear score, full at 4900+. This is the gear-score tiering the Phase-7 reward bracket (SavedGearScore) also keys on.

Clock globals verified live (B1): g_RO_CachedServerTimeTicks @0x14C65E518 = 0x08DF6081984EF9A0 (a valid ~2026 FDateTime, 100 ns ticks — server time IS cached); g_RO_LastLocalMonoSample @0x14C65E520 trails it by ~6 ms (the monotonic interpolation delta). Confirms premium/time run on cached server time, not wall-clock.

## New native code addresses captured live (for static Ghidra follow-up)
| Function | native code addr | queue |
|---|---|---|
| GiftVerCpp | 0x14558D110 | B8 |
| Server_StatusChangePlayerEquipmentEnabled (equipment "locked", net 166) | 0x14564CA50 | B3/B7 |
| OnStatusChangePlayerEquipmentEnabled (client side, net 111) | (BP only, no native body) | B3 |
| Server_SwitchPremiumType | 0x14564CAE0 | premium |
| SkillCastFailedLog | (BP only) | B7 |
| ServerBuyPazarKurNative | 0x1455AF790 | B4 |

## More native code addresses captured live (final live sweep, 2026-12-23)
| Function | native code addr | queue |
|---|---|---|
| GetPlayerPremium (premium-active getter) | 0x14563B690 | B1/premium |
| ClientRecvGetPlayerInfoClinet (/playerinfo s2c receive, RE8-27) | 0x145563D60 | B7 |
RemainingRentalTime + CharacterAnimals.Level are struct FIELDS (offsets in the live dump/SDK-Ingame_17, not top-level objects) → read from those files, no live needed. Live-read phase complete: everything backlog-relevant that is a reflected UFunction (code addr) or a runtime global VALUE (crit table, clock) is captured. The rest — combat damage formula, slow/stun/pin chance, login/opcode bytes, most class-skill mechanics — is non-reflected native (Ghidra constant/xref) or server-side, so it does NOT need the live client.

## B1 CORRECTION — the premium-active check uses SYSTEM time, not the server-cached clock (2026-12-23)
My first B1 pass analysed GetCachedServerTime (server-anchored) and concluded "no client-clock bug". That was the WRONG function. The actual premium-active check is `RO_IsPremiumActive_SystemTimeVsEndSeconds` (0x1456F29E0, the worker behind GetPlayerPremium 0x14563B690). Decompiled:
- `premiumType = player[0xBA8]` (byte, out param2); `premiumEnd = player[0xBAC]` (int = Unix seconds since 1970); it builds the end FDateTime as `epoch1970 + premiumEnd*1e7` ticks.
- "now" = `RO_FDateTimeNow_FromSystemTime` (0x141468BB0) → `RO_PlatformTime_SystemTimeComponents` (0x1414EB6B0), which fills a Windows **SYSTEMTIME** (wYear..wMilliseconds) via a kernel32 time import and builds an FDateTime. This is the FPlatformTime::SystemTime / FDateTime shape — NOT GetCachedServerTime.
- Return = `nowSeconds(since 1970) < premiumEnd` → premium is active while now < end.
**So the premium clock is the PC's own clock, not the server time.** Whether that SYSTEMTIME is LOCAL (GetLocalTime) or UTC (GetSystemTime) is obfuscated by Themida at the call site (`call 0xbf866e0` resolves through a VM stub; not statically decidable, and Ghidra can't name the slot). UE's `FDateTime::Now()` = FPlatformTime::SystemTime = **GetLocalTime (LOCAL)**, and this code uses the Now/SystemTime shape rather than the Utc path — so **LOCAL time is the strong indication**.
**Consequence (the peer's exact concern): if it is GetLocalTime, a TR player (UTC+3) whose premiumEnd was stored as a UTC Unix timestamp sees premium expire ~3 hours EARLY.** This supersedes the earlier "no bug" note. To confirm the last bit: a live break-on-GetLocalTime (or a live read of the resolved IAT slot) while the client runs, or compare the client's displayed premium countdown against a known UTC end. GetCachedServerTime (server-anchored) is used elsewhere (e.g. respawn/world timers), but NOT for premium expiry.

## B8 GiftVer — client UFunction is parameter-marshalling + cleanup only (2026-12-23, static)
GiftVer (exec thunk 0x14558D110) is a client-receive UFunction. Decompiled statically (no live client needed — build-17-stable addr, 1:1 to the loaded exe). Body:
- Unpacks 5 RPC parameters from the FFrame via the UE exec glue (`func_0x1416ce310`/`func_0x1416ce2e0` = FFrame step-and-read): 2 scalars (`auStackX_20`, `auStackX_10`) + 3 variable-length payloads (built into TArrays via `FUN_1412dd400` allocator — element sizes 2/2/0x28, i.e. two UTF-16 string arrays + one 0x28-byte struct array).
- Calls impl `FUN_14566fce0(param_1, scalar, &structArr, &strArr2, &strArr1, scalar2)`, which is a **trivial cleanup wrapper**: `FUN_14551b950(*p,len)` then frees the 3 arrays (`FUN_1413559c0`). No server send, no state write.
**Conclusion:** the client GiftVer RPC just receives gift data (2 strings + a 0x28-byte struct array + 2 counters) and the native body only unpacks/frees it — the display/handling is in Blueprint (the bound BP event), and the authoritative gift logic is server-side. Nothing exploitable client-side. **B8 GiftVer = answered.**

## Retry status (2026-12-23) — B2 / B5-damage / B6 still need the live bridge or finished analysis
Re-attempted B2/B5/B6 per user request. Concretely verified, NOT a guess:
- **Live UE5CEDumper client is now CLOSED** (`read_games` → none). The UFunction-name→native-code-addr bridge that resolved the live-only addresses is unavailable.
- **Ghidra auto-analysis is STILL running** (`analyzing:true`, function_count 420528 and climbing). `search_strings` for the game's own protocol tokens (LOGIN/ConnectServer/version) returns only Windows API import names — the game's gameplay/protocol strings are **not yet indexed**, so the login-request writer (B2), the MAGIC_TYPE1 damage readers (B5-damage) and the class-skill natives (B6) cannot be located by string/xref yet.
- Old static anchors (e.g. FMMOClinetSocket::HandleLogin 0x14562E2F0 from the pre-17 build) are shifted and decompile to unrelated bodies in this exe.
**Unblock path:** either (a) reopen the live client for one more UFunction→addr resolution sweep, or (b) wait for Ghidra analysis to reach `analyzing:false` so string/xref search works. Until then B2/B5-damage/B6 stay open; everything else in the queue is done.

## Shim port offsets 16→17 (client-side local-server redirect, 2026-12-23)
Client-side redirect ported to build 17.0.0 (eos-shim v2.58, offsets_build17.h). Build-specific deltas, derived from SDK-Ingame_17.h + the live GEngine AOB (NOT guessed):
| Field | patch 16 | patch 17 | note |
|---|---|---|---|
| GEngine global slot RVA (off image_base) | 0xC1D8A88 | **0xC3A96A8** | CHANGED; live slot 0x14C3A96A8 |
| UEngine→GameInstance (Engine.GameInstance) | +0x13D8 (5080) | +0x13D8 | unchanged |
| MMOInstance_C.HostName | 0x56A0 (22176) | **0x5928 (22824)** | CHANGED +0x288 (login/API base) |
| MMOInstance_C.ServerAddress | (absent) | 0x5918 (22808) | NEW in 17, runtime-filled from /servers |
| MyGameInstance.SocialSocketUrl | 0x54C0 | 0x54C0 | unchanged |
| MyGameInstance.AuctionSocketUrl | 0x54D0 | 0x54D0 | unchanged |
| MyGameInstance.LuckyDrawServerSocketURL | 0x54E0 | 0x54E0 | unchanged (was LuckyDrawSocketURL) |
| MyGameInstance.ClansSocialURL | 0x54F0 | 0x54F0 | unchanged |
Only HostName (derived class) + GEngine slot moved; the 4 base-class socket URLs and the Engine→GameInstance walk are identical. HostName is read by MMOPlayerState_C.LoginReQuest/CallPHPScript (the login HTTP base). login_gate/eac Blueprint-bytecode patches remain patch-16 patterns (no-op-safe until re-derived live on our own server).
