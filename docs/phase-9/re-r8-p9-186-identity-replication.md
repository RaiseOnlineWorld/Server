# R8 / P9-186 — are name/nation/race/class changes replicated to observers? (2026-12-25)

**Question:** are a player's name / nation / race / class changes replicated to observers?
**Answer: the *initial* values all reach observers via the 0x03 FullCharStruct spawn;
for live *changes*, only nation has an observer multicast (`NationChangeTest`). Name change
is owner-only (`Client_CharacterNameChangeResult`); name/race/class otherwise refresh on the
next spawn, not via a live observer multicast.** No player data (structure only).

## Initial values → observers via 0x03 FullCharStruct (ActorSpawn)

When a player becomes relevant to an observer, the observer's client builds the actor from
the **s2c 0x03 FullCharStruct** (`MMOClient_Read0x03FullCharStruct`), which carries the
"full record of the own character (HP/MP, nation, class, level, race, GM authority,
appearance, equipment…)" (catalog `tcp/opcodes/actor.toml`):

| identity | wire | writes to |
|---|---|---|
| name | actor display name (UE string) | character name |
| nation | `enum Nation` | `m_bNation` → +0x1297 |
| class | `enum EPlayerClass` | `PlayerClass` → +0x1296 |
| race | `enum ClassRace` | `m_bRace` → +0xFFA |

So an observer always gets the current name/nation/race/class the moment the actor spawns /
re-enters relevancy.

## Live change propagation to observers

- **Nation** — **replicated**: `ModularPlayerCharacter_C.NationChangeTest` is a
  **NetMulticast** (flags 0xC004040). A nation change is broadcast to every observer live
  (the name carries a "Test" suffix but it is the nation-change multicast on the player).
- **Name** — **owner-only, no observer multicast**: the name-change result is
  `SocialSystemComponent_C.Client_CharacterNameChangeResult` (**NetClient**, to the
  changer only; codes: 0 done, 1 length, 3 name in use, …). The engine
  `PlayerController.ServerChangeName` exists but **no client Blueprint calls it**. There is
  no `*NameChanged` NetMulticast — so existing observers do **not** get a live name update;
  they see the new name the next time the actor spawns for them (relog / re-relevancy).
- **Race / class** — **no change-multicast**: no `Change/Update Race|Class` RPC or
  multicast exists on the player. Race/class changes (reincarnation-type) are rare and
  propagate to observers through a fresh 0x03 FullCharStruct spawn, not a live multicast.

## Conclusion

Observers are correct at spawn for all four (0x03 FullCharStruct). Of the four, only a
**nation** change is pushed to already-present observers live (`NationChangeTest`
multicast). A **name** change reaches only the owner (`Client_CharacterNameChangeResult`);
name/race/class otherwise become visible to others on the next spawn. So Phase 6/8 should
drive observer refresh of name/race/class off a re-spawn, and nation off the multicast.

**Method:** catalog `tcp/opcodes/actor.toml` (0x03 FullCharStruct identity fields) +
`udp/rpcs` (NationChangeTest multicast, Client_CharacterNameChangeResult, ServerChangeName).
No player data, no addresses (image offsets only), no keys.
