//! The same-pass stun (K177; final review A I-1's optional re-check): compute judges a basic swing
//! or a cast on a free unit (Task 24's first gate, Task 25's gate 3); a stun that lands on the unit
//! earlier in the same apply pass makes the swing or the cast's landing land nothing, as the
//! official server, which handles the requests one after the other, would refuse it then.

use ro_content::MagicId;
use ro_game::buff::BuffType;
use ro_game::combat::{DamageOutcome, HitBand, SwingHit};
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_util::Clock;

use crate::flow::Buffs;
use crate::harness::{CASTING, capture_logs, on_self};
use crate::skills;

/// The damage of the test swing, far below the monster's HP.
const DAMAGE: i32 = 50;

/// A landed basic swing of the caster at the monster dealing [`DAMAGE`] (the outcome compute would
/// have planned), on the caster's current streams.
fn swing(b: &Buffs) -> Effect {
    let outcome = DamageOutcome {
        damage: DAMAGE,
        band: Some(HitBand::Success),
        refusal: None,
        drains: ro_game::combat::elemental::Drains::default(),
        side: ro_game::combat::damage::SideEffects::default(),
        mage_magic: false,
    };
    let streams = b.unit().streams;
    Effect::BasicSwing {
        attacker: b.p,
        target: Some(UnitRef::Npc(b.w.npc)),
        at: b.w.clock.now(),
        interval: crate::world::UNARMED,
        hit: Some(SwingHit {
            outcome,
            streams,
            before: streams,
        }),
    }
}

#[test]
fn a_swing_of_a_player_stunned_earlier_in_the_pass_lands_nothing() {
    let monster = |b: &Buffs| b.w.unit(UnitRef::Npc(b.w.npc)).health;
    // Vacuum guard: alone, the swing lands and uses the slot.
    let mut b = Buffs::new();
    let before = monster(&b);
    let request = swing(&b);
    b.w.apply(vec![request]);
    assert!(monster(&b) < before, "vacuum guard: the swing lands");
    assert!(b.unit().combat.last_basic_hit_at.is_some());

    let mut b = Buffs::new();
    let before = monster(&b);
    let me = b.me();
    let stun = b.buff_effect(me, skills::STUN_47);
    let request = swing(&b);
    b.w.apply(vec![stun, request]);
    assert!(
        b.unit().is_frozen(b.w.clock.now()),
        "vacuum guard: stunned first"
    );
    assert_eq!(
        monster(&b),
        before,
        "the stunned player's swing lands nothing"
    );
    assert_eq!(b.unit().combat.last_basic_hit_at, None, "and uses no slot");
}

/// K282: a blinded player makes no basic attack: a swing judged before a blind of the same pass lands nothing
/// and uses no slot, as a stunned player's.
#[test]
fn a_swing_of_a_player_blinded_earlier_in_the_pass_lands_nothing() {
    let monster = |b: &Buffs| b.w.unit(UnitRef::Npc(b.w.npc)).health;
    let mut b = Buffs::new();
    let before = monster(&b);
    let blind = Effect::ApplyBuff {
        to: b.me(),
        buff: ro_game::buff::Buff {
            magic: MagicId(1),
            kind: BuffType::BLIND,
            ends_at: b.w.clock.now() + std::time::Duration::from_secs(2),
            caster: UnitRef::Npc(b.w.npc),
            applied: ro_game::buff::AppliedAmounts::default(),
            debuff: true,
            speed_percent: 100,
        },
    };
    let request = swing(&b);
    b.w.apply(vec![blind, request]);
    assert!(
        b.unit().is_blinded(b.w.clock.now()),
        "vacuum guard: blinded first"
    );
    assert_eq!(
        monster(&b),
        before,
        "the blinded player's swing lands nothing"
    );
    assert_eq!(b.unit().combat.last_basic_hit_at, None, "and uses no slot");
}

/// The MP the test landing charges: the test Shelter is free (`crate::skills`), so the landing is
/// given a cost and a cooldown, which the refusal must leave untouched.
const MANA: i32 = 10;
/// The test landing's cooldown.
const COOLDOWN: std::time::Duration = std::time::Duration::from_secs(5);

/// The effects of the caster's self cast of Shelter as compute plans them, its landing given
/// [`MANA`] and a [`COOLDOWN`] stamp; how many landings they hold.
fn cast(b: &Buffs) -> (Vec<Effect>, usize) {
    let mut effects = {
        let view = b.w.instance.view();
        let placed = b.w.instance.player(b.p).unwrap();
        ro_game::magic::on_cast(
            &view,
            b.p,
            placed,
            &on_self(CASTING, skills::SHELTER),
            b.now(),
        )
    };
    let mut landings = 0;
    for effect in &mut effects {
        if let Effect::CastLanding(landing) = effect {
            landings += 1;
            landing.mana_cost = MANA;
            landing.effects.push(Effect::StartCooldown {
                unit: landing.caster,
                magic: landing.magic,
                until: landing.at + COOLDOWN,
            });
        }
    }
    (effects, landings)
}

#[test]
fn a_landing_of_a_caster_stunned_earlier_in_the_pass_lands_nothing() {
    let shelter = MagicId(skills::SHELTER);
    // Vacuum guard: alone, the landing lands Shelter, charges the MP and starts the cooldown.
    let mut b = Buffs::new();
    let mana = b.unit().mana;
    let (effects, landings) = cast(&b);
    assert_eq!(landings, 1, "vacuum guard: compute planned a landing");
    b.w.apply(effects);
    assert!(
        b.unit().buffs.get(BuffType::DEFENCE).is_some(),
        "vacuum guard: Shelter landed"
    );
    assert_eq!(b.unit().mana, mana - MANA, "vacuum guard: charged");
    assert!(
        b.unit()
            .combat
            .cooldowns
            .until(shelter, b.w.clock.now())
            .is_some(),
        "vacuum guard: the cooldown started"
    );

    let mut b = Buffs::new();
    let mana = b.unit().mana;
    let (effects, landings) = cast(&b);
    assert_eq!(landings, 1, "compute judged a free caster");
    let me = b.me();
    let mut pass = vec![b.buff_effect(me, skills::STUN_47)];
    pass.extend(effects);
    let (logs, guard) = capture_logs();
    b.w.apply(pass);
    drop(guard);
    assert!(
        b.unit().is_frozen(b.w.clock.now()),
        "vacuum guard: stunned first"
    );
    assert!(
        b.unit().buffs.get(BuffType::DEFENCE).is_none(),
        "the stunned caster's landing lands nothing"
    );
    assert_eq!(b.unit().mana, mana, "no cost");
    assert!(b.unit().combat.cooldowns.is_empty(), "no cooldown stamped");
    // The refusal answers the client with s2c 0x20 (`refuse_landing`; the sim's player has no
    // connection, so its log line stands for the record).
    let refused = logs.lines("DEBUG", "cast landing refused at apply");
    assert_eq!(refused.len(), 1, "{}", logs.text());
    assert!(refused[0].contains("CannotAct"), "{}", refused[0]);
}
