# R-06 + R-07 — Channels (numbering, port, change flow, zoneChannelInfo)

Evidence: static (Ghidra on RiseOnline-Win64-Shipping, pe_hash CF4180501397F000;
BP dumps in poc `data/raw/bps/`), pcap (poc `tests/pcap-golden/frames.jsonl`,
single-channel Dorion-1 session), and the poc emulator's prior RE
(`server/components/zone-tcp-server.js`, `docs/network-architecture.md`). Live
client was up but used only where noted. No session keys / no other-player data.

## R-07 — Channel numbering + 0x35 (VERIFIED)
- **Channel n of a zone = a distinct wire ZONE NUMBER**, and the 0x35 zone card
  carries the name "`<Zone> n`". Mapping (poc, derived from the client's 0x35
  field table, Ghidra writes DAT_14BEEB42C): **Dorion 1..5 → 7000..7004**,
  **Lunaskar 1..2 → 2000..2001**. So **Dorion channel 2 = zone number 7001**.
  (poc `zone-tcp-server.js:388-404`.) status: **verified** (matches R-07's guess).
- 0x35 ZONE_INFO handler = `MMOClient_Handle_0x35_ZoneInfo @0x1456422A0`; it
  copies the fields (incl. the zone-name string + the service URLs) into the
  client. pcap 0x35 (frames 9, 100, 1448, plen 198) decodes to zone name
  **"Dorion 1"** → the captured session is channel 1. status: **verified**
  (name on the wire), **observed** (only channel 1 captured — no "Dorion 2" frame
  exists in our captures).
- **Port model (R-07 "7001/27001"):** the zone NUMBER is the zone identity; the
  client reaches the instance via the login `/servers` reply `KanalIP`/`KanalPort`
  and the zone TCP cipher stream runs at **KanalPort + 20000** (poc
  zone-tcp-port-transform; our capture: KanalPort 6000 → TCP 26000). Rise's own
  data (`zone_definition` zone number == ZonePort; event-spawn-model "Dorion 7" =
  7006) implies **each channel has its own zone number AND its own port pair**
  (TCP = zone number, UDP = zone number + 20000, i.e. Dorion ch2 = 7001 / 27001).
  status: **observed for ch1 / guessed for the per-channel split** — our single
  capture can't show a second channel's port; see "Live reads" below.

## R-06 — Channel list + change flow
- **`zoneChannelInfo` is a REPLICATED property with a RepNotify** (strings
  `zoneChannelInfo` @149d77338/@149f3f028, `OnRep_zoneChannelInfo`
  @149e318f0/@149e32420). It lives on `SocialGameState_C` (catalog
  `social_game_state_c.toml:575`). So the server pushes the channel list to the
  client over the **UDP netconn** (GameState replication), and the channel UI
  rebuilds in `OnRep_zoneChannelInfo`. status: **verified** (replicated + RepNotify
  exist); the struct's FIELD layout is not yet read — **live gap**.
- **Change gating**: `bCanChangeChannelState` @149a2f4b8 — a flag the client
  checks before allowing a channel switch (out-of-combat / cooldown gate).
  status: **observed** (string); exact conditions **guessed**.
- **Change action**: `ServerChangeChannel` @149dd3278 + `EDoTeleportType::Channel`
  @149ded098 + `ZoneKanalID` @149dfbe58 (the target channel id, a
  `BeaconTeleportUser` field — `cat/udp/structs.toml`). The flow (from these
  symbols + spec:524 + poc `network-architecture.md:200-238`): client picks a
  channel from `zoneChannelInfo` → a c2s request → World moves the player to
  channel n (teleport type **Channel**) → old instance final-save → a
  `BeaconTeleportUser{ ZoneKanalID, ZoneAdress, ZonePort, TeleportHash, ... }` →
  **reconnect to the new zone TCP with 0x01 LoginType 2** → new 0x35 "Dorion n".
  status: **observed (symbol-level) + guessed (ordering)** — NO channel-change is
  present in any capture (our 4 captured teleports are gate/zone changes, not
  channel changes).
- **The exact c2s request RPC is unconfirmed.** Candidates:
  `SocialSystemComponent_C.Server_JoinChannelID` (`cat/udp/rpcs/social_system_component_c.toml:2952`)
  vs a `ServerChangeChannel` path vs a TCP 0x05/03 with `EDoTeleportType::Channel`.
  The channel is ultimately carried as `ZoneKanalID` in the teleport struct. The
  UI "current channel" widgets (`channelsSystem/channelBtn`, `currentChannel`) are
  the **chat** channel (EChatChannel), not the zone channel — do not confuse them.
  status: **guessed** — pick-RPC + reply need a live read.

## Open points → questions (need a live read; the user's client is up)
1. `Server_JoinChannelID` vs `ServerChangeChannel`: which c2s RPC/opcode does the
   client actually send on a channel pick, and what is the server's reply? (BP/
   native trace of the channel-select button → the RPC; or UE5CEDumper on
   SocialSystemComponent_C.)
2. `zoneChannelInfo` struct fields (the per-channel row: KanalID, name, user
   count/MaxUser, IP/port, flags) — live read of `SocialGameState_C.zoneChannelInfo`.
3. Is Dorion channel 2 served on port **7001 / 27001** (zone-number = port), or
   one shared port with the channel bound in the token? Needs either a
   multi-channel `/servers` reply or a live `ZoneNetWork.KanalID`/endpoint read.
4. `bCanChangeChannelState` conditions (combat? cooldown?) and the NMT_Welcome
   level sent for channel n.

## For the Rust server (actionable now)
- Number channels as **zone + (n−1)** and name the 0x35 "`<Zone> n`"; Dorion ch1=7000
  … ch5=7004 (verified). Bind one TCP+UDP listener per channel at zone_number /
  zone_number+20000 until Q (port model) is settled (matches Rise's data).
- Replicate `SocialGameState_C.zoneChannelInfo` (GameState) so the client's
  channel list + `OnRep_zoneChannelInfo` populate; gate the switch on
  `bCanChangeChannelState`.
- Treat a channel change as a teleport with `EDoTeleportType::Channel` →
  `BeaconTeleportUser.ZoneKanalID` = target channel → reconnect 0x01 LoginType 2
  (same handoff as a zone change, R-05), just to a different channel's endpoint.
