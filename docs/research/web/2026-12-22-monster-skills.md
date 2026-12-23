# Monster skills and skill behaviour: web research (K224)

Read on 2026-12-22, live version 17.0.0. Follows [re-monster-skills.md](../../phase-4/re-monster-skills.md), whose open list is the question here. Evidence, not a decision.

Certainty: **OFFICIAL** = patch note, or a forum post of the official team. **PLAYER** = one player's word. **CLIENT** = our own snapshot of build 2026-12-04, found while checking the web results; it belongs to reverse engineering, not to the web, and the RE peer should confirm it.

`PN x.y.z` = official patch note, `F <id>` = thread in the official forum; addresses at the end.

## Result in short

1. **The web names effects, almost never numbers.** Of the 15 names behind the 25 ranged casters, 9 have some published statement about their attack (six of them only as "harpy type"), 6 have none.
2. **The numbers are in our own data.** `MAGIC` holds rows named after monsters, with damage, radius and cooldown, and `MonsterInfoDb.agreeHpTurns` (our `content.npc_agree_mode`, 589 rows) says which monster uses which of them and at which HP share. `re-monster-skills.md` says there is no monster skill id anywhere; that holds for the ranged montages, not for these two tables. See section 2.
3. **Harpies put a curse on the player** (damage over time). Three player posts and one official post fit a cast in our own official capture.

## 1. What the web says, by zone

### Open zones: Lunaskar, Protean, Death Valley, Dorion

| Monster | What it does | Range, cooldown, HP share | Source | Certainty |
|---|---|---|---|---|
| Harpy kinds (the thread speaks of "harpy type" monsters) | Both physical and magic damage: a spell is magic damage, a plain hit is physical | not named | F 15733, 2 Nov 2022, staff answer | OFFICIAL |
| Harpy kinds | From time to time a curse: the HP bar changes colour and damage follows over time. The icon looks like fire, the text says curse | not named | F 11981, 18 Jun 2022; F 15733, 29 Oct 2022 | PLAYER, two people |
| Harpy kinds | Curse resistance lowers that damage. One player's example is 25 a tick without and 15 with a resistance skill, "numbers made up"; another tested and saw no difference | - | F 13495, 2 Aug 2022 | PLAYER, CONTRADICTED |
| Harpy | A hit of 431 on a level 58 character with 1,039 HP | - | F 9201, May 2022 | PLAYER, old balance |
| Undead King | Named beside the harpies as a monster with curse damage | not named | F 11981, 18 Jun 2022 | PLAYER |
| Oracle | Physical, not lightning as it looks; another player says physical plus element | not named | F 7586, 2 and 3 Mar 2024 | PLAYER, CONTRADICTED |
| Black Mummy | It has a skill with an icon of its own ("Fixed the icons of Black Mummy skill"); the effect is not described | not named | PN 4.0.0, 23 Dec 2022 | OFFICIAL |
| Burning Treant | Two hits in one swing, 450 each on a level 61 warrior, every 1.5 to 2 seconds | melee | F 9209, 11 May 2022 | PLAYER |
| Flame Rock, Burning Treant | Up to three hits a second after an update | melee | F 12183, 22 Jun 2022 | PLAYER |
| Tyrant, Graveguard | Physical damage only | melee | F 7586, 3 Mar 2024 | PLAYER |
| Dorion monsters | nothing published about a skill | - | - | NOT FOUND |

### Haddar and Hagard, open-world bosses

| Monster | What it does | Source | Certainty |
|---|---|---|---|
| Spider Queen | Stuns; otherwise easy | F 9643, 17 May 2022 | PLAYER |
| Centaur Chieftain | A strong skill: keep moving around it and run when it casts | F 9643 | PLAYER |
| Overlord | Hard; "fought from right under it" | F 9643 | PLAYER |
| Frosthorn, Gor'Khan | Area damage. A visual warning shows 3 seconds before | PN 6.0.0, 1 Jun 2023 | OFFICIAL |
| Frosthorn, Gor'Khan | Below 30 % of each health stage 5 Frost Fist or Fire Fist appear, 10 in the last stage | PN 4.2.0; F 16733, 31 Jan 2023 | OFFICIAL |
| Thalgor | Heavy attacks on areas marked during the fight; calls other bosses as it loses health | PN 13.0.0, 18 Jun 2026 | OFFICIAL, no numbers |
| Portals (Soul, Acid, Lava, Void) | Attacking one turns all monsters nearby against the attacker | PN 13.0.0 | OFFICIAL |

### Dungeon and clan bosses

| Monster | What it does | Source | Certainty |
|---|---|---|---|
| Shallow Fever (clan boss), Kaleb | Area damage with a warning effect on the ground | PN 6.1.1 | OFFICIAL |
| Medusa, Hell Guardian, Venomspiller, Diabolic Dragon, Macebearer, Lizard Dragon, Svaland bosses | Guides give the order of the rooms, not the attacks | F 16724, F 18270, F 18262; turkmmo guide of Dragon's Lair | NOT FOUND |

### Rules for all monsters

| Rule | Source | Certainty |
|---|---|---|
| Monsters and bosses choose abilities by the way they are attacked and by the distance | official news after Alpha 2.0 | OFFICIAL, old |
| Some monsters **slow** the player ("creature slowing abilities"); which ones is not said | PN 6.1.2, 30 Aug 2023 | OFFICIAL |
| The spread of a monster's damage is wide: what hit for 1,000 to 1,300 now hits for 1,000 to 2,000 | PN 10.0.0, 25 Dec 2024 | OFFICIAL |
| A monster hits a distant attacker harder: 1,000 to 1,500 at 35 m where it does 500 to 600 close by. The player says support called it a mechanic of the game | F 17727, 5 May 2023 | PLAYER |
| Each monster passes its own effects to the player when it does damage | F 7586, 5 Mar 2024 | PLAYER |
| Monsters recover health 2 to 3 seconds after the last damage, even in a fight | F 17644, 28 Apr 2023 | PLAYER |

**Not published anywhere we could read:** range, cooldown, chance or duration of any monster skill; anything about Soothsayer, Harpy Queen, Wingrend, Lord of the Undead, Young Amphibian and Soul.

## 2. What our own client data says (CLIENT, to be confirmed by the RE peer)

Sources: `dump_ram_MAGIC*.jsonl` of the snapshot, and `agreeHpTurns` in `monster-info.jsonl`. Units: radius in cm; cooldown in seconds; cast time 13 is about 1.3 s and 20 about 2 s (unit still open in `magic.md`). Damage is the table value, before defence.

### Turns with a skill

"Time" = by a timer, "random" = after a random wait. HP share = between these two shares of the health.

| Monster | Skill ids | Effect in the table | When |
|---|---|---|---|
| Undead King, Lord of the Undead | 29979297, 29979296 | area on the target, radius 1000; 4,500 and 5,000 | HP 90 to 10 % (the row also has a wait of 15 to 25 s for one Undead King); random 15 to 30 s |
| Necromancer (60014) | 29951159, 29951160 | area 1000, 2,500; single 2,000 | HP 90 to 10 %; random 15 to 30 s |
| Bael | 29951407 | area 1000, 12,170 | random 10 to 25 s; HP 50 to 10 % |
| Spider Queen | 29951154, 29951155 | spikes at several players, 4,235 and a **stun** (text); spiders from the void, area 1000, 6,800 and speed 30 for 10 s | HP 50 to 10 %; random 45 to 120 s |
| Centaur Chieftain | 29951148 to 29951151 | thrown spear 3,725; spears on the target 4,070; 10 random areas 5,070; **stun** around itself 4,235 | time; random 30 to 60 s; random 50 to 120 s; HP 30 to 10 % |
| Overlord | 29951143, 29951144 | rock spikes and falling rocks, area 1000, 6,800, speed 30 for 10 s and 5 s | HP 50 to 10 %; random 50 to 120 s |
| Cobra King | 29951139 to 29951142 | venom, single and area, 5,238 to 7,185 plus damage over time | time; HP 30 to 10 % for the circle |
| Razorclaw | 29951153, 29951156 | 7 water pulses, 1,800 and a slow; single 1,000 | random 60 to 120 s; time |
| Phoenix | 29951071 | tornado around itself, area 1000, 7,070 plus damage over time | random 20 to 120 s |
| Bloodspiller | 29951145 to 29951147 (Haddar, Hagard: 29951041 to 29951043) | venom and poison rain | HP 50 to 10 %; timers of 40 to 80 s |
| Lizard Dragon | 29951136 to 29951138 (dungeon: 29951045 to 29951056 by difficulty) | fireball, ground slam, fire breath | time; HP 50 to 10 %; random 40 to 120 s |
| Venomspiller | 29951040 to 29951043, 29951096 to 29951103 | as Bloodspiller, by difficulty | as Bloodspiller |
| Diabolic Dragon | 29951066 to 29951070, 29951075 to 29951094 | lightning with **stun** 3 s, slam with stun, lightning breath | HP 50 to 10 % and timers |
| Thunderbreath | 29951075 to 29951079 | the same rows as the hardest Diabolic Dragon | same |
| Frosthorn / Gor'Khan | 29951440 / 29951442 | area 1000 around itself, 24,070 | random 10 to 20 s; summons at HP 30 to 10 % |
| Shallow Fever | 29951057 to 29951059 | areas 1000 and 1300, 18,570 to 24,770 | random 30 to 120 s; every 60 s; HP 50 to 10 % |
| Kaleb | 29951430 to 29951433 | areas 500 and 1000, 15,070 and 19,070; slash 20,000; 5,000 plus damage over 10 s | HP 90 to 60 %, HP 30 to 10 %, random 30 to 80 s |
| Macebearer, Kaleb's Servant | 29951434 to 29951438; 29951429 | area 700, 10,070 to 15,070; area 2000, 13,070 | HP 80 to 10 %; HP 90 to 10 % |
| Demones, Demon, Demon Beast, Demonologist | 29951406; 29951095 | fire breath, area 1000, 12,170; area 800, 10,170 | random 10 to 50 s; HP 50 to 10 % |
| Thalgor | 29951762 to 29951766 | 20 random areas, radius 100: 24,070; attack -35 %; maximum HP -25 %; defence -25 % (90 s each); mana -3,000 | HP 90 to 10 %; summons at HP 30 to 10 % |
| Goblin Archer, Ranger, Rogue, Scout | 29979081 to 29979085 | arrows 985 to 1,285 plus damage over time | timers of 3 and 10 s |
| Medusa; Spikedfang | 29951064; 29951001 | single 2,500; single 4,185 | every 10 to 15 s; 5 s |

The published statements fit: Spider Queen stuns, the Centaur has a skill to run from, the summons of Frosthorn at 30 %, the marked areas of Thalgor.

### Skills named after a monster, but not linked to one

| Skill row | Values | Remark |
|---|---|---|
| Oracle 29951108, 29951167 | 1,000, no attribute, cooldown 2.5 s, chance field 30, range 25 | no element: fits the player who calls it physical |
| Soothsayer 29951107, 29951166 | the same, with attribute 3 | attribute 3 is the one of the rows whose text says stun |
| Black Mummy 29979229 | 2,100, attribute 3, cooldown 1 s, chance field 30, range 25 | the skill whose icon PN 4.0.0 fixed |
| Lizardman, Stinger, Sting, Seer, Slimy, Wasp, Giant Hornet, Poisonous Plant | 100 to 1,500 | also melee monsters have a row |
| Curse I to IX, Stun I to IV, Bash I to IV, Strike I to IV | levels of a general monster skill | Curse has attribute 6 and only damage over time in I to VI |

**The harpy's curse in our capture.** `docs/phase-3/official-session-mining.md` lists 46 applications of `Curse I` (29979225: 5,000 over 200 s) and 4 of 29979224 (`Curse II`: 10,000) "received from monsters", with ticks of 11 to 13 and 23 to 25 every 2 seconds. The bulk of that session is Haddar with Mountain and Cunning Harpies, Gloomgong and Ogre. With the player posts above, the harpies are the likely casters; **the caster id in the s2c 0x25 records proves or refutes it.** This also means `re-monster-skills.md` ("no monster-applied debuff is observed") looked at the short golden file only.
Both levels arrive at about 24 % of an even spread (12 of 50, 24 of 100 a tick), so one factor explains both; the player's curse resistance is not known.

## 3. Class skills: behaviour beyond the tooltip

| Skill or rule | Behaviour | Source | Certainty |
|---|---|---|---|
| Camouflage | An attack must end it: staying invisible after an attack was called a fault that is being fixed | F 4803, 17 May 2021 | reply in the team's voice, but the post carries no staff mark; alpha |
| Camouflage | 80 seconds; the next hit is critical with a factor of 1.25; not usable by archers | F 18366 (Aug 2023); PN 10.0.0; PN 15.0.0 | OFFICIAL |
| Invisible Curtain (priest) | 10 seconds for the party; whoever moves or uses a skill becomes visible | F 3046, 7 Mar 2021 | OFFICIAL |
| Sharp Eye | Shows invisible enemies: 25 m (patch note), 30 m (later guide) | PN 3.1.2; F 18366 | OFFICIAL, CONTRADICTED |
| Blinding Thrust | **The blinding does not work on monsters**, the damage does | F 3041, 6 Mar 2021 | OFFICIAL |
| Blind | Lasts 2 seconds; the same target cannot be blinded again for 15 seconds | PN 4.2.0; PN 14.0.0, 16 Jul 2026 | OFFICIAL |
| Smoke Bomb | Chance 50 %, range 20 m, needs a Phantom Elixir | PN 4.3.1; PN 3.1.2; PN 9.5.0 | OFFICIAL |
| Kaleb's Silence | Chance 70 % | PN 4.3.1 | OFFICIAL |
| Lightning stun, all classes | The chance rises with the caster's lightning damage and falls with the target's lightning resistance | PN 10.0.4, 1 Mar 2025 | OFFICIAL |
| Confuse (rogue) | Curse resistance lowers its chance | PN 9.2.0 | OFFICIAL |
| Skill that takes 10 % of the health | Does not work on bosses | F 11001, 4 Jun 2022 | OFFICIAL |
| Curse and Empathy (maximum HP down) | Not on bosses | F 3046 | OFFICIAL |
| Curse, Great Cause | Work on monsters: that they did not was a fault. Not on the castle gates and the central monument | PN 10.0.0; PN 10.0.6 | OFFICIAL |
| Bloodlust | Switched off on Gor'Khan and Frosthorn | PN 4.3.0 | OFFICIAL |
| Reflecting shields (mage), Fire Trail | Do not work on monsters | F 3044; PN 8.0.0 | OFFICIAL |
| Sleep, Lullaby | Work on monsters; not on the crystal monsters of Kaleb's Dungeon | F 3046; PN 6.1.2 | OFFICIAL |
| Taunt | The monster turns at once, but leaves again when the warrior steps back or another player taunts | F 10193, 24 May 2022 | PLAYER |
| Dispel | Removes the effect; the lost maximum HP does not come back as health, except what an active HP scroll gives | PN 3.3.1; PN 11.0.2 | OFFICIAL |
| Dispel, Miracle | Being hit does not interrupt the cast; Dispel can be broken off by the caster since 11.0.1 | PN 9.2.0; PN 11.0.1 | OFFICIAL |
| Buffs against debuffs | A debuff of the same value replaces the buff, and the buff does not come back after a dispel. **Scrolls stay.** Named: the priest's HP and defence buffs, Adrenaline (lost to an attack debuff), the strength buff, the resistance buffs | F 13658 (Aug 2022), F 15093 (Oct 2022), F 17589 (Apr 2023) | PLAYER, three threads |
| Death | The priest's buffs and Adrenaline are lost | F 15093, F 13658 | PLAYER |
| Heroism Scroll | Not together with Strength of the Beast or the fish Bluefin Tuna | F 17064, 3 Mar 2023 | OFFICIAL |
| Rampage and Frenzy | Cannot be active together; Rampage lowers defence by 20 % | PN 7.0.1; PN 9.3.1 | OFFICIAL |
| Critical chance skill of the rogue | Does not stack with other critical chance bonuses | F 3041 | OFFICIAL |
| Who Is Next, Warlord's Instinct | Do not stack with themselves | F 3041; F 2800 | OFFICIAL |
| Devotion (rogue) | The text says 5 % less physical damage; it lowers all damage, damage over time included | F 21390, 11 Jan 2026 | PLAYER |
| Poison on the player | Stopped healing over time; called a fault and fixed | PN 6.1.2 | OFFICIAL |

## 4. What stays open

| Open | Next source |
|---|---|
| Which monster casts Curse, Stun, Bash and Strike I to IX, and the rows named Oracle, Soothsayer, Black Mummy | capture: caster id of s2c 0x25 and 0x19 in the full Haddar session; then a session in Death Valley; HDKO's links from monster to skill as a pattern only |
| Harpy Queen and Wingrend (wind skill), Young Amphibian, Soul | nothing on the web and no row with their name: capture or HDKO |
| When a normal monster casts instead of hitting | `rangeSkillDelay` of the client; HDKO's dice as a fallback |
| From table value to real damage: resistance, the 24 % of the curse, the wide spread of PN 10.0.0 | capture; HDKO's formula as a pattern |
| Whether the chance field 30 is the chance of the hit or of the stun | capture |
| Extra damage to distant attackers | one player only: test on a recording before building it |

## 5. Sources and limits

Read: the cached official patch notes up to 17.0.0; about 200 threads of the official forum, first page only; the monster page of the official site (pictures and names only); one guide on forum.turkmmo.com; web searches in Turkish, English, Portuguese and Korean. The Korean and Portuguese searches gave nothing about this game.

Not used:
- riserehberi.com (K220), and riseonline.wiki and frmtr.com, whose robots files also shut out Claude by name. One request for a page of the wiki was sent before its robots file was read; it returned a redirect and no content.
- vsphone.com, "Complete Monster List in 2026": its monsters (Goblin Thug, Shadowveil Lich and others) are not in the game's data. Invented; do not cite.
- Pictures in the forum (its robots file closes `/attachments/`) and the content of videos.

Threads: `https://forum.riseonlineworld.com/konular/<slug>.<id>/`

| Id | Slug | Id | Slug |
|---|---|---|---|
| 15733 | harpy-turu-yaratiklarin-atak-tipi-hakkinda | 11981 | bazi-bilinmez-degerler-ve-ne-ise-yaradiklari-hakkinda-hurafeler |
| 13495 | curse-resistance-nedir | 7586 | yaratiklar-ve-karakterimiz-icin-damage-armor-bilgi-eksikligi |
| 9201 | moblar-halen-cok-vuruyor | 9209 | mob-damagelerinin-sacmaligi |
| 12183 | moblar-saniyede-2-3-defa-atak-yapiyor | 9643 | boss-spawn-yerleri-bilinen-droplar |
| 16733 | death-valley-monument-of-fate-new-bosses | 17727 | yaratiklarin-uzaktan-hasar-verene-tuhaf-hasarlar-atmasi |
| 17644 | canavarlarin-health-recovery-kismi-biraz-sorunlu-gibi-savas-esnasinda-ciddi-recovery-yapiyorlar-canlarini | 16724 | dragons-lair-grup-dungeon-nasil-yapilir-platform-nasil-gecilir |
| 18270 | kalebs-dungeon-nasil-yapilir | 18262 | svaland-dungeon-nasil-yapilir |
| 4803 | rogues-invisibility-not-breaking-after-attacking | 18366 | for-beginners-rogue-guide |
| 3041 | rise-online-world-rogue-sinifi-ve-skill-rehberi-tr-en | 3044 | mage-skill-rehberi-tr-en |
| 3046 | priest-skill-rehberi-tr-en | 2800 | warrior-skill-rehberi-tr-en |
| 11001 | bossa-10-skilimi-vuramiyorum | 10193 | warrior-taunt-hakkinda |
| 13658 | rogue-adrenaline-priest-str20-spell-wall-mage-lr-fr-ice-resis-hakkinda | 15093 | buff-skillerinin-debuff-atildiginda-ya-da-oldugunuzde-silinmesi-hakkinda-ne-dusunuyorsunuz |
| 17589 | dp-sildikten-sonra-bufflar-silinmesin | 17064 | heroism-scroll-nedir-ne-ise-yarar |
| 21390 | rogue-sinifina-verilen-ekstra-5-anti | | |

Patch notes: `https://www.riseonlineworld.com/en/patch-notes/…`; dates in [2026-12-22-open-rules.md](2026-12-22-open-rules.md).
