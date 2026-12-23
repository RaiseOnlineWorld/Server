# Hand-over — build-17.0.0 RE batches + part-2 recording (2026-12-22)

Continuity note so a fresh session can resume the peer's (rizeonline-a5) build-17 work. Nothing here is lost if this session ends.

## Method (string-scan for new-build socket events / keys / labels)
Bytecode disassembly of 17.0.0 is blocked (kismet needs legacy .uasset+.uexp; retoc CANNOT convert the 17.0.0 IoStore container; CUE4Parse save gives a COMBINED .uasset with no .uexp). BUT a **string-scan of the CUE4Parse-saved combined .uasset recovers the Socket.IO event names, JSON keys and labels** — this is the working method (proved on clan bank).

Steps:
1. Save the target classes (combined .uasset) from the NEW paks:
   `cd C:/riseonlinepoc/tools/cue4parse-export` then
   `./bin/Release/net10.0/cue4parse-export.exe save '<regex over virtual paths>' <outdir>`
   (The tool has `list`, `export` (JSON reflection: FunctionFlags/CPF_Net/parent, NO bytecode), and the `save` mode I added (raw combined .uasset). Hardcoded AES key + GAME_UE5_8; reads C:\Program Files\RiseOnlineUE5\Game\RiseOnline\Content\Paks.)
2. String-scan each saved .uasset: regex `[ -~]{3,56}`, pick kebab-case socket events (drop `-hover/-press/-icon/-bg/-btn/-default/-img` noise) + keys (bank/deposit/withdraw/symbol/nation/premium/collection/_id/amount/balance/CB_/CBL/Rise Cash...).
3. Write one table per class to docs/phase-6 or phase-4. No player names/addresses/keys (K125).

Search any asset fast: `grep -i <name> C:/riseonlinepoc/exports/build17-filelist.txt` (188,218 paths).

## Batch order (string scans)
1. DONE — clan windows (phase-6/re-clan.md "Batch 1"): clan-bank/clan-symbol/nation-change; Clan Bank vs Warehouse separate; per-class keys.
2. NEXT — market: MerchantProxy, Pazar (SellingPazar/BuyingPazar), Auction/AH windows. + redo WBP_CollectionRaceMain with a collection-specific filter (CollectionRacePlus set). ALSO (sdd/ahead/p6-t17-report.md Q1/Q2, files only): the hired merchant MerchantProxy_C (SpawnSSid 8032) — its actor id (IRep handle), hp/MaxHp, and name-plate field (same walk-zone/channel approach used for Pet_C; the replicated-prop values need the handle map).
3. KarakterDialogMenu/KarakterMenusuUI, PlayerInfo, Inspect.
4. Bingo, Xmas/Xmass, Santa, Snowman, Quest widgets.
5. Upgrade/Anvil windows, MineObjects (gathering).
Peer wants "event + key strings, one table per class, on phase-4/re", ClanBank-style.

## Logged question lists (files-only, phase-4/re; most under C:\rizeonline\.superpowers\sdd\2026-12-19-phase-4-item\ or sdd\ahead\)
- task-38b-warrior-rogue.md (16: AddDamage/ComboDamage read site + flat-before/after-halving, Sprint/Rush vs Dash, slow/stun chance, crit BuffType 177/178, blind BuffType 20, Slide end, Range 10 multi-arrow).
- task-38b-mage-priest.md (11: slow/stun chance column, MAGIC_TYPE1.AddDamage flat/percent).
- task-38b-monsters-buffs.md (10: what starts ClinetType3Stun + 0x23 stun byte, wait-column units, RangeAgree/DeBuffAgreeMode).
- task-38b-items.md (11).
- task-shop-items-report.md §7: Export Character Scroll (item 810412000 → window/CreateNftCharter/PlayerID+ProtectionPassword/import side); Exile Island (BP_JailEscape_C location/ClickDistance/dialog type 31).
- ahead/p6-main-report.md §0.7 (7 clan; Clan Premium=Clan Shop/clan Rise Cash + bank=Storage already answered).
- ahead/p7-main-report.md §12 (5 events), p7-t24-t26-report.md (4 bonus/titles), p7-misc-report.md §8 (death match).
- ahead/p8-main-report.md (phase-8 by task), docs/data/official-schema-check.md §5 (9; clan bank first 4 ~ covered by batch 1).
- ahead/p5-t12b-t16-t18-report.md (dialog31/SkillTransfer, UpdateRandomPosition units, FidTxtArray case, GetOppositeQuestedSkillBySkillNum), p6-t15-t16a-report.md (7 market/stall), gathering DropTime (DONE: tomato 6.0, not doubled).
- Clan chat handshake/identity (generateToken field), Narun Tower x3, bReplicateMovement default, NPC_C multicasts, QuestAreaRegion spline, m_bDisableExpGain quest-exp, WebShop HASH cut/length.
- NATIVE (needs Ghidra / exe, deferred): MMOPlayerController net 111 (s2c, Client_StartSurrenderVote/SurrenderVoteComplete cand.) + 166 (c2s, Server_StartSurrenderVote/SwitchPremiumType cand.) — pin via new type-list part 2; MMO_Native_Player::ServerPazarKurNativeBluprint PazarType 1/2/3 routing (ServerPazarKurNative 0x1455630B0 / V2 0x1455632B0 / ServerBuyPazarKurNative) + AuctionHouse_Remove_Items_Client routing.

## Part-2 recording duty (whichever session is ALIVE when the user starts part 2)
Start a DETACHED dumpcap (NOT under the Claude harness, so memory pressure can't kill it) BEFORE the user logs in, so login + nonce + all channel opens are captured. The exact command line — the capture NIC and the official server's network range — is kept OUT of the repo at `C:\rizeonline-private\recording-command.txt`; the filter MUST include UDP port 7000 (the zone number) plus the other game ports, output to a C:\riseonlinepoc\captures\official-drop-part2.pcapng ring.
Default route = the Wi-Fi adapter (its GUID is in that private file); watch it doesn't move to Wi-Fi 2. Loot/pet/exp/death are UDP 7000; movement/HP/cast/spawn are TCP 27000. Decode with ro-pcap walk-zone + tools/drop-tables/{drop_tables,zone_tcp,zone_udp}.py (build 2026-12-17 table). Continuity: if a capture is interrupted, mergecap the files (the nonce is only in the first). Tell the user to mark monster name+level + premium/bonus at each change. When done, stop ONLY your own dumpcap by task id (never `taskkill /im dumpcap` — other captures may be running).

## State (2026-12-22)
- Drop capture part 1: C:\riseonlinepoc\captures\official-drop-all-20261222_* ; per-monster table docs/phase-4/re-official-drop-table-20261222.md ; premium that run +500% exp/+80% gold/+20% item drop.
- pakunpack DELETED (126 GB free). zendecoded KEPT (old build; retoc can't remake). exports\pakunpack-OLD-filelist-2026-12-04.txt (old 132k list) + exports\build17-filelist.txt (new 188k list) + exports\build17-net\build17-net-classes.jsonl (net reflection incl NPC_C).
- AES key opens 17.0.0 paks (unchanged). 2026-12-04 usmap reads new assets clean (613/0). Client left official-clean (real EOS DLL + clean hosts); local-server setup restore NOT done (peer: local server uses the user's own old-build copy).
- Memory: build17-and-official-drop-capture.md.

## Added questions (2026-12-23, peer)
- HIGH (Ghidra/old exe when back): which clock do HasActivePremium (0x14568C440) + GetDayToTimeDiff use — PC LOCAL time or server time (Client_UpdateServerTime)? Official end times dated UTC+3 vs server real UTC → if client compares LOCAL time, TR players' end times expire ~3h early. Smaller: does client pass ClinetSendWebShop text to ue.interface.withdrawStatus; behaviour when RemainingRentalTime passed; what is CharacterAnimals.Level.
- build-17-layer (phase-4/build-17-report.md, 3 Qs): end bytes of s2c 0x03/0x06 and s2c 0x35/0x01; package export (ReadScriptData/string-scan) of MyCharacter_C, AICharacter_C, ChatArea_Base_C.
- Batch 5 remaining: Upgrade/Anvil windows + MineObjects (gathering). Batches 2-4 done (market, KarakterMenusuUI, Bingo/Quest) — see phase-6/re-market.md, phase-6/re-clan.md, phase-7/re-events.md.
