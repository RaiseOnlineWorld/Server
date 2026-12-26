# Batch 1a — Daily sign-in reward RPC (official 17.0.1) (2026-12-25)

From the official 17.0.1 session (capture official-20261225-180854, decoded with the p5-1701 ro-pcap +
the raw-param dumper) and the Ingame_1701 dump signatures. All on SocialSystemComponent_C over the zone
UDP (UE net), NOT socket.io. No ids/names/IPs here.

## RPCs
- **c2s `Server_GetDailySignInRewardItem(RewardID : int32)`** — the client claims a reward; `RewardID`
  is the reward/day id it claims. (c2s; not in the s2c-only capture — shape from the dump.)
- **c2s `Server_GetDailySignInRewardData()`** — fetches the sign-in board (seen in the session RPC
  inventory).
- **s2c `Client_GetDailySignInRewardItemResult(ResultCode : enum u8)`** — the claim result. ResultCode
  is a 1-byte EnumProperty.

## Observed
One `Client_GetDailySignInRewardItemResult` captured in the session (the user took the daily gift
successfully → the success ResultCode). Raw field = 17 bits (the bunch FieldNetIndex header + the 8-bit
enum; the p5-1701 catalog decodes it cleanly — 0 "parameters not decoded"). The ResultCode enum type is
not named in the Ingame_1701 SDK dump; the single observed value is the success path. The RewardID of the
specific reward claimed is carried only in the c2s request (not recoverable from an s2c capture).

## Net
Daily sign-in is a UE RPC pair on SocialSystemComponent_C over the zone stream (confirming it is NOT a
socket.io/TLS path). The reward item itself then arrives via the normal inventory writeback
(ClientReceiveLoot / inventory update), not inside the result RPC.
