//! The keys of `content.mechanic_setting`: every key the code reads and its `setting_key` text.

use std::fmt;

/// One key of `content.mechanic_setting` (`setting_key` equals the variant name).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MechanicKey {
    /// How long after the last damage a player counts as in combat for the town return (0x38
    /// reasons 2/3; verified).
    CombatRecentDamageWindowMs,
    /// How long after combat a channel change stays refused (K121 U-8; guessed).
    ChannelChangeCombatWindowMs,
    /// The most gold a character carries (G-P4-10; the client's own bound, `fpl` §6.2).
    GoldCarryCap,
    /// The highest character level (K139; the client's setting `0x14BEEB660`).
    LevelCap,
    /// When a field slot first spawns after the level begins (Task 18; Rise's Blueprint bytecode,
    /// `event-spawn-model.md` §1.2; verified).
    SpawnFirstDelayMs,
    /// The first channel on which a boss spawns only on a passed roll (Task 18; channel 3 = zone
    /// number above main + 1, `event-spawn-model.md` §1.2; verified).
    BossUpperChannelFrom,
    /// The upper bound of the boss roll on the upper channels, `0..=` it (Task 18; verified).
    BossUpperChannelRollMax,
    /// The boss spawns on an upper channel when the roll is at most this (Task 18; verified).
    BossUpperChannelPassMax,
    /// The least time between two movement states of a moving spawned NPC (Task 20; 200 ms by the
    /// user's decision K146/K149, guessed, against the official 250 ms).
    NpcMoveBroadcastIntervalMs,
    /// The think clock of a monster: one think pass every interval (Task 21; guessed, HDKO).
    AiScanIntervalMs,
    /// A keep-or-switch roll (0 ..= 100) below this keeps the target when its last hit was harder
    /// than the strike (Task 21; guessed, HDKO).
    AiKeepHarderHitPercent,
    /// A keep-or-switch roll below this (and not below [`Self::AiKeepHarderHitPercent`]) keeps the
    /// target when the striker is farther away (Task 21; guessed, HDKO).
    AiKeepFartherStrikerPercent,
    /// A keep-or-switch roll below this (and not below [`Self::AiKeepFartherStrikerPercent`])
    /// keeps the target when its defence is lower than the striker's (Task 21; guessed, HDKO).
    AiKeepLowerDefencePercent,
    /// The leash of a monster profile that has neither a give-up distance nor a slot distance of
    /// its own, measured from the spawn point (Task 21; guessed, a fallback only).
    AiLeashCm,
    /// Added to the larger of a monster's aggro and give-up distances: no player inside that radius
    /// and the monster skips its acquire scan (D-6, Task 21; guessed, HDKO).
    AiActivityMarginCm,
    /// How far from an NPC a player may be when it asks the NPC for a service (the shop, Task 23;
    /// `guessed (HDKO)`: `kMaxNpcRange` 11 m, K146).
    NpcInteractionRangeCm,
    /// Whether the external title bonuses count (Task 22): the switch `ext(kind, value)` of the
    /// stat recalc reads first (`fad` §1.8, `0x1457C84D0`); 0 returns no bonus. A compiled tunable
    /// of the client's settings block (`0x14BEEB692` = 1, K141 porting rule 6): guessed as the
    /// official value, approved by the user (K150).
    ExternalTitleBonusesOn,
    /// The damage of a basic attack whose attacker has authority 0 (game master); nothing else of the hit runs (`guessed`; compiled value of the client's settings word 0x14BEEB520 (fad 0.4, 2.4)).
    GmBasicAttackDamage,
    /// The formula generation of GetMagicDamage: 1 the Rise form, 0 the older form, any other value adds no elemental damage (`guessed`; compiled value of the client's settings word 0x14BEEB528 (fsd 4.2, 11)).
    MagicDamageFormula,
    /// The base value variant of a rogue's type-1 skill of Type 2 (2, 3 or 4; any other value takes the m_HandAttack form) (`guessed`; compiled value of the client's settings word 0x14BEEB52C (fad 0.4, 2.5; fsd 6.2)).
    RogueType2SkillVariant,
    /// The random range factor of the spread of the basic attack and of type-1 and type-2 skill damage (`guessed`; compiled value of the client's settings float 0x14BEEB5A4 (fad 0.4, 2.4; fsd 11)).
    DamageSpreadFactor,
    /// The random range factor of the spread of the rogue variants 2 and 4 of a type-1 Type 2 skill (`guessed`; compiled value of the client's settings float 0x14BEEB5A8 (fad 0.4; fsd 6.2)).
    ReducedSpreadFactor,
    /// The lower bound of the extra multiplier of a critical arrow (`guessed`; compiled value of the client's settings float 0x14BEEB5AC (fad 0.4; fsd 6.3)).
    ArrowCriticalMinFactor,
    /// The upper bound of the extra multiplier of a critical arrow (`guessed`; compiled value of the client's settings float 0x14BEEB5B0 (fad 0.4; fsd 6.3)).
    ArrowCriticalMaxFactor,
    /// Non-zero: m_IncreaseDungeonMonsterDamageRate raises damage against a monster in a dungeon (`guessed`; compiled value of the client's settings byte 0x14BEEB697 (fad 0.4; fsd 11)).
    DungeonMonsterBonusOn,
    /// Non-zero: the m_IncreaseDamageRate roll runs (`guessed`; compiled value of the client's settings byte 0x14BEEB699 (fad 0.4; fsd 11)).
    ChanceDamageBonusOn,
    /// Non-zero: GetACDamage applies the target's weapon-kind row 0 against a target that is not a player (`guessed`; compiled value of the client's settings byte 0x14BEEB6C9 (fad 0.4, 3)).
    MonsterWeaponMitigationOn,
    /// The cooldown of the rune critical bonus; 0 = no cooldown (`guessed`; compiled value of the client's settings float 0x14BEEB7C8, 30.0 s (fad 0.4; fsd 11)).
    RuneCriticalCooldownMs,
    /// The cooldown of the item-skill triggers of GetMagicDamage's tail (`guessed`; compiled value of the client's settings float 0x14BEEB7CC, 45.0 s (fsd 4.6, 11)).
    ItemTriggerCooldownMs,
    /// Non-zero: GetMagicDamage passes the skill's arrow count to the item-skill triggers (`guessed`; compiled value of the client's settings byte 0x14BEEB7D5 (fsd 4.4, 11)).
    ItemTriggerSpellCountOn,
    /// The percent the rune critical adds to the damage (`guessed`; compiled value of the client's settings word 0x14BEEB7F4 (fad 0.4; fsd 11)).
    RuneCriticalBonusPercent,
    /// Non-zero: a priest-line target whose base INT is above PriestTargetIntThreshold takes PriestTargetBonusPercent more damage (`guessed`; compiled value of the client's settings byte 0x14BEEB7FF (fad 0.4; fsd 11)).
    PriestTargetBonusOn,
    /// The base INT above which a priest-line target takes the extra damage (`guessed`; compiled value of the client's settings word 0x14BEEB800 (fad 0.4; fsd 11)).
    PriestTargetIntThreshold,
    /// The extra damage percent against such a priest (`guessed`; compiled value of the client's settings word 0x14BEEB804 (fad 0.4; fsd 11)).
    PriestTargetBonusPercent,
    /// The fixed damage of every hit on a player while the special damage mode is active (`guessed`; compiled value of the client's settings word 0x14BEEB808 (fad 0.4, 2.1)).
    SpecialDamageModeDamage,
    /// The most MP the one-shot mana burn takes (`guessed`; compiled value of the client's settings word 0x14BEEB818 (fad 0.4; fsd 11)).
    ManaBurnCap,
    /// Non-zero: the special damage mode (every hit on a player deals SpecialDamageModeDamage); the same byte stops the regeneration (Task 29) (`guessed`; compiled value of the client's settings byte 0x14BEEB934 (fad 0.4, 2.1; fpl 0.4)).
    SpecialDamageMode,
    /// 7: the special damage mode is active (`guessed`; compiled value of the client's settings byte 0x14BEEB936 (fad 0.4, 2.1)).
    SpecialDamageModeKind,
    /// The percent chance of a player's critical arrow (`guessed`; runtime global 0x14C48DEF4, uninitialised in the analysed image (fad 0.4; fsd 6.3, O-3)).
    ArrowCriticalChancePercent,
    /// Non-zero: a type-1 skill deals its base value without the spread (`guessed`; runtime global 0x14C48DF24, 0 in the analysed image (fad 0.4; fsd 11)).
    Type1SpreadOff,
    /// Non-zero: a type-2 skill deals its base value without the spread (`guessed`; runtime global 0x14C48DF25, 0 in the analysed image (fad 0.4; fsd 11)).
    Type2SpreadOff,
    /// Non-zero: the basic attack skips the attacker's item-skill trigger hook (`guessed`; runtime global 0x14C48DFD2, 0 in the analysed image (fad 0.4, 2.1)).
    AttackTriggerHookOff,
    /// Non-zero: the basic attack skips a player target's defence trigger hook (`guessed`; runtime global 0x14C48DFD3, 0 in the analysed image (fad 0.4, 2.1)).
    DefendTriggerHookOff,
    /// Non-zero: a player's HP change skips the chance reduction and the class passives; the official priest's hits taken show the 85 % passive (official-session-mining.md 6), so 0 (`guessed`; runtime global 0x14C48DFE8 (fsd 7.4 step 8c); not on the K151 list).
    PassiveReductionsOff,
    /// A basic-attack request sooner than the swing interval since the last accepted swing by more than this lands nothing (`guessed`; ours (Task 24): the client's swing timer runs on world time and the requests carry network jitter; 24 official gaps: median 1.501 s, least 1.470 s against the 1.49 s interval).
    SwingIntervalToleranceMs,
    /// A monster's hit on a player: hitB = damage x this / (defence + MonsterHitDefenceOffset) (`guessed`; HDKO game/math/CombatMath.cpp:85-138 (F7, K141 fallback: GetDamageNpcToPlayer is a client stub, fad 7)).
    MonsterHitAttackFactor,
    /// A monster's hit on a player: the offset added to the defence of the divisor (`guessed`; HDKO game/math/CombatMath.cpp:85-138 (F7)).
    MonsterHitDefenceOffset,
    /// A monster's hit on a player: the share of hitB every landed hit deals (`guessed`; HDKO game/math/CombatMath.cpp:85-138 (F7)).
    MonsterHitBaseFactor,
    /// A monster's hit on a player: the share of the roll 0 ..= hitB added (`guessed`; HDKO game/math/CombatMath.cpp:85-138 (F7)).
    MonsterHitSpreadFactor,
    /// A monster's hit on a player: the percent a great success deals (`guessed`; HDKO game/math/CombatMath.cpp:125-127 (F7, CNpc GREAT_SUCCESS x1.5)).
    MonsterHitGreatPercent,
    /// A monster's hit on a player: the least damage of a landed hit (`guessed`; HDKO game/math/CombatMath.cpp:85-138 (F7: at least 1)).
    MonsterHitMinimumDamage,
    /// The percent of the level's maximum experience a player loses at a death (Task 26; K142:
    /// observed, one death at level 82 without a premium: 221,315,968 = 4 % of 5,532,899,200).
    DeathExpLossPercent,
    /// The most rewarded kills of the same enemy player in a row; 0 = no limit (Task 26; `guessed`;
    /// compiled value of the client's settings word 0x14BEEB754 (fpl 0.4, 2), K151).
    SameVictimKillLimit,
    /// A cast-bar skill whose caster stands farther than this from the point where it opened the cast fails its landing (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:3620-3643, game/unit/Upc.cpp:10424-10432 (the 30 cm cast anchor; magst 2.2 gate 2)).
    CastAnchorToleranceCm,
    /// A landing sooner than this percent of the nominal cast time (the raw CastTime read as tenths of a second) is logged as a violation and still lands (`guessed`; ours (Task 25, D-11): CastTime has no resolved unit (15 took 1.44 s and 20 took 1.36 s on the wire, 96 % and 68 % of the raw number read as tenths of a second)).
    CastTimeLenientPercent,
    /// An open cast whose landing request has not come this long after its nominal cast time is closed by the tick (`guessed`; ours (Task 25, D-11)).
    CastOpenTimeoutExtraMs,
    /// The cooldown a landed cast stamps is the row's ReCastTime less this percent, so that the server is never stricter than the client (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:4577-4599, game/common/constants/Magic.h:1170-1196 (ReCastTime x 90 ms per tenth: a 10 % grace)).
    CooldownGracePercent,
    /// At the landing of a cast-bar skill the reach bound is multiplied by this, so that a target may walk during the cast (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:4139-4186 (a cast-bar skill at phase 3 is checked against twice its range; magst 2.2 gate 19)).
    CastLandingRangeFactor,
    /// The ground point of an area cast must lie within the skill's range plus this of the caster (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:4187-4220, game/common/constants/Magic.h:1005 (range + 24 m; magst 2.2 gate 20)).
    CastGroundSlackCm,
    /// The step of an over-time effect of MAGIC_TYPE3: ticks = duration / step, the total spread over the ticks (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5756-5796, game/common/constants/MagicUnit.h:78-80 (one tick every 2 s, F11); most Rise texts say every 2 seconds; the official session's monster curses ticked every ~2.0 s (official-session-mining.md 3)).
    DotStepMs,
    /// The server's own reach of an arrow skill: the client's isInAttackRange is always true for arrows (a bow's Range 320-420 read as metres, fsd 9.2) (`guessed`; guessed (HDKO): game/common/constants/Magic.h:943 (the archery gate reach 55 m; magst F17's arrow part)).
    ArrowReachCm,
    /// Non-zero: a landed cast stamps the skill's cooldown (FlySkillConsume); 0 stamps none (`guessed`; compiled value of the client's settings byte 0x14BEEB76C (fsd 10, 11)).
    FlySkillCooldownOn,
    /// A skill whose raw CastTime is at least this has a cast bar (phase 1 opens, phase 3 lands); below it the phase-1 request lands it (`guessed`; ours (Task 25): official session 2026-12-12: skills of CastTime 0 and 5 (Superior Impact, Sprint, Aarvad's Myth, the potions) land on their only request, skills of CastTime 15 send phase 3 after their cast bar; 10 to 13 were not observed).
    CastBarFromCastTime,
    /// The guessed magic damage: a mage-line caster scales the amount by ceil(amount x CHA / this) (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageCharismaDivisor,
    /// The guessed magic damage: amount = this x amount / (resistance + MagicDamageResistOffset) (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageCoefficient,
    /// The guessed magic damage: the offset added to the target's resistance of the divisor (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageResistOffset,
    /// The guessed magic damage: the share of the roll 0 ..= amount / 2 added (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageSpreadFactor,
    /// The guessed magic damage: the share of the amount every hit deals (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageBaseFactor,
    /// The guessed magic damage: the divisor against a player target (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamagePlayerDivisor,
    /// The guessed magic damage: the divisor of a warrior-line caster (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageWarriorDivisor,
    /// The guessed magic damage: the largest amount either way (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageCap,
    /// The guessed magic damage: a caster outside the mage line folds in its attack x 100 / this (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageAttackDivisor,
    /// The guessed magic damage: the attack term's hitB = attack x this / (defence + MagicDamageDefenceOffset) (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageHitFactor,
    /// The guessed magic damage: the offset added to the target's defence in the attack term (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageDefenceOffset,
    /// The guessed magic damage: a caster outside the mage line deals hitB x (amount / this) (`guessed`; guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2)).
    MagicDamageApDivisor,
    /// How long the loot owner (and its list) alone may take from a box after the box appears; then anyone may (Task 30; K146: guessed, the `DropBox_C` Blueprint is not in the executable, `fpl` §5.5, O6; K140 U-2).
    LootOwnershipMs,
    /// The life of a loot box whose monster template has no `box_life` (Task 30; K146: observed 30 s, `official-session-mining.md` §12; the life restarts at the owner's first open of a box with content).
    LootBoxLifeMs,
    /// The base of the group key of a solo damager in the owner modes 1, 2 and 8: base + 100 + its id (`guessed`; compiled value of the client's settings word 0x14BEEB510 (fpl 0.4, 5.1), K151).
    LootSoloGroupKeyBase,
    /// The party gold factor of gold mode 1 and of `GetPartyCoinDrop` (`guessed`; compiled value of the client's settings float 0x14BEEB57C, 0.3 (fpl 0.4, 5.3), K151).
    LootPartyCoinFactor,
    /// Non-zero: the looter's `m_IncreaseDropRateItem` raises the drop chance (`guessed`; compiled value of the client's settings byte 0x14BEEB698 (fpl 0.4, 5.3), K151).
    LootDropRateBonusOn,
    /// The gold mode of the drop generator, 1, 2 or 3 (`guessed`; compiled value of the client's settings word 0x14BEEB6B8 (fpl 0.4, 5.3), K151).
    LootGoldMode,
    /// The box drop type roll of `title` 3: a roll of 1 ..= 10000 at most this gives type 0 (`guessed`; compiled value of the client's settings word 0x14BEEB7EC (fpl 0.4, 5.2), K151).
    LootBoxTypeLowRollMax,
    /// The box drop type roll of `title` 3: a roll above LootBoxTypeLowRollMax + this gives type 2, else 1 (`guessed`; compiled value of the client's settings word 0x14BEEB7F0 (fpl 0.4, 5.2), K151).
    LootBoxTypeMiddleRollSpan,
    /// Non-zero: a monster with a premium list drops only for a looter with one of its premium types (`guessed`; compiled value of the client's settings byte 0x14BEEB7FD (fpl 0.4, 5.3), K151).
    LootPremiumOnlyGateOn,
    /// The per-player drop gate of the generator over two looter fields without a name (`guessed`; compiled value of the client's settings word 0x14BEEC41C, 36000 (fpl 0.4, 5.3 gate 3), K151).
    LootPlayerCounterGate,
    /// Non-zero: the box drop type is rolled from `title` at the spawn and the owner modes other than 0 run (`guessed`; runtime global 0x14C48DF4C, 0 in the analysed image (fpl 5.1, 5.2), K151).
    LootBoxDropTypeOn,
    /// Non-zero: the drop percent of a looter in a party is its party's average (`guessed`; runtime global 0x14C48DFDA, 0 in the analysed image (fpl 5.3 gate 6), K151).
    LootPartyDropAverageOn,
    /// The global drop event percent added to every slot's chance (`guessed`; runtime global 0x14C48DEF1, 0 in the analysed image (fpl 5.3), K151).
    LootDropEventPercent,
    /// The flag word of the drop generator: bit 18 stops every drop, bit 29 the gold, bit 30 the items (`guessed`; runtime global 0x14C48DF38, 0 in the analysed image (fpl 5.3), K151).
    LootStopFlags,
    /// The farthest a player may be from a loot box, or from the NPC a chest request names, for a
    /// loot or chest request to be served (`guessed`, K159: the same as `NpcInteractionRangeCm`; the
    /// 38 official `TryToLootBox` calls of 2026-12-12 reached 41 / 182 / 774 cm).
    LootRangeCm,
    /// The shortest freeze or stun the movement lock holds: the lower bound of the client's clamp of
    /// `SetFrezePlayer`'s duration (`guessed`: the client's compiled value, native `0x1456B5F90`,
    /// `blk3` R3-07; K151; Task 28).
    FreezeMinMs,
    /// The longest freeze or stun the movement lock holds: the upper bound of the same clamp
    /// (`guessed`: the client's compiled value, native `0x1456B5F90`, `blk3` R3-07; K151; Task 28).
    FreezeMaxMs,
    /// How often a player's regeneration tick (`HPTimeChange`, `fpl` §4.1) runs (Task 29; K146:
    /// observed about 5 s, `observation-offline.md` §7.3 and `official-session-mining.md` §7; the
    /// driver is server code, `fpl` §4.4).
    RegenIntervalMs,
    /// Non-zero: the item HP-regeneration proc of the tick runs (`guessed`; compiled value of the
    /// client's settings byte 0x14BEEB69D (fpl 0.4, 4.1), K151; Task 29).
    HpRegenProcOn,
    /// Non-zero: the item MP-regeneration proc of the tick runs (`guessed`; compiled value of the
    /// client's settings byte 0x14BEEB69E (fpl 0.4, 4.1), K151; Task 29).
    MpRegenProcOn,
    /// Non-zero: the 10 % low-HP set-item trigger runs (`guessed`; compiled value of the client's
    /// settings byte 0x14BEEB6A3 (fpl 0.4, 4.3), K151; Task 29).
    LowHp10TriggerOn,
    /// Non-zero: the 20 % low-HP set-item trigger runs (`guessed`; compiled value of the client's
    /// settings byte 0x14BEEB6A5 (fpl 0.4, 4.3), K151; Task 29).
    LowHp20TriggerOn,
    /// The chance of the 20 % low-HP trigger, of 10000 (`guessed`; compiled value of the client's
    /// settings word 0x14BEEB6A8, 5000 (fpl 0.4, 4.3), K151; Task 29).
    LowHp20TriggerChance,
    /// The chance of the 10 % low-HP trigger, of 10000 (`guessed`; compiled value of the client's
    /// settings word 0x14BEEB6AC, 10000 (fpl 0.4, 4.3), K151; Task 29).
    LowHp10TriggerChance,
    /// How often a living monster regenerates (Task 29; `guessed`, K160: the official session of
    /// 2026-12-12 bounds the period to 8.35 .. 9.55 s, `official-session-mining.md` §2; no client
    /// body, `fpl` §4.4).
    MonsterRegenIntervalMs,
    /// The share of its maximum HP a living monster regains per tick, truncated (Task 29;
    /// `observed`, K160: 33 of 33 gains of the official session of 2026-12-12, also in combat,
    /// `official-session-mining.md` §2).
    MonsterRegenPercent,
    /// Non-zero: the equipment bonus `m_IncreaseRewindableUpgradeRate` raises the chance of a relic or
    /// Nyra upgrade (`guessed`; compiled value of the client's settings byte 0x14BEEB696, K188;
    /// Phase 4 Task 11a, read by Task 11b).
    RewindableUpgradeRateBonusOn,
    /// Non-zero: the guaranteed relic scroll 810421000 is accepted (`guessed`; compiled value of the
    /// client's settings byte 0x14BEEB7BE, K188; Phase 4 Task 11a, read by Task 11b).
    RewindablePassCouponOn,
    /// The free minutes of the player helper a player with a premium gets per daily period (Phase 4
    /// Task 33, K211; `guessed`).
    HelperFreeDailyMinutes,
    /// The least time between two job changes of a character (K208 (1), Phase 4 Task 34; `guessed`).
    JobChangeCooldownMs,
    /// The least character level of a job change (K208 (1), Phase 4 Task 34; `guessed`: every class of
    /// `content.class_start` is open to a new character, so 1).
    JobChangeMinimumLevel,
    /// How long an account waits between two switches of its active premium (Phase 4 Task 14; `guessed`).
    PremiumSwitchCooldownMs,
    /// The gold for 100 battle points (K220 (1), Phase 4 Task 34; `guessed` for the PC edition, as the
    /// next two: the official prices of the mobile edition).
    BattlePoints100Price,
    /// The gold for 250 battle points.
    BattlePoints250Price,
    /// The gold for 500 battle points.
    BattlePoints500Price,
    /// How long after its start an area of a monster's scripted skill lands (Phase 4 Task 38c; `observed`:
    /// about 1 s, one clear case).
    MonsterAreaHitDelayMs,
    /// The same for an area whose row names a mark on the ground (Phase 4 Task 38c; `guessed`: patch note
    /// 6.0.0 says 3 seconds for two bosses).
    MonsterAreaWarningMs,
    /// How long after its start a skill thrown at a target lands (Phase 4 Task 38c; `observed`: 0.45 s, the
    /// median of 23).
    MonsterThrowDelayMs,
    /// The wait columns of the turns are read as this percent of seconds (Phase 4 Task 38c; `guessed`: the
    /// one monster seen casts about four times as often as 100 gives).
    MonsterTurnWaitPercent,
    /// The time between two of the single areas a monster throws around itself (Phase 4 Task 38c;
    /// `guessed`: the developers' note says they fall for 15 to 20 seconds, the row holds 7).
    MonsterRandomAreaIntervalMs,
    /// Which official price list the clan buildings follow, by its stored number (1 Aarvad, 2 Galantis; K227 (3), K351; `guessed`).
    ClanBuildingCostVersion,
    /// The Rise Cash one Clan Premium takes out of the clan's balance (PN 17.0.0, F 31205, K351).
    ClanPremiumCash,
    /// How long one purchase of Clan Premium lasts, in hours (F 31205, K351).
    ClanPremiumHours,
    /// The experience bonus of Clan Premium, percent (F 31205, K351).
    ClanPremiumExperiencePercent,
    /// The gold bonus of Clan Premium, percent (F 31205, K351).
    ClanPremiumGoldPercent,
    /// The battle points of Clan Premium for a rewarded kill (F 31205, K351).
    ClanPremiumBattlePoints,
    /// The percent of its donations a removed member gets back (K227 (1), K351; `guessed`).
    ClanRefundPercent,
    /// The lowest clan grade that may put items into the Clan Bank (K227 (2), K351; `guessed`).
    ClanBankGrade,
    /// The slots of the Clan Bank (PN 17.0.0, K351), never more than its container holds.
    ClanBankSlots,
    /// The tax of a sale in the marketplace, percent (PN 9.5.0, K351).
    MarketTaxPercent,
    /// The tax of a sale at a hired merchant, percent (recording 2026-12-22, K351).
    MarketMerchantTaxPercent,
    /// The most gold the open orders of one kind of a character ask for together (client text C9, K351).
    MarketTotalMax,
    /// The level from which a player may offer goods in the marketplace (PN 3.1.1, K351).
    MarketSellerLevelMin,
    /// How long an order of the marketplace stands, hours (PN 4.3.0, K351).
    MarketOrderHours,
    /// How long an order stands with the Craft premium or a Complete one, hours (shop text, K351).
    MarketOrderLongHours,
    /// The zone where the marketplace buys and sells (Dorion; F 31075, K351).
    MarketZone,
    /// The channel of the marketplace's zone without a marketplace, 0 none (F 31075, K351).
    MarketClosedChannel,
    /// Open sales without a premium (`guessed`, K351).
    MarketSalesLimitNone,
    /// Open sales with Elite (F 31075, K351).
    MarketSalesLimitElite,
    /// Open sales with Royal (`guessed`, K351).
    MarketSalesLimitRoyal,
    /// Open sales with Farm, XP or Battle (F 31075, K351).
    MarketSalesLimitFarm,
    /// Open sales with Craft (F 31075, K351).
    MarketSalesLimitCraft,
    /// Open sales with a Complete premium (shop text, K351).
    MarketSalesLimitComplete,
    /// Open buy orders without a premium (`guessed`, K351).
    MarketBuyLimitNone,
    /// Open buy orders with Elite (F 31075, K351).
    MarketBuyLimitElite,
    /// Open buy orders with Royal (`guessed`, K351).
    MarketBuyLimitRoyal,
    /// Open buy orders with Farm, XP or Battle (F 31075, K351).
    MarketBuyLimitFarm,
    /// Open buy orders with Craft (F 31075, K351).
    MarketBuyLimitCraft,
    /// Open buy orders with a Complete premium (`guessed`, K351).
    MarketBuyLimitComplete,
    /// The day of the month a month of the action points starts on, at the daily reset (PN 11.0.3; P9-442).
    SeasonResetDayOfMonth,
    /// The action points a clan needs for the clan boss of the highest level (`guessed`; PN 11.0.3 and 14.0.0;
    /// K386).
    ClanBossTopLevelActionPoints,
    /// The hired-merchant tax a room's server replicates as `GameShopTax`, in percent: 3 (the official room servers
    /// of Land of Despair, 2026-12-26, and of the Snowball War, 2026-12-25; every other zone server 2).
    MarketRoomMerchantTaxPercent,
}

impl MechanicKey {
    /// Every key, in declaration order: the set the table must hold.
    pub const ALL: [Self; 147] = [
        Self::CombatRecentDamageWindowMs,
        Self::ChannelChangeCombatWindowMs,
        Self::GoldCarryCap,
        Self::LevelCap,
        Self::SpawnFirstDelayMs,
        Self::BossUpperChannelFrom,
        Self::BossUpperChannelRollMax,
        Self::BossUpperChannelPassMax,
        Self::NpcMoveBroadcastIntervalMs,
        Self::AiScanIntervalMs,
        Self::AiKeepHarderHitPercent,
        Self::AiKeepFartherStrikerPercent,
        Self::AiKeepLowerDefencePercent,
        Self::AiLeashCm,
        Self::AiActivityMarginCm,
        Self::NpcInteractionRangeCm,
        Self::ExternalTitleBonusesOn,
        Self::GmBasicAttackDamage,
        Self::MagicDamageFormula,
        Self::RogueType2SkillVariant,
        Self::DamageSpreadFactor,
        Self::ReducedSpreadFactor,
        Self::ArrowCriticalMinFactor,
        Self::ArrowCriticalMaxFactor,
        Self::DungeonMonsterBonusOn,
        Self::ChanceDamageBonusOn,
        Self::MonsterWeaponMitigationOn,
        Self::RuneCriticalCooldownMs,
        Self::ItemTriggerCooldownMs,
        Self::ItemTriggerSpellCountOn,
        Self::RuneCriticalBonusPercent,
        Self::PriestTargetBonusOn,
        Self::PriestTargetIntThreshold,
        Self::PriestTargetBonusPercent,
        Self::SpecialDamageModeDamage,
        Self::ManaBurnCap,
        Self::SpecialDamageMode,
        Self::SpecialDamageModeKind,
        Self::ArrowCriticalChancePercent,
        Self::Type1SpreadOff,
        Self::Type2SpreadOff,
        Self::AttackTriggerHookOff,
        Self::DefendTriggerHookOff,
        Self::PassiveReductionsOff,
        Self::SwingIntervalToleranceMs,
        Self::MonsterHitAttackFactor,
        Self::MonsterHitDefenceOffset,
        Self::MonsterHitBaseFactor,
        Self::MonsterHitSpreadFactor,
        Self::MonsterHitGreatPercent,
        Self::MonsterHitMinimumDamage,
        Self::DeathExpLossPercent,
        Self::SameVictimKillLimit,
        Self::CastAnchorToleranceCm,
        Self::CastTimeLenientPercent,
        Self::CastOpenTimeoutExtraMs,
        Self::CooldownGracePercent,
        Self::CastLandingRangeFactor,
        Self::CastGroundSlackCm,
        Self::DotStepMs,
        Self::ArrowReachCm,
        Self::FlySkillCooldownOn,
        Self::CastBarFromCastTime,
        Self::MagicDamageCharismaDivisor,
        Self::MagicDamageCoefficient,
        Self::MagicDamageResistOffset,
        Self::MagicDamageSpreadFactor,
        Self::MagicDamageBaseFactor,
        Self::MagicDamagePlayerDivisor,
        Self::MagicDamageWarriorDivisor,
        Self::MagicDamageCap,
        Self::MagicDamageAttackDivisor,
        Self::MagicDamageHitFactor,
        Self::MagicDamageDefenceOffset,
        Self::MagicDamageApDivisor,
        Self::LootOwnershipMs,
        Self::LootBoxLifeMs,
        Self::LootSoloGroupKeyBase,
        Self::LootPartyCoinFactor,
        Self::LootDropRateBonusOn,
        Self::LootGoldMode,
        Self::LootBoxTypeLowRollMax,
        Self::LootBoxTypeMiddleRollSpan,
        Self::LootPremiumOnlyGateOn,
        Self::LootPlayerCounterGate,
        Self::LootBoxDropTypeOn,
        Self::LootPartyDropAverageOn,
        Self::LootDropEventPercent,
        Self::LootStopFlags,
        Self::LootRangeCm,
        Self::FreezeMinMs,
        Self::FreezeMaxMs,
        Self::RegenIntervalMs,
        Self::HpRegenProcOn,
        Self::MpRegenProcOn,
        Self::LowHp10TriggerOn,
        Self::LowHp20TriggerOn,
        Self::LowHp20TriggerChance,
        Self::LowHp10TriggerChance,
        Self::MonsterRegenIntervalMs,
        Self::MonsterRegenPercent,
        Self::RewindableUpgradeRateBonusOn,
        Self::RewindablePassCouponOn,
        Self::HelperFreeDailyMinutes,
        Self::JobChangeCooldownMs,
        Self::JobChangeMinimumLevel,
        Self::PremiumSwitchCooldownMs,
        Self::BattlePoints100Price,
        Self::BattlePoints250Price,
        Self::BattlePoints500Price,
        Self::MonsterAreaHitDelayMs,
        Self::MonsterAreaWarningMs,
        Self::MonsterThrowDelayMs,
        Self::MonsterTurnWaitPercent,
        Self::MonsterRandomAreaIntervalMs,
        Self::ClanBuildingCostVersion,
        Self::ClanPremiumCash,
        Self::ClanPremiumHours,
        Self::ClanPremiumExperiencePercent,
        Self::ClanPremiumGoldPercent,
        Self::ClanPremiumBattlePoints,
        Self::ClanRefundPercent,
        Self::ClanBankGrade,
        Self::ClanBankSlots,
        Self::MarketTaxPercent,
        Self::MarketMerchantTaxPercent,
        Self::MarketTotalMax,
        Self::MarketSellerLevelMin,
        Self::MarketOrderHours,
        Self::MarketOrderLongHours,
        Self::MarketZone,
        Self::MarketClosedChannel,
        Self::MarketSalesLimitNone,
        Self::MarketSalesLimitElite,
        Self::MarketSalesLimitRoyal,
        Self::MarketSalesLimitFarm,
        Self::MarketSalesLimitCraft,
        Self::MarketSalesLimitComplete,
        Self::MarketBuyLimitNone,
        Self::MarketBuyLimitElite,
        Self::MarketBuyLimitRoyal,
        Self::MarketBuyLimitFarm,
        Self::MarketBuyLimitCraft,
        Self::MarketBuyLimitComplete,
        Self::SeasonResetDayOfMonth,
        Self::ClanBossTopLevelActionPoints,
        Self::MarketRoomMerchantTaxPercent,
    ];

    /// The `setting_key` text of the key.
    pub fn name(self) -> &'static str {
        match self {
            Self::CombatRecentDamageWindowMs => "CombatRecentDamageWindowMs",
            Self::ChannelChangeCombatWindowMs => "ChannelChangeCombatWindowMs",
            Self::GoldCarryCap => "GoldCarryCap",
            Self::LevelCap => "LevelCap",
            Self::SpawnFirstDelayMs => "SpawnFirstDelayMs",
            Self::BossUpperChannelFrom => "BossUpperChannelFrom",
            Self::BossUpperChannelRollMax => "BossUpperChannelRollMax",
            Self::BossUpperChannelPassMax => "BossUpperChannelPassMax",
            Self::NpcMoveBroadcastIntervalMs => "NpcMoveBroadcastIntervalMs",
            Self::AiScanIntervalMs => "AiScanIntervalMs",
            Self::AiKeepHarderHitPercent => "AiKeepHarderHitPercent",
            Self::AiKeepFartherStrikerPercent => "AiKeepFartherStrikerPercent",
            Self::AiKeepLowerDefencePercent => "AiKeepLowerDefencePercent",
            Self::AiLeashCm => "AiLeashCm",
            Self::AiActivityMarginCm => "AiActivityMarginCm",
            Self::NpcInteractionRangeCm => "NpcInteractionRangeCm",
            Self::ExternalTitleBonusesOn => "ExternalTitleBonusesOn",
            Self::GmBasicAttackDamage => "GmBasicAttackDamage",
            Self::MagicDamageFormula => "MagicDamageFormula",
            Self::RogueType2SkillVariant => "RogueType2SkillVariant",
            Self::DamageSpreadFactor => "DamageSpreadFactor",
            Self::ReducedSpreadFactor => "ReducedSpreadFactor",
            Self::ArrowCriticalMinFactor => "ArrowCriticalMinFactor",
            Self::ArrowCriticalMaxFactor => "ArrowCriticalMaxFactor",
            Self::DungeonMonsterBonusOn => "DungeonMonsterBonusOn",
            Self::ChanceDamageBonusOn => "ChanceDamageBonusOn",
            Self::MonsterWeaponMitigationOn => "MonsterWeaponMitigationOn",
            Self::RuneCriticalCooldownMs => "RuneCriticalCooldownMs",
            Self::ItemTriggerCooldownMs => "ItemTriggerCooldownMs",
            Self::ItemTriggerSpellCountOn => "ItemTriggerSpellCountOn",
            Self::RuneCriticalBonusPercent => "RuneCriticalBonusPercent",
            Self::PriestTargetBonusOn => "PriestTargetBonusOn",
            Self::PriestTargetIntThreshold => "PriestTargetIntThreshold",
            Self::PriestTargetBonusPercent => "PriestTargetBonusPercent",
            Self::SpecialDamageModeDamage => "SpecialDamageModeDamage",
            Self::ManaBurnCap => "ManaBurnCap",
            Self::SpecialDamageMode => "SpecialDamageMode",
            Self::SpecialDamageModeKind => "SpecialDamageModeKind",
            Self::ArrowCriticalChancePercent => "ArrowCriticalChancePercent",
            Self::Type1SpreadOff => "Type1SpreadOff",
            Self::Type2SpreadOff => "Type2SpreadOff",
            Self::AttackTriggerHookOff => "AttackTriggerHookOff",
            Self::DefendTriggerHookOff => "DefendTriggerHookOff",
            Self::PassiveReductionsOff => "PassiveReductionsOff",
            Self::SwingIntervalToleranceMs => "SwingIntervalToleranceMs",
            Self::MonsterHitAttackFactor => "MonsterHitAttackFactor",
            Self::MonsterHitDefenceOffset => "MonsterHitDefenceOffset",
            Self::MonsterHitBaseFactor => "MonsterHitBaseFactor",
            Self::MonsterHitSpreadFactor => "MonsterHitSpreadFactor",
            Self::MonsterHitGreatPercent => "MonsterHitGreatPercent",
            Self::MonsterHitMinimumDamage => "MonsterHitMinimumDamage",
            Self::DeathExpLossPercent => "DeathExpLossPercent",
            Self::SameVictimKillLimit => "SameVictimKillLimit",
            Self::CastAnchorToleranceCm => "CastAnchorToleranceCm",
            Self::CastTimeLenientPercent => "CastTimeLenientPercent",
            Self::CastOpenTimeoutExtraMs => "CastOpenTimeoutExtraMs",
            Self::CooldownGracePercent => "CooldownGracePercent",
            Self::CastLandingRangeFactor => "CastLandingRangeFactor",
            Self::CastGroundSlackCm => "CastGroundSlackCm",
            Self::DotStepMs => "DotStepMs",
            Self::ArrowReachCm => "ArrowReachCm",
            Self::FlySkillCooldownOn => "FlySkillCooldownOn",
            Self::CastBarFromCastTime => "CastBarFromCastTime",
            Self::MagicDamageCharismaDivisor => "MagicDamageCharismaDivisor",
            Self::MagicDamageCoefficient => "MagicDamageCoefficient",
            Self::MagicDamageResistOffset => "MagicDamageResistOffset",
            Self::MagicDamageSpreadFactor => "MagicDamageSpreadFactor",
            Self::MagicDamageBaseFactor => "MagicDamageBaseFactor",
            Self::MagicDamagePlayerDivisor => "MagicDamagePlayerDivisor",
            Self::MagicDamageWarriorDivisor => "MagicDamageWarriorDivisor",
            Self::MagicDamageCap => "MagicDamageCap",
            Self::MagicDamageAttackDivisor => "MagicDamageAttackDivisor",
            Self::MagicDamageHitFactor => "MagicDamageHitFactor",
            Self::MagicDamageDefenceOffset => "MagicDamageDefenceOffset",
            Self::MagicDamageApDivisor => "MagicDamageApDivisor",
            Self::LootOwnershipMs => "LootOwnershipMs",
            Self::LootBoxLifeMs => "LootBoxLifeMs",
            Self::LootSoloGroupKeyBase => "LootSoloGroupKeyBase",
            Self::LootPartyCoinFactor => "LootPartyCoinFactor",
            Self::LootDropRateBonusOn => "LootDropRateBonusOn",
            Self::LootGoldMode => "LootGoldMode",
            Self::LootBoxTypeLowRollMax => "LootBoxTypeLowRollMax",
            Self::LootBoxTypeMiddleRollSpan => "LootBoxTypeMiddleRollSpan",
            Self::LootPremiumOnlyGateOn => "LootPremiumOnlyGateOn",
            Self::LootPlayerCounterGate => "LootPlayerCounterGate",
            Self::LootBoxDropTypeOn => "LootBoxDropTypeOn",
            Self::LootPartyDropAverageOn => "LootPartyDropAverageOn",
            Self::LootDropEventPercent => "LootDropEventPercent",
            Self::LootStopFlags => "LootStopFlags",
            Self::LootRangeCm => "LootRangeCm",
            Self::FreezeMinMs => "FreezeMinMs",
            Self::FreezeMaxMs => "FreezeMaxMs",
            Self::RegenIntervalMs => "RegenIntervalMs",
            Self::HpRegenProcOn => "HpRegenProcOn",
            Self::MpRegenProcOn => "MpRegenProcOn",
            Self::LowHp10TriggerOn => "LowHp10TriggerOn",
            Self::LowHp20TriggerOn => "LowHp20TriggerOn",
            Self::LowHp20TriggerChance => "LowHp20TriggerChance",
            Self::LowHp10TriggerChance => "LowHp10TriggerChance",
            Self::MonsterRegenIntervalMs => "MonsterRegenIntervalMs",
            Self::MonsterRegenPercent => "MonsterRegenPercent",
            Self::RewindableUpgradeRateBonusOn => "RewindableUpgradeRateBonusOn",
            Self::RewindablePassCouponOn => "RewindablePassCouponOn",
            Self::HelperFreeDailyMinutes => "HelperFreeDailyMinutes",
            Self::JobChangeCooldownMs => "JobChangeCooldownMs",
            Self::JobChangeMinimumLevel => "JobChangeMinimumLevel",
            Self::PremiumSwitchCooldownMs => "PremiumSwitchCooldownMs",
            Self::BattlePoints100Price => "BattlePoints100Price",
            Self::BattlePoints250Price => "BattlePoints250Price",
            Self::BattlePoints500Price => "BattlePoints500Price",
            Self::MonsterAreaHitDelayMs => "MonsterAreaHitDelayMs",
            Self::MonsterAreaWarningMs => "MonsterAreaWarningMs",
            Self::MonsterThrowDelayMs => "MonsterThrowDelayMs",
            Self::MonsterTurnWaitPercent => "MonsterTurnWaitPercent",
            Self::MonsterRandomAreaIntervalMs => "MonsterRandomAreaIntervalMs",
            Self::ClanBuildingCostVersion => "ClanBuildingCostVersion",
            Self::ClanPremiumCash => "ClanPremiumCash",
            Self::ClanPremiumHours => "ClanPremiumHours",
            Self::ClanPremiumExperiencePercent => "ClanPremiumExperiencePercent",
            Self::ClanPremiumGoldPercent => "ClanPremiumGoldPercent",
            Self::ClanPremiumBattlePoints => "ClanPremiumBattlePoints",
            Self::ClanRefundPercent => "ClanRefundPercent",
            Self::ClanBankGrade => "ClanBankGrade",
            Self::ClanBankSlots => "ClanBankSlots",
            Self::MarketTaxPercent => "MarketTaxPercent",
            Self::MarketMerchantTaxPercent => "MarketMerchantTaxPercent",
            Self::MarketTotalMax => "MarketTotalMax",
            Self::MarketSellerLevelMin => "MarketSellerLevelMin",
            Self::MarketOrderHours => "MarketOrderHours",
            Self::MarketOrderLongHours => "MarketOrderLongHours",
            Self::MarketZone => "MarketZone",
            Self::MarketClosedChannel => "MarketClosedChannel",
            Self::MarketSalesLimitNone => "MarketSalesLimitNone",
            Self::MarketSalesLimitElite => "MarketSalesLimitElite",
            Self::MarketSalesLimitRoyal => "MarketSalesLimitRoyal",
            Self::MarketSalesLimitFarm => "MarketSalesLimitFarm",
            Self::MarketSalesLimitCraft => "MarketSalesLimitCraft",
            Self::MarketSalesLimitComplete => "MarketSalesLimitComplete",
            Self::MarketBuyLimitNone => "MarketBuyLimitNone",
            Self::MarketBuyLimitElite => "MarketBuyLimitElite",
            Self::MarketBuyLimitRoyal => "MarketBuyLimitRoyal",
            Self::MarketBuyLimitFarm => "MarketBuyLimitFarm",
            Self::MarketBuyLimitCraft => "MarketBuyLimitCraft",
            Self::MarketBuyLimitComplete => "MarketBuyLimitComplete",
            Self::SeasonResetDayOfMonth => "SeasonResetDayOfMonth",
            Self::ClanBossTopLevelActionPoints => "ClanBossTopLevelActionPoints",
            Self::MarketRoomMerchantTaxPercent => "MarketRoomMerchantTaxPercent",
        }
    }

    /// The key of a `setting_key` text, if the code knows it.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == text)
    }
}

impl fmt::Display for MechanicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}
