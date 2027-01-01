# Guessed values of Phase 11 BATCH21-M (the guard towers)

Branch `phase-11/b21-towers` (2026-12-31). User report of 2026-12-31: in Death Valley the enemy nation's towers did
not shoot. What is known: the placed `AICharacter_ChildKule_C` actors of the levels (SSid 100000, `KuleNation`,
`TargetAlan`; 44 in Death Valley, 26 in Arden Valley, 37 in Sevenfold, 42 in Blood Valley); the official server sends a
tower as a monster entry named `Tower` (level 70, 1,000,000 HP, 2000 MP, the tower's nation: 26 entries of nation 1 in
the Death Valley recording D6A-V, `docs/phase-3/observation-offline.md` section 3); the client knows a tower as an
ordinary NPC body, destructible, protecting its nation (RE 4f415f05c, `docs/phase-11/re-p11-dv-guard-towers-batch21.md`
on phase-4-item), and `MMO_Native_Player.isGuardTower()` is true when the actor's `+0xF14` is 62 or 63 (RE 4e9aa6f18).
Everything else is ours and listed here (R-PROTO-10).

| Value | Where | Why this value | What settles it |
|---|---|---|---|
| The towers stand with their level from its start (after the first spawn delay), on their point, wherever their level group is served | `SpawnerClass::stands_with_its_level`, `npc::spawn` | the recording shows them in the world with no event running; the level places them | none needed |
| A tower takes the nearest player inside its area who is not of its nation, alive, visible, not a GM in GM mode, not blinking and attackable; never a player of its own nation | `ro_game::ai::tower`, `AiView::nearest_enemy_of` | RE 4f415f05c: it protects its own nation and hits the enemy nation in range | an official recording at an enemy tower |
| The area is `TargetAlan` (2360 to 4035 cm) read as a horizontal radius in cm | `ro_content::GuardTower`, `ai::tower` | the name (Turkish `alan` = area) and the `FindTarget` sphere of the actor; the monsters' scans are horizontal too | the tower's Blueprint or a recording at the edge of the area |
| A player on a side of an event's room (Blood Valley, Sevenfold, the castle war) is no tower's target | `AiView::nearest_enemy_of` | the teams of an event fight whatever their nation (`event::side`); the event decides | a recording of a tower inside an event |
| The attack is the basic swing with the tower's stat row (the monster hit of every swing), not the level's `MagicSkill1` 410000 | `ai::tower`, `instance::combat::apply_npc_attack` | 410000 is in no MAGIC table of the client, so the client could show no such cast; RE: no client tower skill asset exists | a recording of a tower's shot (its s2c record and damage) |
| The interval is the stat row's `attack_delay`, 1240 ms (rule r15) | content 1040, `ai::tower` | no tower attack is recorded; the rule every unrecorded monster takes | a recording of a tower's shots |
| The first swing comes at the think that takes the target (no stagger); the swing plays the template's montage (NPC 100000's two Oracle montages) | `ai::tower`, `apply_npc_attack` | nothing recorded; the monster swing's rules | a recording |
| A tower never moves, never wanders, never gives chase, and a strike does not change its choice | `ai::tower` | a building; the level gives it no movement | none needed |
| Damage, defence, hit, evade and resistances of NPC 100000: the rules of npc_stat.md section 7 at level 70 | content 1040 | never measured | a recording of a tower's hits and of hits on it |
| A tower gives no experience, gold or drop | content 1040 (`experience` 0, `money` 0, `item` −1) | the level's `LootExp`, `LootCoin` and `LootLoyalty` are 0 on every tower | a recording of a tower's destruction |
| A destroyed tower leaves its corpse 60 s (`OnDeathDisappearTime`) and does not come back until the instance starts again; the entry stores `RespawnTime` 20 s, unused | `level_spawner/seed.rs` (`Spawns::Tower`), content 1040, `npc::respawn::respawns` | the point has no slot (`is_map_npc` false) and the level's `ReSpawn` is false on every tower; the times are read as a placed pawn's (K390 (3)) | a recording of a tower's destruction and the time after it |
| A player of the tower's nation cannot attack it (and an area skill passes it over) | `combat::target::hostile` (`guards`) | it protects that nation; the client's own rule is not read | the client's target rule for a guard tower |
| The body's place is the level's point put on the ground as every spawned body's | `instance::npcs::spawn_placement` | the spawn path of every body; the level places some towers on buildings | a recording of a tower's position |
| A guard tower's `NpcType` is 62 (`isGuardTower()` accepts 62 and 63; which tower kind each is, is not known), sent in an `InitNpcClinet` written on the viewer's controller right after the body's open, unasked | content 1041, `ro_game::zone::udp_join::tower` | RE 924a958e6: `InitNpcClinet(NPC, NpcName, NpcType, SellingGrup, NpcLevel, NpcTitle, BoxDropType)` writes `NpcType` to `+0xF14`, which `isGuardTower()` reads (RE cbcca1b50); a spawned body's client never asks (`ServerGetNpcClinet` names placed NPCs) | a recording near an official tower: the kind and when the official server sends it |

## Open questions

1. **RE (peer), partly answered:** RE 924a958e6 pins the field: `InitNpcClinet.NpcType` (the third parameter) is
   written to `+0xF14`, which `isGuardTower()` reads (62 or 63). Still open: which of 62 and 63 an official tower takes
   (by nation, by kind?), whether the official server sends a spawned tower's `InitNpcClinet` unasked or the client
   asks for it, and what `isGuardTower()` drives on the client. The catalog note of `npc_family180_hostile`
   (`catalog/tcp/opcodes/login.toml`, 0x145797F29) is stale for build 3794 and not changed here.
2. **Answered (K420, user):** the monster entry prefers `content.npc_stat.name` where it is set; 100000's is `Tower`
   (content 1040), as the official entries say.
3. **RE (peer) or recording:** how does an official tower shoot: which record (s2c 0x19 with a skill id, 0x26
   montage, or a damage record only), which skill or damage, and at what interval? The level's `MagicSkill1` is 410000
   on every tower and no MAGIC table of the client has it.
