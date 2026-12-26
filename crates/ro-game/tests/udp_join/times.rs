//! The client's questions for the server's clock and for an echo (Phase 8 Task 24).

use super::wire_log::sub_object;
use super::*;

/// The calls of the server on the client's social component since `mark`.
fn answers(h: &Harness, mark: usize) -> Vec<(&'static str, Bits)> {
    h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == h.pc() && !d.open)
        .flat_map(|d| items(d, pc_class()))
        .filter_map(|item| match item {
            Item::SubRpc(_, name, params) => Some((name, params)),
            _ => None,
        })
        .collect()
}

fn ask(h: &mut Harness, fields: &[bytes_writer::W]) -> usize {
    let component = &udp::SOCIAL_SYSTEM_COMPONENT_C;
    let target = sub_object(h, "SocialSystemComponent", component.checksum.unwrap());
    let mark = h.mark();
    let channel = h.pc();
    let bunch = h.client.object_calls(channel, &target, fields);
    h.send(&[bunch]);
    mark
}

// covers: rpc:SocialSystemComponent_C.Server_GetServerTimes
// covers: rpc:SocialSystemComponent_C.Client_GetServerTime
#[tokio::test]
async fn the_server_time_answer_holds_the_injected_clock() {
    let mut h = Harness::new().await;
    h.join();
    // The answers go to the social component, which exists once the entry is authorised.
    h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
    let question = call(
        &social::ServerGetServerTimesParams {},
        &udp::SOCIAL_SYSTEM_COMPONENT_C,
    );
    let mark = ask(&mut h, &[question]);
    let answers = answers(&h, mark);
    assert_eq!(answers.len(), 1, "{answers:?}");
    let (name, params) = &answers[0];
    assert_eq!(*name, "Client_GetServerTime");
    let times = decode::<social::ClientGetServerTimeParams>(params);
    let utc = facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS + START_MS * facts::UDP_DATE_TIME_TICKS_PER_MS;
    let three_hours = 3 * 60 * 60 * 1000 * facts::UDP_DATE_TIME_TICKS_PER_MS;
    assert_eq!(times.game_global_date_utc.unwrap().ticks, utc);
    assert_eq!(times.game_global_date.unwrap().ticks, utc + three_hours);
    assert_eq!(
        times.game_global_unix_time.map(i64::from),
        Some(START_MS / 1000)
    );
}

// covers: rpc:SocialSystemComponent_C.ServerPing rpc:SocialSystemComponent_C.ClinetPing
#[tokio::test]
async fn a_ping_is_answered_once() {
    let mut h = Harness::new().await;
    h.join();
    // The answers go to the social component, which exists once the entry is authorised.
    h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
    let ping = || {
        call(
            &social::ServerPingParams {},
            &udp::SOCIAL_SYSTEM_COMPONENT_C,
        )
    };
    let names = |h: &Harness, mark| -> Vec<&'static str> {
        answers(h, mark).into_iter().map(|(name, _)| name).collect()
    };
    let mark = ask(&mut h, &[ping()]);
    assert_eq!(names(&h, mark), ["ClinetPing"]);
    let mark = ask(&mut h, &[ping(), ping(), ping()]);
    assert_eq!(names(&h, mark), ["ClinetPing"], "one answer for one tick");
    assert!(h.closed.is_empty());
}
