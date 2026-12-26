# Official 17.0.1 zone-capture decode — milestone + findings (2026-12-25)

Raw dumpcap capture of an official 17.0.1 session (real EOS, no proxy). The socket.io/HTTP paths are
TLS and stay opaque; the **zone streams decode** with the peer's `tools/ro-pcap` (NOT the old ChaCha20
`decode_zone_pcap.py` — the zone cipher is the XOR key-table cipher in `ro-net-tcp`). Zone TCP on the
official server port (26000 here), zone UDP (the UE net stream) on 6000. No IPs, player/char ids, names
or keys are recorded here (the raw walk output has them; it is kept local only).

## Decode works
- `ro-pcap walk-tcp`: zone TCP opcodes decrypt cleanly (s2c 0x02 movement dominant, 0x03 actor_spawn,
  0x19 cast, 0x14, 0x20, 0x23, 0x27 write_log, 0x35 zone; c2s 0x79 login, 0x02, 0x19). (walk-tcp reports
  "no zone login after the nonce frame", so TCP is opcode-count-only, not field-decoded, for this
  capture — the cipher itself is correct; the login-classification is the gap.)
- `ro-pcap walk-zone` (UDP UE net): full field decode for the notable RPCs; the rest are inventoried.

## Zone numbers (SetZoneName)
- **Death Valley 1 → ZoneNumber 6000**, isEventZone false.
- **Dorion 1 → ZoneNumber 7000**, isEventZone false.

## SocialGameState_C at login
`CurrentChannelSpesificRules.ChannelId = 1`, `IsRowEnable = true` (the channel's ROW flag on; relevant
to the data-layer / row-enable rows). Plus the King-system and title handles (handle list decoded with
the build-layer handles, 0 bits left).

## TeleportUserSucces (town return / zone move) — field shape + P9-150
Decoded field shape: `ZoneID, ZonePort, ZoneKanalID, TeleportError (FString), TeleportGuid (string),
ZoneAdress, ZoneNamePacket`. The observed **town return to Dorion** decoded as `ZoneID 7000 ZonePort
7000 ZoneKanalID 1 TeleportError "" ZoneNamePacket "L_Dorion"` — i.e. **TeleportError empty = the return
was ACCEPTED, no reason 2/3 refusal**. Per the user, no monster hit had landed before the return; this
supports the in-combat return window being tied to **damage taken**, not to the player's own attack
(P9-150). A refusal case (hit taken, then return) was not captured as a refusal here.

## RPC inventory — every timeline feature rides the zone stream (confirms the UE-RPC routing)
The official session carried these on the zone UDP (SocialSystemComponent_C / ModularPlayerCharacter_C /
MMOPlayerState_C), confirming they are UE RPCs, not socket.io:
- Fishing: `Server_PossesObject` (c2s), `Client_ObjectEventLogMessage` (the refusals), `Client_PossesFishMessage` (the catch FText), `SendClinetUpdateCollectionRacePlusFish`.
- Daily sign-in: `Server_GetDailySignInRewardItem` (c2s) → `Client_GetDailySignInRewardItemResult` (s2c).
- Crafting: `Server_CraftingStart` (c2s, many), `Client_CraftingProcessStatusChange`, `Client_CraftSytemXp`, `Client_CraftExchangeResult`, `Client_ExchangeItemRunResult`.
- Market (pazar) buy result: `ClinetPazarSatinAlNativeFailed` / `ClinetPazarSatinAlNativeSuccesItem` — so the **bought item's arrival rides the zone stream** even when the auction request is socket.io/TLS.
- Lucky draw: `GetLuckyDrawDetails`. Bingo: `Client_GetBingoTicketData`.
- Death/exp: `ClinetDeatNotice`, `ChangeExpClinet`. Teleport: `TeleportUserSucces`.

## Field-decode gap (not a cipher problem)
`walk-zone` fully decodes SetZoneName, TeleportUserSucces, SocialGameState_C props, ClinetGetStatus
(helper), and channel opens. Many SocialSystemComponent_C RPCs — `Client_PossesFishMessage` (the FText
byte), the craft results, the daily-sign-in reward, `ClinetDeatNotice` — print **"parameters not
decoded"** because ro-pcap's catalog lacks their param layouts for this build. So the field-level values
(the FText history byte, reward ids, craft result) need the catalog layouts extended (ro-pcap side) or a
raw-bunch decode. The frames are captured and decode-ready once the layouts exist.

## Method
`dumpcap` raw capture → `ro-pcap walk-zone` / `walk-tcp` on a local snapshot. Decoded findings only;
official addresses, GUIDs, and player/character ids stay out of the repo (R-SEC / K125).
