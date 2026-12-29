//! The ranking of a zone (Phase 7 Task 25; RE 7-20 in `docs/phase-7/re-events.md`): what the ranking window
//! shows. The battle points a player won by killing players in this zone since the last reset, with its kills and
//! deaths.
//!
//! **It lives in the instance.** The client's own server half asks its game state for it
//! (`SocialGameState.GetPlayerRankSortArray`), so every channel has a ranking of its own and nothing of it is
//! stored: a restart begins a new one. It is not the season ([`crate::world::ranking`]): the row carries
//! `m_iLoyaltyDaily`, the zone, kills and deaths.
//!
//! `guessed`: that it begins again with the daily reset (the name of the points), that only points a kill gave
//! count, that a loss takes none away, and the length of the lists.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_content::Nation;
use ro_protocol::FString;
use ro_protocol::enums::EZoneRankWindowType;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::UserRanking;
use ro_util::{CharacterId, ClanId, ZoneId};

use crate::game_day::{DAILY_RESET_MINUTE_UTC, GameDay, game_day};
use crate::player::Player;

/// The places a list shows for each nation (`guessed`: the client takes any number).
pub const LIST_PLACES: usize = 100;

/// What a player asks of the rankings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankingRpc {
    /// `Server_GetPlayerRanking(rankType, bIsBowlRanking)` of the controller.
    Window {
        /// Which window asks.
        window: EZoneRankWindowType,
        /// The ranking of the bowl alone.
        is_bowl: bool,
    },
    /// `ServerGetPlayerRank()` of the `SocialSystemComponent`.
    Rank,
    /// `Server_RankReset()`: a game master starts the ranking of the zone again.
    Reset,
}

/// What `m_bEventRoom` says outside an event room (RE 3daca1a05; `guessed`: the 0x31 block says none with -1).
pub const NO_EVENT_ROOM: i32 = 0;

/// Who a line is about, as it was at its last kill or death.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedPlayer {
    /// The character.
    pub character: CharacterId,
    /// Its connection id, the session slot (`session_idx`) it holds in the instance: the row's `m_socketID`
    /// (RE 3daca1a05, P9-497), which is not the character id.
    pub connection: u32,
    /// The number of the event room it is in; [`NO_EVENT_ROOM`] outside one (`m_bEventRoom`).
    pub event_room: i32,
    /// Its name.
    pub name: String,
    /// Its nation.
    pub nation: Nation,
    /// `EPlayerClass`.
    pub class: u8,
    /// Its clan, number and name; `None` = it is in none (P9-498).
    pub clan: Option<(ClanId, String)>,
}

impl RankedPlayer {
    /// The line's view of `player`: the clan is the one its instance was last told of.
    pub fn of(player: &Player) -> Self {
        Self {
            character: player.character,
            connection: player.session.session_idx,
            event_room: player.room.map_or(NO_EVENT_ROOM, |seat| seat.key.room),
            name: player.name.clone(),
            nation: player.nation,
            class: u8::from(player.class),
            clan: player.clan.as_ref().map(|tag| (tag.id, tag.name.clone())),
        }
    }
}

#[derive(Debug, Clone)]
struct Line {
    who: RankedPlayer,
    points: i64,
    kills: u32,
    deaths: u32,
}

/// The ranking of one instance.
#[derive(Debug, Clone, Default)]
pub struct ZoneRanking {
    /// The day it belongs to; `None` = nothing happened yet.
    day: Option<GameDay>,
    lines: BTreeMap<CharacterId, Line>,
}

impl ZoneRanking {
    /// A new day begins an empty ranking. A clock that steps back does not.
    fn open(&mut self, now: Timestamp) {
        let today = game_day(now, DAILY_RESET_MINUTE_UTC);
        if self.day.is_none_or(|day| day < today) {
            self.lines.clear();
            self.day = Some(today);
        }
    }

    fn line(&mut self, who: RankedPlayer) -> &mut Line {
        let line = self.lines.entry(who.character).or_insert_with(|| Line {
            who: who.clone(),
            points: 0,
            kills: 0,
            deaths: 0,
        });
        line.who = who;
        line
    }

    /// `killer` killed `victim` and won `points`.
    pub fn killed(
        &mut self,
        killer: RankedPlayer,
        victim: RankedPlayer,
        points: i64,
        now: Timestamp,
    ) {
        self.open(now);
        let line = self.line(killer);
        line.points = line.points.saturating_add(points.max(0));
        line.kills = line.kills.saturating_add(1);
        let line = self.line(victim);
        line.deaths = line.deaths.saturating_add(1);
    }

    /// A game master starts it again.
    pub fn reset(&mut self) {
        self.lines.clear();
    }

    /// The players of `nation` with points, best first: more points, then the lower character id.
    fn order(&self, nation: Nation) -> Vec<&Line> {
        let mut order: Vec<&Line> = self
            .lines
            .values()
            .filter(|line| line.who.nation == nation && line.points > 0)
            .collect();
        order.sort_by_key(|line| (Reverse(line.points), line.who.character));
        order
    }

    /// What `asker` of `nation` reads in `zone` at `now`.
    pub fn view(
        &mut self,
        asker: CharacterId,
        nation: Nation,
        zone: ZoneId,
        now: Timestamp,
    ) -> RankingView {
        self.open(now);
        let own_place = self
            .order(nation)
            .iter()
            .position(|line| line.who.character == asker)
            .and_then(|at| i32::try_from(at).ok())
            .map_or(0, |at| at.saturating_add(1));
        let list = |nation| {
            self.order(nation)
                .into_iter()
                .take(LIST_PLACES)
                .map(|line| line.row(zone))
                .collect()
        };
        let today = game_day(now, DAILY_RESET_MINUTE_UTC);
        RankingView {
            own_place,
            protean: list(Nation::Elmorad),
            lunaskar: list(Nation::Karus),
            resets_at: GameDay(today.0.saturating_add(1)).starts_at(DAILY_RESET_MINUTE_UTC),
        }
    }
}

impl Line {
    fn row(&self, zone: ZoneId) -> UserRanking {
        let wire = |number: u32| i32::try_from(number).unwrap_or(i32::MAX);
        UserRanking {
            // A slot beyond the wire's range names no connection; the window does not read it.
            m_socket_id: i32::try_from(self.who.connection).unwrap_or(0),
            player_name: FString::new(&self.who.name),
            m_b_event_room: self.who.event_room,
            m_b_zone: zone.0,
            m_b_nation: u8::from(self.who.nation),
            m_class: self.who.class,
            // Without a clan: 0 and an empty name, which the window shows as none (catalog `USER_RANKING`).
            m_clan_id: self.who.clan.as_ref().map_or(0, |(id, _)| id.0),
            m_clan_name: FString::new(self.who.clan.as_ref().map_or("", |(_, name)| name.as_str())),
            m_i_loyalty_daily: i32::try_from(self.points).unwrap_or(i32::MAX),
            // The premium's part is in `m_iLoyaltyDaily` already (`guessed`, catalog `USER_RANKING`).
            m_i_loyalty_premium_bonus: 0,
            m_kill_count: wire(self.kills),
            m_death_count: wire(self.deaths),
        }
    }
}

/// The two lists for one player.
#[derive(Debug, Clone, PartialEq)]
pub struct RankingView {
    /// Its place in its nation, from 1; 0 = none.
    pub own_place: i32,
    /// The Protean list.
    pub protean: Vec<UserRanking>,
    /// The Lunaskar list.
    pub lunaskar: Vec<UserRanking>,
    /// When the ranking starts again.
    pub resets_at: Timestamp,
}

impl RankingView {
    /// A view without a line, for a ranking this server does not have.
    pub fn empty() -> Self {
        Self {
            own_place: 0,
            protean: Vec::new(),
            lunaskar: Vec::new(),
            resets_at: Timestamp::UNIX_EPOCH,
        }
    }

    /// Unix seconds as the wire's double; the window shows no time for 0.
    #[allow(
        clippy::cast_precision_loss,
        reason = "every second of the calendar is far below 2^53"
    )]
    fn reset_seconds(&self) -> f64 {
        self.resets_at.as_second() as f64
    }

    /// `Client_GetPlayerRanking`. The window fills its lists only when it is told to refresh.
    pub fn window(self, window: EZoneRankWindowType) -> pc::ClientGetPlayerRankingParams {
        pc::ClientGetPlayerRankingParams {
            rank_type: Some(window),
            b_is_refresh: true,
            i_self_ranking_index: Some(self.own_place),
            next_rank_reset_time: Some(self.reset_seconds()),
            protean_ranking: Some(self.protean),
            lunaskar_ranking: Some(self.lunaskar),
            spesific_ranking: Some(Vec::new()),
        }
    }

    /// `ClinetGetPlayerRank`.
    pub fn rank(self) -> social::ClinetGetPlayerRankParams {
        social::ClinetGetPlayerRankParams {
            rank: Some(self.own_place),
            next_rank_refresh_time: Some(self.reset_seconds()),
            user_ranking_human: Some(self.protean),
            user_ranking_orc: Some(self.lunaskar),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;

    const ZONE: ZoneId = ZoneId(6000);
    const HOUR: i64 = 3_600;

    /// 12:00 Turkish time of a day.
    fn noon() -> Timestamp {
        "2026-12-22T09:00:00Z".parse().unwrap()
    }

    fn player(character: i64, nation: Nation) -> RankedPlayer {
        RankedPlayer {
            character: CharacterId(character),
            // The tests below name a line by its connection; here it is the character's number.
            connection: u32::try_from(character).unwrap(),
            event_room: NO_EVENT_ROOM,
            name: format!("Player{character}"),
            nation,
            class: 101,
            clan: None,
        }
    }

    fn points(rows: &[UserRanking]) -> Vec<(i32, i32, i32, i32)> {
        rows.iter()
            .map(|row| {
                (
                    row.m_socket_id,
                    row.m_i_loyalty_daily,
                    row.m_kill_count,
                    row.m_death_count,
                )
            })
            .collect()
    }

    #[test]
    fn the_list_is_ordered_by_points_and_equal_points_by_id() {
        let mut ranking = ZoneRanking::default();
        let victim = || player(9, Nation::Elmorad);
        for (killer, won) in [(3, 50), (2, 50), (1, 40), (1, 20)] {
            ranking.killed(player(killer, Nation::Karus), victim(), won, noon());
        }
        let view = ranking.view(CharacterId(3), Nation::Karus, ZONE, noon());
        assert_eq!(
            points(&view.lunaskar),
            [(1, 60, 2, 0), (2, 50, 1, 0), (3, 50, 1, 0)]
        );
        assert_eq!(view.own_place, 3);
        // Four deaths and no points: no place.
        assert!(view.protean.is_empty());
        assert_eq!(
            ranking
                .view(CharacterId(9), Nation::Elmorad, ZONE, noon())
                .own_place,
            0
        );
    }

    #[test]
    fn it_starts_again_at_the_daily_reset() {
        let mut ranking = ZoneRanking::default();
        let kill = |ranking: &mut ZoneRanking, at| {
            ranking.killed(player(1, Nation::Karus), player(2, Nation::Elmorad), 50, at);
        };
        kill(&mut ranking, noon());
        // 22:00 Turkish time.
        let reset: Timestamp = "2026-12-22T19:00:00Z".parse().unwrap();
        let view = ranking.view(CharacterId(1), Nation::Karus, ZONE, noon());
        assert_eq!((view.own_place, view.resets_at), (1, reset));
        let after = Timestamp::from_second(reset.as_second() + 1).unwrap();
        let view = ranking.view(CharacterId(1), Nation::Karus, ZONE, after);
        assert_eq!((view.own_place, view.lunaskar.len()), (0, 0));
        assert_eq!(view.resets_at.as_second(), reset.as_second() + 24 * HOUR);
        // A clock that steps back does not empty the new day.
        kill(&mut ranking, after);
        let view = ranking.view(CharacterId(1), Nation::Karus, ZONE, noon());
        assert_eq!(points(&view.lunaskar), [(1, 50, 1, 0)]);
    }

    #[test]
    fn a_list_ends_at_its_length_and_the_own_place_does_not() {
        let mut ranking = ZoneRanking::default();
        for killer in 1..=101 {
            ranking.killed(
                player(killer, Nation::Karus),
                player(500, Nation::Elmorad),
                1_000 - killer,
                noon(),
            );
        }
        let view = ranking.view(CharacterId(101), Nation::Karus, ZONE, noon());
        assert_eq!((view.lunaskar.len(), view.own_place), (LIST_PLACES, 101));
        ranking.reset();
        let view = ranking.view(CharacterId(101), Nation::Karus, ZONE, noon());
        assert_eq!((view.lunaskar.len(), view.own_place), (0, 0));
    }

    #[test]
    fn the_window_is_told_to_refresh_and_reads_unix_seconds() {
        let mut ranking = ZoneRanking::default();
        ranking.killed(
            player(1, Nation::Karus),
            player(2, Nation::Elmorad),
            50,
            noon(),
        );
        let view = ranking.view(CharacterId(1), Nation::Karus, ZONE, noon());
        let answer = view.window(EZoneRankWindowType::DefaultRank);
        assert!(answer.b_is_refresh);
        assert_eq!(answer.i_self_ranking_index, Some(1));
        assert_eq!(answer.next_rank_reset_time, Some(1_797_966_000.0));
        assert!(answer.protean_ranking.unwrap().is_empty());
        assert_eq!(answer.lunaskar_ranking.unwrap().len(), 1);
        assert_eq!(
            RankingView::empty().rank().next_rank_refresh_time,
            Some(0.0)
        );
    }

    // Row P9-497: `m_socketID` is the connection id (the session slot), not the character id, and
    // `m_bEventRoom` the room number (RE 3daca1a05).
    #[test]
    fn a_line_names_the_connection_and_the_event_room_of_its_player() {
        let mut ranking = ZoneRanking::default();
        let mut roomed = player(1_000_001, Nation::Karus);
        roomed.connection = 7;
        roomed.event_room = 3;
        ranking.killed(roomed, player(2, Nation::Elmorad), 50, noon());
        ranking.killed(
            player(4, Nation::Karus),
            player(2, Nation::Elmorad),
            40,
            noon(),
        );
        let view = ranking.view(CharacterId(1_000_001), Nation::Karus, ZONE, noon());
        let lines: Vec<(i32, i32, i32)> = view
            .lunaskar
            .iter()
            .map(|row| (row.m_socket_id, row.m_b_event_room, row.m_b_zone))
            .collect();
        assert_eq!(
            lines,
            [(7, 3, ZONE.0), (4, NO_EVENT_ROOM, ZONE.0)],
            "the slot and room of the first line, the slot and no room of the second"
        );
        assert_eq!(view.own_place, 1, "the ranking still keys by the character");
    }

    // Row P9-498.
    #[test]
    fn a_line_carries_the_clan_of_its_player() {
        let mut ranking = ZoneRanking::default();
        let mut clanned = player(1, Nation::Karus);
        clanned.clan = Some((ClanId(77), "Guards".to_owned()));
        ranking.killed(clanned, player(2, Nation::Elmorad), 50, noon());
        ranking.killed(
            player(3, Nation::Karus),
            player(2, Nation::Elmorad),
            40,
            noon(),
        );
        let view = ranking.view(CharacterId(1), Nation::Karus, ZONE, noon());
        let clans: Vec<(i32, FString)> = view
            .lunaskar
            .iter()
            .map(|row| (row.m_clan_id, row.m_clan_name.clone()))
            .collect();
        assert_eq!(
            clans,
            [(77, FString::new("Guards")), (0, FString::new(""))],
            "the clan of the first line, none for the second"
        );
    }
}
