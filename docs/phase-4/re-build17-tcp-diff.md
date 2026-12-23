# Build 2026-12-04 → 17.0.0 (patched) — zone-TCP record old/new diff
Cipher/nonce/framing are UNCHANGED (confirmed earlier). Decoded with the fixed catalog cipher from an old-build official capture (proxy-20261210, port 27000) vs the new-build merged official capture (2026-12-22). Names/ids redacted (K125).

## c2s 0x01 LoginRequest — UNCHANGED
- OLD: record len ~1238; body = [u8 0x01][1 byte][ "?key=value" text ].
- NEW: record len ~1243; identical.
- Field order BOTH: LoginType(=1), MyUserId, MyCharacterId, MyAccountName, SessionKey, MyHash(32), MySecondaryHash(36 GUID), MyClanId(=0), EosPuid(32), EosToken(JWT).
- PROOF: both decode to the same `?`-delimited key list in the same order; the only length delta is the EosToken text length (971 vs 975 chars = token content, not structure). ⇒ Our server needs NO change to accept/parse the c2s login on 17.0.0.

## s2c 0x01 LoginResult — +1 TRAILING BYTE
- OLD: record len **39** = [u8 op 0x01][u8 flag 0x01][u16le strlen=0x23=35][35-byte ASCII token].
- NEW: record len **40** = same, plus ONE trailing 0x00 byte after the 35-char token.
- PROOF: hex OLD ends `...<token35>` (39 bytes); NEW ends `...<token35> 00` (40 bytes). Structure otherwise identical (op, flag, u16 len=35, 35-char dashed token).
- ⇒ 17.0.0 server must APPEND a trailing null to the LoginResult body (len 40). This +1 byte is the likely reason a length-strict LoginResult parser (walk-tcp's logged_in) rejects the new build.

## own-spawn s2c 0x03 (sub 0x01) — header stable, clan field needs care
- BOTH start: [u8 0x03][u8 0x01][u8 unit_type=0x02][u16le namelen][name bytes]...
- OLD sample (char in a clan): after the name a value then [u16le clanlen][clan name] then flags.
- NEW sample (char with MyClanId 0): after the name `0xffffffff` markers, no clan-name string.
- The char-name field (u16 len + ASCII) is identical in both; the post-name region differs between the two samples, but one char had a clan and the other did not, so this is not yet a proven layout change — needs a same-clan-state pair. PENDING: confirm with a clan vs no-clan pair; same for 0x03 sub 0x06 (other-player spawn) and s2c 0x35/0x01 (zone), not yet diffed.

## Pending for the 17.0.0 report
- 0x03/0x06 (other-player spawn) and s2c 0x35/0x01 (zone name/number) old/new diff.
- The full NEW net-field index list per class needs the patched paks extracted (depends on whether the known AES key opens the 17.0.0 paks — not yet tested); the proven shift points are in tools/drop-tables/builds/2026-12-17.toml.

## Build-17.0.0 pak access + usmap coverage (files-only, 2026-12-22)
- **AES key: UNCHANGED / opens 17.0.0 paks = YES.** The known PAK AES-256 key mounts the patched client's Content\Paks via CUE4Parse (GAME_UE5_8); 188,218 files listed (Engine + all RiseOnline/Content/MMO assets). Key not reprinted (already hardcoded in tools/cue4parse-export).
- **New paks ship NO .usmap.** Full native replicated-field order needs a usmap generated from the 17.0.0 exe — to be done ONLY with the new client against our OWN local server, after the user's part 2, with the user's explicit go; never beside/on the official session.
- **2026-12-04 usmap reads the new assets cleanly = YES.** Exporting representative new DataTables of each kind (item Cospre, monster VFX + MonsterInfo, skill EventDefaultSkills, quest QuestAssetDB, level) through the old usmap: ok=613, errors=0. No row-struct mismatch surfaced. ⇒ old/new CONTENT comparison (items, monsters, skills, quests, level files) can start NOW, before the usmap dump.
- **Pending (Task A, net-field diff):** per-class ordered functions + replicated vars diff old vs new (ModularPlayerCharacter_C, MMOCharacter_C, BP_NPC_Base_C, NPC_C, MMOPlayerState_C, SocialSystemComponent_C, MerchantProxy_C, Pet_C, DropBox_C, gathering nodes) — CUE4Parse JSON export lists each class's exports in order, so it is doable from files; pins the proven +shift (2026-12-17.toml). Not yet run across all classes.

## Gathering DropTime (files, 2026-12-22)
- Per-node gathering time lives on the NODE ASSET as **DropTime** (DoubleProperty), not in DT_GatheringObjectInfo (rows there are only ID/Name/CraftingType/ObjectLevel) and not a plain field in DT_Tools_Gathering.
- NEW build Toplama_Domates_Lv1: **DropTime = 6.0** (ObjectDropID 3006; Duration/ExpirationTime/RentalTime = 0); other Toplama nodes 5.0. ≈ the 6.7 s model — NOT doubled by the patch.
- Observed ~13 s/turn ≈ 2x the 6.0 DropTime → a full gather turn is multiple drop stages and/or tool-swing animation + travel, not one DropTime. The 6→13 gap is loop structure, not a doubled base.
- Old exact value not comparable locally (old MineObjects not in zendecoded; 2026-12-04 paks not on this PC).
