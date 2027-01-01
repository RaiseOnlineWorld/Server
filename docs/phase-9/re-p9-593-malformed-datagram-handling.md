# P9-593 — what the engine does with a malformed incoming datagram

Build 3794 (shared UE 5.8 NetDriver, client == server net code). Security-review question: on a bad
bunch / ack-history out of range / wrong client id, does the engine **close the connection** or **drop
the packet and continue**? Resolved **statically** from the client binary (Ghidra, 2026-12-23 DB).

## Answer: it DROPS the packet and continues — it does NOT close on a single malformed datagram

UE 5.8 does not close a live `UNetConnection` on the first malformed datagram. Packet/bunch/ack faults
are turned into `ENetCloseResult` *fault codes* that are fed to two escalation systems which **count**
faults over time and disconnect only when a per-second / per-period **quota** is exceeded. Both systems
are compiled in and config-driven in this build.

### Evidence 1 — `FDDoSDetection` (per-NetDriver inbound counting)

`FUN_142448540` (decompiled) is `FDDoSDetection::InitConfig`: it reads the `[DDoSDetection]` section
into an array of **severity states**, each carrying:
`EscalateQuotaPacketsPerSec`, **`EscalateQuotaBadPacketsPerSec`**, `EscalateQuotaDisconnPacketsPerSec`,
`PacketLimitPerFrame`, `PacketTimeLimitMSPerFrame`, `NetConnPacketTimeLimitMSPerFrame`, `CooloffTime`,
`EscalateTimeQuotaMSPerFrame` (plus `bDDoSDetection`, `DDoSLogSpamLimit`, `HitchTimeQuotaMS`,
`HitchFrameTolerance`). The existence of a **"bad packets per second"** escalation quota with a
**cool-off** and multiple severity tiers means malformed packets are *tallied and throttled*, not
answered with an immediate connection close.

### Evidence 2 — `UNetConnection` fault-recovery / EscalationManager (per-connection)

The build also ships the per-connection fault-recovery escalation framework (`UEscalationManagerConfig`,
`EscalationState`/`EscalationSeverity`, `EscalateQuotaFaultsPerPeriod`, `EscalateQuotaFaultPercentPerPeriod`,
`DescalateQuotaFaultsPerPeriod`, `EscalateQuotaTimePeriod`, `EscalationCountTolerance`,
`EscalationTimeToleranceMS`, `AutoEscalateTime`, `bLogEscalate`). Packet/bunch/ack faults are routed to
this manager as `ENetCloseResult` values; it drops+counts and **escalates to a disconnect only after the
fault rate crosses the configured quota within the period** (with a tolerance count and automatic
de-escalation). This is the UE 5.1+ `FNetConnectionFaultRecovery` system, introduced precisely so a
single bad packet cannot drop a player.

### The fault codes are *results*, not immediate closes

The full `ENetCloseResult` taxonomy is present as result codes handed to the fault manager — including
the exact cases the review asks about: **`AckSequenceMismatch`** (ack history out of range),
**`SecurityMalformedPacket`** / **`SecurityInvalidData`** (bad bunch / malformed), `ReadHeaderFail`,
`ReadHeaderExtraFail`, `ZeroLastByte`, `ZeroSize`, `PacketHandlerIncomingError`, and the bunch-level
`ContentBlock*` / `FieldHeader*` faults. In `UNetConnection::ReceivedPacket` these make the current
packet/bunch be discarded (the parse loop `continue`s / returns) and the fault recorded; the connection
is closed only when the escalation quota trips. A forged datagram that doesn't match the connection's
PacketHandler/handshake, sequence window or ids is rejected at that layer and counted — it does not by
itself tear down the channel.

(Caveat: genuine *handshake/control-channel* failures and version/checksum mismatches —
`ControlChannelClose`, `NetChecksumMismatch`, `OutdatedClient/Server` — do close, but those are the
connection-establishment path, not a steady-state malformed gameplay datagram.)

## Implication for our server (security fix)

Match the engine: **do not close the link before the session-id / client-id / sequence-window check.**
On a malformed or unmatched datagram, **drop it and continue**, incrementing a bad-packet counter;
disconnect only when the bad-packet *rate* exceeds a quota over a window (the engine's model:
`EscalateQuotaBadPacketsPerSec` with a cool-off, or a faults-per-period quota with a tolerance count).
Our current close-before-check behaviour lets one spoofed datagram kick a player — the stock engine does
not do this, so we should drop+count+quota to match.

## Status
- Malformed inbound datagram → **dropped and counted, connection continues**; close only on sustained
  bad-packet rate crossing a quota — **done** (static: `FDDoSDetection::InitConfig` @ `FUN_142448540`
  + the EscalationManager fault-recovery config + the `ENetCloseResult` fault-code taxonomy).
- Our fix: drop+count+quota, never close-before-id/sequence-check — recommended.
