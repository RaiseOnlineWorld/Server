//! Gate 3 of the drop generator (`LootPlayerCounterGate`, 36000 s): a running player helper gets nothing
//! once it ran 10 hours in the daily period (Phase 4 Task 33; the looter fields are inferred).
//!
//! Official (patch notes 9.2.0, P9-402): "ROW Assistant usage has been limited. After 10 hours, nothing can be
//! obtained from the boxes." and "If the user who dealt the most damage to the creature has reached the limit,
//! all party players cannot benefit from the boxes." and "Expired users can continue to benefit from the boxes
//! when they turn off ROW Assistant and attack." The generator reads the gate of the box's owner, and the owner
//! of a party's kill is its member with the most own damage (`loot::owner` mode 0), so the party rule follows.

use glam::Vec3;
use ro_content::ChannelRule;
use ro_db::AccountPremium;
use ro_game::effect::Effect;
use ro_game::helper::HelperRpc;
use ro_game::npc::NpcKey;
use ro_game::premium::Premiums;
use ro_game::unit::{PlayerId, UnitRef};
use ro_util::Clock;

use super::flow::kill;
use super::party::{PARTY, mate, party_of};
use super::{content, harness, the_box};
use crate::remote::Harness;

/// `EPremiumType::FarmPremium`.
const FARM: i16 = 3;
/// The value of the setting in the test content.
const GATE_S: u32 = 36_000;
/// The level of the party's second member.
const MATE_LEVEL: i32 = 10;

/// A channel whose rule allows the helper.
fn helper_channel() -> ro_content::test_support::ContentBuilder {
    let zone = ro_util::ZoneId(super::common::DORION);
    let rule = ChannelRule {
        is_row_enable: true,
        is_crafting_disabled: false,
        is_fishing_disabled: false,
        is_all_drop_disabled: false,
        is_item_drop_disabled: false,
        is_gold_drop_disabled: false,
    };
    content(|b| b.channel_rule(zone, 1, rule))
}

/// The viewer gets a premium and the time of one Magic Puppet (there is none for free), and starts its
/// helper.
fn start_helper(h: &mut Harness) {
    let viewer = h.viewer;
    let now = jiff::Timestamp::from_millisecond(h.clock.unix_millis()).unwrap();
    let premium = AccountPremium {
        premium_type: FARM,
        active_server: 0,
        expires_at: now
            .checked_add(jiff::SignedDuration::from_hours(9))
            .unwrap(),
        is_active: true,
    };
    h.instance.player_mut(viewer).unwrap().premiums = Premiums::from_stored(
        &[premium],
        now.as_second(),
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    let bought = &mut h.instance.player_mut(viewer).unwrap().helper.magic_puppet;
    bought.bought_s = 7 * 3_600;
    h.instance.helper_request(viewer, HelperRpc::Start(true));
    assert!(h.instance.helper_runs(viewer), "vacuum guard: it starts");
}

#[tokio::test]
async fn a_running_helper_drops_nothing_after_ten_hours() {
    for (runs, used_today_s, boxes) in [
        (true, GATE_S, 1),
        (true, GATE_S + 1, 0),
        // The player hunts itself.
        (false, GATE_S + 1, 1),
    ] {
        let (mut h, npc, _jobs) = harness(helper_channel()).await;
        let viewer = h.viewer;
        start_helper(&mut h);
        if !runs {
            // The official 10 s between a start and a stop (P9-185).
            super::later(&mut h, std::time::Duration::from_secs(10));
            h.instance.helper_request(viewer, HelperRpc::Start(false));
        }
        h.instance.player_mut(viewer).unwrap().helper.used_today_s = used_today_s;
        kill(&mut h, npc);
        assert_eq!(
            h.instance.loot_boxes().count(),
            boxes,
            "runs {runs}, {used_today_s} s"
        );
    }
}

/// `amount` damage of player `from` on the monster `npc`.
fn hit(h: &mut Harness, from: PlayerId, npc: NpcKey, amount: i32) {
    let mut effects = vec![Effect::Damage {
        from: UnitRef::Player(from),
        to: UnitRef::Npc(npc),
        amount,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }];
    h.instance.apply(&mut effects);
    h.ack();
}

/// P9-402 (patch notes 9.2.0): a party whose top damager runs its helper past the 10 hours gets no box, even
/// though its other member is under no limit; a party whose top damager is under no limit gets its box, even
/// though another member is past it.
#[tokio::test]
async fn a_party_gets_no_box_when_its_top_damager_is_past_the_helper_limit() {
    for (helper_is_top, boxes) in [(true, 0), (false, 1)] {
        let (mut h, npc, _jobs) = harness(helper_channel()).await;
        let viewer = h.viewer;
        let other = mate(&mut h, Vec3::Y * 200.0, MATE_LEVEL);
        party_of(&mut h, &[viewer, other]);
        start_helper(&mut h);
        h.instance.player_mut(viewer).unwrap().helper.used_today_s = GATE_S + 1;
        let health = h.instance.npc(npc).unwrap().unit.health;
        assert!(health >= 4, "vacuum guard: two hits, {health}");
        let small = health / 4;
        // The smaller share first, so the larger one kills.
        let (first, second) = if helper_is_top {
            (other, viewer)
        } else {
            (viewer, other)
        };
        hit(&mut h, first, npc, small);
        hit(&mut h, second, npc, health - small);
        assert_eq!(
            h.instance.loot_boxes().count(),
            boxes,
            "the helper's player is the top damager: {helper_is_top}"
        );
        if boxes == 1 {
            let (_, bx) = the_box(&h);
            assert_eq!(bx.owner, Some(other), "the top damager owns it");
            assert_eq!(bx.owner_party, PARTY.0);
            assert!(bx.loot_list.contains(&viewer), "the whole party loots");
        }
    }
}
