//! What the panel's questions are answered with (Phase 8 Task 21): the channels with their load
//! (`Client_Client_GetActiveZoneList`), and as a line in the chat, because no reply record is known, the
//! server's time and the players of each map.

use ro_protocol::FString;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::ZoneNetWorkOnlineServer;

use crate::world::ChannelLoad;
use crate::zone::channel_info::rules_data;

/// How many maps one line names; the chat shows no longer line well. Guessed.
const MAPS_PER_LINE: usize = 20;

fn wire(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// The answer to `Server_GmGetActiveZoneList(ProcessIndex)`. This server is one process, so it lists all of
/// its channels whatever index was asked for, and echoes the index. `ZoneIP` stays empty (a list needs no
/// address), and the share of premium users 0: World does not know it.
pub fn zone_list(
    channels: &[ChannelLoad],
    process_index: i32,
) -> social::ClientClientGetActiveZoneListParams {
    let list = channels
        .iter()
        .map(|channel| ZoneNetWorkOnlineServer {
            m_n_zone_number: channel.entry.wire_zone.0,
            main_zone_number: channel.entry.key.zone.0,
            max_user: wire(channel.capacity),
            max_login: wire(channel.capacity),
            total_user: wire(channel.players),
            prem_users_percent: 0,
            zone_ip: FString::new(""),
            zone_port: channel.port.map_or(0, i32::from),
            zone_name: FString::new(&channel.entry.name),
            zone_spesific_parameters: rules_data(channel.entry.rules),
        })
        .collect();
    social::ClientClientGetActiveZoneListParams {
        zone_list: Some(list),
        process_index: Some(process_index),
    }
}

/// The players of each map whose name holds `name` (any case; empty: every map with players).
pub fn map_count(channels: &[ChannelLoad], name: &str) -> String {
    let wanted = name.to_lowercase();
    let found: Vec<&ChannelLoad> = channels
        .iter()
        .filter(|c| c.entry.name.to_lowercase().contains(&wanted))
        .filter(|c| !wanted.is_empty() || c.players > 0)
        .collect();
    let players = found
        .iter()
        .fold(0_u32, |sum, c| sum.saturating_add(c.players));
    let maps: Vec<String> = found
        .iter()
        .take(MAPS_PER_LINE)
        .map(|c| format!("{} {}", c.entry.name, c.players))
        .collect();
    let more = found.len().saturating_sub(MAPS_PER_LINE);
    let mut line = format!("Players: {players}");
    if !maps.is_empty() {
        line.push_str(" - ");
        line.push_str(&maps.join(", "));
    }
    if more > 0 {
        line.push_str(&format!(" and {more} more maps"));
    }
    line
}

/// The server's time, in UTC.
pub fn time_line(unix_millis: i64) -> String {
    match jiff::Timestamp::from_millisecond(unix_millis) {
        Ok(now) => format!("Server time: {} UTC", now.strftime("%Y-%m-%d %H:%M:%S")),
        Err(_) => "Server time: not known".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use crate::world::{ChannelEntry, ChannelKey, ChannelNo, ChannelRules};
    use ro_util::ZoneId;

    fn channel(zone: i32, number: u16, name: &str, players: u32) -> ChannelLoad {
        let key = ChannelKey::new(ZoneId(zone), ChannelNo::new(number).unwrap());
        ChannelLoad {
            entry: ChannelEntry::new(key, name, ChannelRules::default()).unwrap(),
            players,
            capacity: 500,
            port: Some(7000),
        }
    }

    #[test]
    fn the_list_names_every_channel_with_its_load_and_no_address() {
        let channels = [
            channel(7000, 1, "Dorion", 12),
            channel(7000, 2, "Dorion", 0),
        ];
        let answer = zone_list(&channels, 3);
        assert_eq!(answer.process_index, Some(3));
        let list = answer.zone_list.unwrap();
        let seen: Vec<_> = list
            .iter()
            .map(|z| {
                (
                    z.m_n_zone_number,
                    z.main_zone_number,
                    z.total_user,
                    z.max_user,
                )
            })
            .collect();
        assert_eq!(seen, [(7000, 7000, 12, 500), (7001, 7000, 0, 500)]);
        assert!(list.iter().all(|z| z.zone_ip == FString::new("")));
    }

    #[test]
    fn the_count_is_of_the_maps_asked_for() {
        let channels = [
            channel(7000, 1, "Dorion", 12),
            channel(7000, 2, "Dorion", 0),
            channel(2000, 1, "Lunaskar", 5),
        ];
        assert_eq!(
            map_count(&channels, ""),
            "Players: 17 - Dorion 1 12, Lunaskar 1 5"
        );
        assert_eq!(
            map_count(&channels, "dor"),
            "Players: 12 - Dorion 1 12, Dorion 2 0"
        );
        assert_eq!(map_count(&channels, "Moon"), "Players: 0");
        let many: Vec<_> = (0..25).map(|n| channel(2000 + n * 10, 1, "M", 1)).collect();
        assert!(map_count(&many, "").ends_with(" and 5 more maps"));
    }

    #[test]
    fn the_time_is_utc() {
        assert_eq!(time_line(0), "Server time: 1970-01-01 00:00:00 UTC");
        assert_eq!(time_line(i64::MAX), "Server time: not known");
    }
}
