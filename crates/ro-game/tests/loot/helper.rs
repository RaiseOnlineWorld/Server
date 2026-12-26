//! Gate 3 of the drop generator (`LootPlayerCounterGate`, 36000 s): a running player helper gets nothing
//! once it ran 10 hours in the daily period (Phase 4 Task 33; the looter fields are inferred).

use ro_content::ChannelRule;
use ro_db::AccountPremium;
use ro_game::helper::HelperRpc;
use ro_game::premium::Premiums;
use ro_util::Clock;

use super::flow::kill;
use super::{content, harness};

/// `EPremiumType::FarmPremium`.
const FARM: i16 = 3;
/// The value of the setting in the test content.
const GATE_S: u32 = 36_000;

#[tokio::test]
async fn a_running_helper_drops_nothing_after_ten_hours() {
    for (runs, used_today_s, boxes) in [
        (true, GATE_S, 1),
        (true, GATE_S + 1, 0),
        // The player hunts itself.
        (false, GATE_S + 1, 1),
    ] {
        let zone = ro_util::ZoneId(super::common::DORION);
        let rule = ChannelRule {
            is_row_enable: true,
            is_crafting_disabled: false,
            is_fishing_disabled: false,
            is_all_drop_disabled: false,
            is_item_drop_disabled: false,
            is_gold_drop_disabled: false,
        };
        let (mut h, npc, _jobs) = harness(content(|b| b.channel_rule(zone, 1, rule))).await;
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
        // The time of one Magic Puppet: there is none for free.
        let bought = &mut h.instance.player_mut(viewer).unwrap().helper.magic_puppet;
        bought.bought_s = 7 * 3_600;
        h.instance.helper_request(viewer, HelperRpc::Start(true));
        assert!(h.instance.helper_runs(viewer), "vacuum guard: it starts");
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
