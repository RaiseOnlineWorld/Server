# E4 — how the client learns a Deathmatch room's single class (partial)

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet + property export of
`EventRoom_DM`, SDK header, catalog net-field table. No client. **Status: partial** — one
hypothesis eliminated, the carrier RPC + equipment table identified; the exact field decode needs
a capture or Ghidra.

## Question (WP-C)

How does the official client learn a Deathmatch room's single class — the s2c `0x35` death-match
fields, a replicated `EventRoom_DM` property, or the DeathMatch menu greying out other families?

## Findings

### Hypothesis (b) "replicated `EventRoom_DM` property" — ELIMINATED

`EventRoom_DM_C` (`MMO/Blueprints/EventActor/EventRoom_DM`) is the generic event-room template
(same shape as `EventRoom_Bp_COM`): `StartEvent`, `OnPointChange`/`ClientOnScoreChanged`,
`GetLeaderBoardArray`, `GetTeam`, `InitializeEventRewards`, timers, `loadlevel`, plus
`OnAllowDeathMatchAttack`. Its CDO and kismet carry **no class / family / one_class / allowed-class
property** (property export and a kismet name-scan both come back empty). So the single-class
restriction is **not** a replicated `EventRoom_DM` field.

### The carrier RPC — `sendPlayerDeathMatchInitPacket` (on `MMO_Native_Player`)

The catalog net-field table (`class-net-field-tables.json`) has a **verified** RPC
`sendPlayerDeathMatchInitPacket` defined on `MMO_Native_Player` (appears in the net caches of
`ModularPlayerCharacter_C` index 136 and `NPC_C`). This per-player init packet is the DM setup
delivered to the client when it enters/registers for a DM room — the natural carrier of the room's
class rule. There is also `sendDeathMatchReset` (`PlayerControllerNative`). **The packet's fields
are not decoded offline** (the catalog has only the net-cache index, not the body), so whether
`sendPlayerDeathMatchInitPacket` carries the single-class value, and in which field, needs a live
capture of a DM room or a Ghidra decode of the native writer — not statically pinnable now.

### Supporting data — `DeathMatchEventEquipmentTable`

SDK `DeathMatchEventEquipmentTable : TableRowBase` has `WarriorGroup` / `RogueGroup` / `MageGroup`
/ `PriestGroup`, each a `DeathMatchEventEquipmentGroup { ProteanEquipmentGroup[],
LunaskarEquipmentGroup[] }`. So DM hands each class a fixed per-nation loadout (keyed by the four
classes). This confirms DM is class-aware client-side, but it is the *equipment* table, not the
room's single-class selector.

### Hypothesis (c) "menu greys other families" — not confirmed

No DM character/class-select widget with class buttons gated by a value was found (the only
`DeathMatchmenuSizeBox` sits in a respawn/recovery widget, not a class picker). Cannot confirm
menu-greying from static data.

## Answer (partial)

- **Not** a replicated `EventRoom_DM` property (eliminated).
- The DM room setup reaches the client via the **`sendPlayerDeathMatchInitPacket` RPC**
  (`MMO_Native_Player`); this is the most likely place the single-class value is delivered, with a
  per-class/per-nation loadout from `DeathMatchEventEquipmentTable`.
- **Open:** the exact field that names the room's single class — confirm by decoding
  `sendPlayerDeathMatchInitPacket` (Ghidra native writer once analysis completes, or a capture of a
  live Deathmatch room). The `0x35` zone-info hypothesis stays possible but unconfirmed; this RPC is
  the stronger lead.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
