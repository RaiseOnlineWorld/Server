# Batch 1g — Data layer + Ayaz Ata NPC + quest list (C-5 / G-P5-23 / K342 / P9-365) (2026-12-25)

From the official 17.0.1 session (user opened Ayaz Ata ~18:26). walk-zone of session-1. No ids/names/IPs.

## Data layer — AWorldDataLayers IS replicated (C-5 / G-P5-23)
`WorldDataLayers` appears as a **static level actor** (NetGUID 39 on channel 49 early; NetGUID 37 on
channel 15 later), opened then closed with **reason Dormancy**. Archetype checksum `0xec2f5987`. It
carries **1 RepLayout block, payload 31 bits, first RepLayout handle {5}** — i.e. the active-data-layer
names (`RepEffectiveActiveDataLayerNames`). So in the World-Partition level the server **does open and
replicate `AWorldDataLayers` with the active layer** (the DorionNewYear layer) via handle 5, then marks
the actor Dormant. Answer to C-5/G-P5-23: **yes, AWorldDataLayers is sent, carrying the effective active
data-layer names (handle 5), 31-bit payload.**

## P9-365 — if the server never opens WorldDataLayers
The active-data-layer set reaches the client only through this `AWorldDataLayers` replication (handle 5).
So if the server never opened it, the client's World-Partition data layers would stay at their default
(the layer-gated content — e.g. the DorionNewYear decorations/NPCs behind the data layer — would not
activate). The actor is opened once, replicates handle 5, then goes Dormant; the client depends on that
one open for the active-layer list. (Exact failure mode — default vs. nothing shown — is a client-side
behavior that a live test or client RE would confirm; the capture shows the normal path: opened →
handle 5 → Dormant.)

## Ayaz Ata NPC + quest list (K342)
The NPC interaction is the normal target/NPC path, not a socket event:
- c2s **`ServerGetNpcClinet`** (10× session-1 / 37× drop-session) → s2c **`InitNpcClinet`** (the NPC's
  data incl. its offered quests). Placed NPCs open as `NPC_C` static actors (fields Controller, hp, MaxHp,
  NpcNation, SpawnSSid, …).
- quest accept: c2s **`AcceptQuest` / `ServerGiveQuest` / `GetServerQuest`** → s2c **`ClinetGiveQuest`
  (Index : int32)** / **`ClinetNewAcceptQuest`(NewQuestDurum : struct QuestStatusCPP[168 B])** /
  **`UpdateAcceptedCompletedQuests`(AcceptedQuests[], CompletedQuests[])**.
- The specific **New Year quest ids (161-170)** were NOT captured on-wire: the user opened Ayaz Ata and
  saw the list, but `ClinetGiveQuest` / `ClinetNewAcceptQuest` = 0 in this capture (no quest was given/
  accepted). The quest id, when one is accepted, is `ClinetGiveQuest.Index` (int32) / inside
  `QuestStatusCPP`. K342's 161-170 switch is confirmable from a capture where Ayaz Ata actually gives a
  quest, or from the quest DataTable (DT_QuestAssetDB, which gained HolyWeapons/New-Year rows — see
  re-datatable-17.0.1-vs-17.0.0.md).

## Net
Data layer + quests ride UE RPCs / replicated actors on the zone stream (not socket.io). Data layer
answered; the quest-list mechanism mapped; the exact 161-170 ids need a give/accept capture or the DT.
