//! The Kill Coin of the lucky draw (Phase 11 events, work package D).
//!
//! **Official** (PN 10.0.6, 17 May 2025, <https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes>):
//! the coin is a material for the lucky draw; it is got by killing the other nation on the Death Valley map; each
//! kill gives 1; it drops only while a lucky draw is active; in a party one has to be near the party members to get
//! it; it cannot be traded (the item's own data). PN 11.0.0 made the coins timed: they are deleted some time after the
//! draw ends (the item's duration; how long is not published). The recorded 21:00 draw asks 50 of them.
//!
//! **Ours** (`guessed`, `docs/phase-8/guessed-values.md`, section "Lucky draw"): a kill counts when the same-victim
//! limit rewards it, as every other PvP reward; "while a lucky draw is active" is a lucky draw event in the running
//! events the instance knows (a round sells tickets as long as its event runs); the coin goes to the killer and to
//! each living party member here within the party range of the victim, `EventKillCoinsPerKill` each. Not built: the
//! morning draw's rule that only the central region of Death Valley gives coins (PN 12.0.0 item 19): no draw of the
//! official calendar is a morning one today, and the bounds of the central region are not known.

use std::time::Instant;

use ro_content::event::definition::EventModuleKind;
use ro_content::{EventSettingKey, EventSettings, Nation};
use ro_util::{ItemId, ZoneId};

use super::message::StatusLine;

/// The Kill Coin as the settings name it (`EventKillCoinItem`, `EventKillCoinZone`, `EventKillCoinsPerKill`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KillCoin {
    /// The item.
    pub item: ItemId,
    /// The zone whose kills give it.
    pub zone: ZoneId,
    /// Pieces of one kill for each taker, above 0.
    pub pieces: u32,
}

impl KillCoin {
    /// The coin of `settings`; `None` = switched off (item or pieces 0).
    pub fn of(settings: &EventSettings) -> Option<Self> {
        let item = i32::try_from(settings.count(EventSettingKey::EventKillCoinItem))
            .ok()
            .filter(|item| *item > 0)?;
        let zone = i32::try_from(settings.count(EventSettingKey::EventKillCoinZone)).ok()?;
        let pieces = u32::try_from(settings.count(EventSettingKey::EventKillCoinsPerKill))
            .ok()
            .filter(|pieces| *pieces > 0)?;
        Some(Self {
            item: ItemId(item),
            zone: ZoneId(zone),
            pieces,
        })
    }

    /// Whether a rewarded kill in `zone` of a player of `victim`'s nation by one of `killer`'s gives coins, with the
    /// running events `status` at `now`.
    pub fn is_earned(
        &self,
        zone: ZoneId,
        killer: Nation,
        victim: Nation,
        status: &[StatusLine],
        now: Instant,
    ) -> bool {
        zone == self.zone && killer != victim && lucky_draw_runs(status, now)
    }
}

/// Whether a lucky draw runs: its event is among the running ones and its end has not come.
pub fn lucky_draw_runs(status: &[StatusLine], now: Instant) -> bool {
    status.iter().any(|line| {
        line.module == EventModuleKind::LuckyDraw && line.ends.is_none_or(|ends| ends > now)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use std::time::Duration;

    use ro_db::EventRunId;
    use ro_util::EventId;

    use super::*;

    const DEATH_VALLEY: ZoneId = ZoneId(6_000);

    fn line(module: EventModuleKind, ends: Option<Instant>) -> StatusLine {
        StatusLine {
            event: EventId(-7),
            name: "Lucky Draw".to_owned(),
            zone: None,
            ends,
            module,
            run: EventRunId(1),
            is_listed: true,
        }
    }

    #[test]
    fn the_seeded_coin_is_one_kill_coin_per_kill_in_death_valley() {
        let coin = KillCoin::of(&EventSettings::seeded()).unwrap();
        assert_eq!(
            coin,
            KillCoin {
                item: ItemId(508_210_007),
                zone: DEATH_VALLEY,
                pieces: 1,
            }
        );
        let off = EventSettings::seeded().with(EventSettingKey::EventKillCoinItem, 0);
        assert_eq!(KillCoin::of(&off), None);
        let none = EventSettings::seeded().with(EventSettingKey::EventKillCoinsPerKill, 0);
        assert_eq!(KillCoin::of(&none), None);
    }

    /// PN 10.0.6: the other nation, on the Death Valley map, only while a lucky draw is active.
    #[test]
    fn only_an_enemy_kill_in_death_valley_during_a_draw_gives_coins() {
        let coin = KillCoin::of(&EventSettings::seeded()).unwrap();
        let now = Instant::now();
        let later = now.checked_add(Duration::from_secs(60)).unwrap();
        let draw = [line(EventModuleKind::LuckyDraw, Some(later))];
        let earned = |zone, killer, victim, status: &[StatusLine]| {
            coin.is_earned(zone, killer, victim, status, now)
        };
        assert!(earned(DEATH_VALLEY, Nation::Karus, Nation::Elmorad, &draw));
        assert!(earned(DEATH_VALLEY, Nation::Elmorad, Nation::Karus, &draw));
        assert!(!earned(DEATH_VALLEY, Nation::Karus, Nation::Karus, &draw));
        assert!(!earned(
            ZoneId(7_000),
            Nation::Karus,
            Nation::Elmorad,
            &draw
        ));
        assert!(!earned(DEATH_VALLEY, Nation::Karus, Nation::Elmorad, &[]));
        let other = [line(EventModuleKind::BossTime, None)];
        assert!(!earned(
            DEATH_VALLEY,
            Nation::Karus,
            Nation::Elmorad,
            &other
        ));
        let over = [line(EventModuleKind::LuckyDraw, Some(now))];
        assert!(!earned(DEATH_VALLEY, Nation::Karus, Nation::Elmorad, &over));
        let open_ended = [line(EventModuleKind::LuckyDraw, None)];
        assert!(earned(
            DEATH_VALLEY,
            Nation::Karus,
            Nation::Elmorad,
            &open_ended
        ));
    }
}
