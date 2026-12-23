//! Channels (Task 17): the channel list and the wire zone number and name of a channel.

use super::*;

#[tokio::test]
async fn the_channel_list_replicates_as_zone_channel_info_in_generation_order() {
    let mut h = Harness::new().await;
    h.join();
    // never set: the game state's open carries no zoneChannelInfo (the class default)
    assert_eq!(h.zone_numbers(), None);
    assert!(h.channel_infos_since(0).is_empty());
    // World lists two channels: the next update carries the other one only, with ChannelId 1
    // (official session 2: Dorion 1 listed only "7001 Dorion 2", ChannelId 1; R-06 #2)
    let mark = h.mark();
    h.input(channel_list(2, &[1, 2]));
    assert_eq!(h.zone_numbers(), Some(vec![7001]));
    h.update_period();
    let sent = h.channel_infos_since(mark);
    assert_eq!(sent.len(), 1, "one update carries the new list");
    let rows: Vec<(i32, String, i32)> = sent[0]
        .iter()
        .map(|c| {
            (
                c.m_n_zone_number,
                c.zone_name.to_text().unwrap(),
                c.zone_spesific_parameters.channel_id,
            )
        })
        .collect();
    assert_eq!(rows, [(7001, "Dorion 2".to_owned(), 1)]);
    // an older list arriving late (World's sends are not ordered) changes nothing
    let mark = h.mark();
    h.input(channel_list(1, &[1, 2, 3]));
    assert_eq!(h.zone_numbers(), Some(vec![7001]));
    h.update_period();
    assert!(h.channel_infos_since(mark).is_empty(), "nothing changed");
    // back to one channel: an empty array is sent
    let mark = h.mark();
    h.input(channel_list(3, &[1]));
    assert_eq!(h.zone_numbers(), Some(vec![]));
    h.update_period();
    assert_eq!(h.channel_infos_since(mark), [Vec::new()]);
}

#[tokio::test]
async fn channel_two_sends_its_wire_zone_number_and_name() {
    let mut h = Harness::with(setup_on(2), WireDump::off()).await;
    h.join();
    let rpcs = h.rpcs_since(0);
    let get = |name: &str| rpcs.iter().find(|(_, n, ..)| *n == name).unwrap().2.clone();
    let login =
        decode::<pc::ClinetLoginPlayerControllerParams>(&get("ClinetLoginPlayerController"));
    assert_eq!(login.zone_number, Some(common::DORION + 1));
    let mark = h.mark();
    h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
    let replies = h.rpcs_since(mark);
    let (_, _, params, _) = replies
        .iter()
        .find(|(_, n, ..)| *n == "SetZoneName")
        .unwrap();
    let zone = decode::<ps::SetZoneNameParams>(params);
    assert_eq!(zone.zone_name.unwrap().to_text().unwrap(), "Dorion 2");
    assert_eq!(zone.zone_number, Some(common::DORION + 1));
    // CurrentChannelSpesificRules.ChannelId is 1 on channel 2 too (official session 2, Dorion 2;
    // R-06 #2: not the channel's index, meaning open)
    let rules = h
        .instance
        .zone()
        .unwrap()
        .game_state()
        .current_channel_spesific_rules_channel_id
        .value()
        .copied();
    assert_eq!(rules, Some(1));
}
