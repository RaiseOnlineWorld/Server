# `content.npc_swing_skill` — the skill an ordinary monster lands instead of the hit of a swing

Mapping: [`../mapping/npc_swing_skill.toml`](../mapping/npc_swing_skill.toml). Evidence and rules: [`docs/phase-4/monster-skills.md`](../../phase-4/monster-skills.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 4, Task 38c |
| Table status | guessed |
| Approval | approved 2026-12-22 (K243 (1), `_approvals.md`); migration content 0131; the proposals switched on by K280, content 0178 |
| Extractor | none |
| Rows | 46, all on (3 since 0131, 43 since 0178, K280) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official session 2026-12-12 | s2c 0x26, 0x14, 0x25/0x01 of `phase3-official-20261212-173003` | the skills of Mountain Harpie, Cunning Harpie and Lizardman, and the share of the swings | observed |
| `content.magic`, `magic_type_3` | client tables | the general rows (Curse, Bash, Strike, Stun) and the rows named after a monster | verified |
| `npc_stat.magic_1` to `magic_3` | Rise's server table | three skill columns, never seen filled; they hold no chance, so this table is used | - |

HDKO (K40): its monsters roll 20 for a skill; the same number fits the session.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `npc_id` | — | integer | the monster (`content.npc_template.npc_id`) | — | — | no | guessed |
| `magic_id` | — | integer | the skill (`content.magic.magic_id`) | — | — | no | guessed |
| `chance_percent` | — | smallint | how many of 100 swings land the skill instead of a hit; the skills of one monster share the swings (at most 100 together, else the boot stops) | percent | — | no | guessed |
| `is_enabled` | — | boolean | false: a proposal, not loaded (none since K280) | — | — | no | guessed |
| `row_status` | — | text | verified, observed or guessed | — | — | no | guessed |
| `row_basis` | — | text | the evidence | — | — | no | guessed |

### 2a. Guessed columns

All: no source holds such a table. The two harpies' skills are observed, their 20 percent is read from 46 of 237 and 4 of 25 swings.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_swing_skill_pkey` | `(npc_id, magic_id)` | one chance per skill |
| Foreign key | none | — | both tables are filled by the import, after the migrations; a row without its monster or skill does nothing |

## 4. Rows

On, 20 percent each (Haddar, Hagard):

- Mountain Harpie 70002 `Curse I` 29979225: observed, 46 of 237 swings (the statistics tool counts 46 of 224).
- Cunning Harpie 70003 `Curse II` 29979224: the skill is observed, the chance is guessed from 4 of 25 swings.
- Lizardman 70020 `Seer` 29951106 (level 61): 240 at once, 9 % of the HP. Two swings at another player ended in it; the chance is guessed. Switched on by the user (K241 (3)).

On since K280 (content 0178, the user, 2026-12-23), each `guessed` and unmeasured; their `row_basis` starts with "switched on by the user unmeasured (K280)". The former proposals, 20 percent each. The effect is against every resistance 80; a harpy's or an undead's curse ends when the monster dies:

| Monster | Zone | Level | Skill | Effect on a player of the level | Why |
|---|---|---|---|---|---|
| Oracle 40047 | Lunaskar, Protean | 56 | `Oracle` 29951108 | 240 at once (10 % of the HP) | the skill of its own name |
| Oracle 60019 | not served | - | `Oracle` 29951108 | 240 at once | the skill of its own name |
| Soothsayer 40059 | Lunaskar, Protean | 62 | `Soothsayer` 29951107 | 240 at once (9 % of the HP) | the skill of its own name |
| Soothsayer 60020 | Death Valley | 64 | `Soothsayer` 29951107 | 240 at once (8 % of the HP) | the skill of its own name |
| Black Mummy 60009 | Death Valley | 69 | `Black Mummy` 29979229 | 503 at once (16 % of the HP) | the skill of its own name |
| Black Mummy 70006 | Haddar, Hagard | 64 | `Black Mummy` 29979229 | 503 at once (18 % of the HP) | the skill of its own name |
| Stinger 70015 | Haddar, Hagard | 65 | `Stinger` 29951105 | 240 at once (8 % of the HP) | the skill of its own name |
| Giant Hornet 40019 | Lunaskar, Protean | 39 | `Giant Hornet` 29951158 | 120 at once (8 % of the HP) | the skill of its own name |
| Harpy 40056 | Lunaskar, Protean | 61 | `Curse I` 29979225 | 11 every 2 s for 200 s | a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind |
| Scavenging Harpy 40058 | Lunaskar, Protean | 61 | `Curse I` 29979225 | 11 every 2 s for 200 s | a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind |
| Ravenous Harpy 40060 | Lunaskar, Protean | 61 | `Curse I` 29979225 | 11 every 2 s for 200 s | a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind |
| Scavenging Harpy 60012 | Death Valley | 65 | `Curse I` 29979225 | 11 every 2 s for 200 s | a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind |
| Ravenous Harpy 60013 | Death Valley | 65 | `Curse I` 29979225 | 11 every 2 s for 200 s | a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind |
| Crimson Harpie 70004 | Haddar, Hagard | 64 | `Curse I` 29979225 | 11 every 2 s for 200 s | a harpy: Mountain Harpie lands Curse I (observed), players name every harpy kind |
| Harpy Queen 40061 | Protean | 63 | `Curse II` 29979224 | 23 every 2 s for 200 s | the strongest harpies: Curse II as Cunning Harpie (observed) |
| Wingrend 70005 | Haddar, Hagard | 64 | `Curse II` 29979224 | 23 every 2 s for 200 s | the strongest harpies: Curse II as Cunning Harpie (observed) |
| Overseer 70007 | Haddar, Hagard | 66 | `Curse II` 29979224 | 23 every 2 s for 200 s | undead: a curse by level; one player names the Undead King beside the harpies |
| Diviner 60010 | Death Valley | 69 | `Curse II` 29979224 | 23 every 2 s for 200 s | undead: a curse by level; one player names the Undead King beside the harpies |
| Undead King 60016 | Death Valley | 71 | `Curse III` 29979223 | 35 every 2 s for 200 s | undead: a curse by level; one player names the Undead King beside the harpies |
| Undead King 70010 | Haddar, Hagard | 64 | `Curse III` 29979223 | 35 every 2 s for 200 s | undead: a curse by level; one player names the Undead King beside the harpies |
| Deathlord 60017 | Death Valley | 72 | `Curse III` 29979223 | 35 every 2 s for 200 s | undead: a curse by level; one player names the Undead King beside the harpies |
| Lord of the Undead 70025 | Haddar, Hagard | 77 | `Curse IV` 29979222 | 47 every 2 s for 200 s | undead: a curse by level; one player names the Undead King beside the harpies |
| Poisonous Scorpion 40005 | Lunaskar, Protean | 31 | `Sting` 29979644 | 42 at once (4 % of the HP), 7 every 2 s for 20 s | poisonous by name: a poison by level |
| Pit Scorpion 40006 | Lunaskar, Protean | 31 | `Sting` 29979644 | 42 at once (4 % of the HP), 7 every 2 s for 20 s | poisonous by name: a poison by level |
| Red Scorpion 40010 | Lunaskar, Protean | 31 | `Sting` 29979644 | 42 at once (4 % of the HP), 7 every 2 s for 20 s | poisonous by name: a poison by level |
| Poisonous Skeleton 40032 | Lunaskar, Protean | 46 | `Curse V` 29979218 | 48 every 2 s for 10 s | poisonous by name: a poison by level |
| Snake Queen 40050 | Lunaskar, Protean | 55 | `Curse V` 29979218 | 48 every 2 s for 10 s | poisonous by name: a poison by level |
| Venom Golem 70011 | Haddar, Hagard | 65 | `Curse VI` 29979217 | 96 every 2 s for 10 s | poisonous by name: a poison by level |
| Cyclops 40048 | Lunaskar, Protean | 54 | `Bash I` 29979213 | 480 at once (21 % of the HP) | a giant or golem: a heavy blow by level |
| Dread Cyclops 40049 | Lunaskar, Protean | 54 | `Bash I` 29979213 | 480 at once (21 % of the HP) | a giant or golem: a heavy blow by level |
| Fat Ogre 40053 | Lunaskar, Protean | 59 | `Bash I` 29979213 | 480 at once (19 % of the HP) | a giant or golem: a heavy blow by level |
| Cyclops 60006 | Death Valley | 65 | `Bash II` 29979212 | 719 at once (24 % of the HP) | a giant or golem: a heavy blow by level |
| Dread Cyclops 60007 | Death Valley | 65 | `Bash II` 29979212 | 719 at once (24 % of the HP) | a giant or golem: a heavy blow by level |
| Runic Golem 70019 | Haddar, Hagard | 69 | `Bash II` 29979212 | 719 at once (22 % of the HP) | a giant or golem: a heavy blow by level |
| Ogre 70021 | Haddar, Hagard | 70 | `Bash II` 29979212 | 719 at once (22 % of the HP) | a giant or golem: a heavy blow by level |
| Troll Chieftain 40004 | Lunaskar, Protean | 29 | `Strike I` 29979316 | 72 at once (7 % of the HP) | a fighter: a strong stroke by level |
| Goblin Warrior 40017 | Lunaskar, Protean | 37 | `Strike II` 29979315 | 84 at once (6 % of the HP) | a fighter: a strong stroke by level |
| Barbarian Orc 40030 | Lunaskar, Protean | 42 | `Strike III` 29979314 | 96 at once (6 % of the HP) | a fighter: a strong stroke by level |
| Axe Brute 40042 | Lunaskar, Protean | 53 | `Strike IV` 29979610 | 480 at once (22 % of the HP) | a fighter: a strong stroke by level |
| Giant Troll 40044 | Lunaskar, Protean | 53 | `Strike IV` 29979610 | 480 at once (22 % of the HP) | a fighter: a strong stroke by level |
| Beastman Mage 40041 | Lunaskar, Protean | 50 | `Stun III` 29979300 | 240 at once (12 % of the HP) | a caster of the lightning kind, or a soul: Stun has the shape of the Oracle row |
| Soul 60025 | Death Valley | 64 | `Stun III` 29979300 | 240 at once (8 % of the HP) | a caster of the lightning kind, or a soul: Stun has the shape of the Oracle row |
| Soul 70034 | Haddar, Hagard | 64 | `Stun III` 29979300 | 240 at once (8 % of the HP) | a caster of the lightning kind, or a soul: Stun has the shape of the Oracle row |

Not proposed: Curse VII (959 at once and 479 every 2 s for 10 s kills a player of level 70), Curse VIII and IX and Stun II and IV (their effect on the mana is not fully built), Bash III and IV (959 and 1,918 at once).

## 5. Open questions

| # | Question | Who |
|---|---|---|
| 1 | Whether each of the 43 rows switched on by K280 is the monster's real skill and share | an official session (Phase 9 P9-249) |
| 2 | Which skill the other monsters have | an official session with 50 swings of each |
