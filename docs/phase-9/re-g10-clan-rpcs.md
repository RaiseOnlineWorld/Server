# G10 — clan RPCs (2026-12-27)

From the bulk bp-dump; plus the clan socket shouts already in [[re-k384-1-chat-itemshare-clan-shout-iteminfo]].

## Resolved
- **`MMOPlayerState_C.OnClinetClanInvite`** (BlueprintEvent, s2c): `NameLeader`(str) = the inviting leader's
  name, `NameClan`(str) = the clan's name. → the client's clan-invite popup is fed (leader name, clan name);
  no ids on the wire, just the two display names.

## Routed
- `Client_ClanNameChangeResult` (result codes), `Client_UpdateClanNoticeError` (`errCode` values),
  `ClinetGuiInviteUI` (params): native-base / clan-socket reflected records → **live reflection** (client up)
  for the `Client_*` RPC param enums; the result/error code *values* enumerate from the native handler
  (Ghidra) or a capture that exercises each path (**recording** for the full value set).
- Clan socket `character-shortcuts` (the keys) and `shout-item` / `shout-monster`
  (`shout_type`/`room_type`/`proc_idx`): Socket.IO proxy records. `shout-iteminfo` is fully decoded in
  [[re-k384-1-chat-itemshare-clan-shout-iteminfo]] (shout_type∈{2,4,5}, room_type=5, proc_idx=1); the distinct
  `shout-item`/`shout-monster` events + `character-shortcuts` keys: grep the `clan-*.jsonl` proxy records
  (same method) — routed.
