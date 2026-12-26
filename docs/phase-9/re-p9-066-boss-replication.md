# P9-066 — boss bReplicateMovement + the boss multicasts (2026-12-25)

T13. What drives boss replication: `bReplicateMovement` and the NetMulticast RPCs. Resolved from the 17.0.0
catalog class-net-field-tables (`udp/rpcs/npc_c.toml`, `modular_player_character_c.toml`) + SDK. No player data.

## Movement is the custom TCP protocol, not `bReplicateMovement`
`bReplicateMovement` is the engine `AActor` bitfield at offset 0x58 (SDK) — the switch for UE's built-in
`FRepMovement` replication. In this MMO **NPC/boss movement does not ride it**: position is the authoritative
**custom TCP move opcode (0x30)** and facing is the **`PlayerMultiSetRotation`** NetMulticast — so the engine's
`FRepMovement` path is not the source of truth for monster/boss motion. Live CDO read (build 3794,
2026-12-25) confirms **`Default__BP_NPC_Base_C.bReplicateMovement = false`** (with `bReplicates = true`,
`bReplicateUsingRegisteredSubObjectList = false`) — so UE movement replication is off by default and it
is not what moves a boss on other clients; a server that drives NPCs over the TCP move opcode +
the rotation multicast reproduces the official behaviour without relying on UE movement replication.

## The boss/NPC NetMulticast RPCs (NPC_C)
Bosses broadcast their actions as **NetMulticast** RPCs (one send → every nearby client), from `NPC_C`:
- **Abilities / area skills:** `AIFlyAtack`, `MultiCastAgreeAlanSkill`, `MultiCastAlanEmiter`,
  `MultiCastAlanNiagra`, `MultiCastAgreModePlayAnim` (aggro anim).
- **Generic fx:** `Multi_PlayMontage`, `Multi_PlaySound`, `PlayerMultiSetRotation` (facing).
- **Lifecycle:** `DeathNotify`, `MulticastAgreeReSpawmEmit`, `MulticastAgreeReSpawmNiagara` (respawn fx),
  `MulticatCommandModeStop`, `MulticatNewGmMode`.
- **Level/helper/misc:** `ChangePlayerLevelMulticast`/`ChangePlayerLvlMultiCast`, `ChangePlayerHelper`,
  `sendPlayerDeathMatchInitPacket`, `bpf__MultiCast__pf`.
(`ModularPlayerCharacter_C` has the player-side siblings: `Multi_PlayMontage`/`Multi_PlaySound`, `DeathNotify`,
`LootNotificationMultiCast`, the `MultiCastHide*`/`HelmetHidingEquip_Multicast` cosmetic hides, `MultiCastAHPazar`
/`MultiCastPazarPreview` stall, `MultiCastWeponDisable`, `MultiChangeLocamatif`.)

⇒ **P9-066 answered:** boss replication = custom-TCP movement (0x30) + `PlayerMultiSetRotation` for facing, with
all abilities/anims/fx/death/respawn as the `NPC_C` NetMulticast RPCs above; UE `bReplicateMovement`/`FRepMovement`
is not the gameplay path for monster motion.

---
Row: P9-066 — bosses don't use UE bReplicateMovement for gameplay motion (custom TCP 0x30 move + PlayerMultiSet
Rotation multicast); boss actions = NPC_C NetMulticast RPCs (AIFlyAtack, MultiCastAgreeAlanSkill, MultiCastAlan
Emiter/Niagra, Multi_PlayMontage/Sound, DeathNotify, MulticastAgreeReSpawm*, etc.). Evidence: catalog npc_c.toml
/ modular_player_character_c.toml class-net-field-tables + SDK bReplicateMovement@0x58. Game data only; no player
data, no network addresses, no keys.
