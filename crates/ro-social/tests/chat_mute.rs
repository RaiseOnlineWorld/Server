//! Muted players in the chat (plan Phase 6 Task 19, `chat::mute`): their lines reach nobody, in no
//! channel, for as long as the mute holds. Real sockets on a running server; the test plays World.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use ro_social::{ChatIdentity, ChatLimits, Mute, MutedLines};
use serde_json::json;
use support::{Running, SioClient, TestChat, start_chat, wait_for_log};

const CHAT: &str = "chat.riseonlineworld.com";
const DORION: i32 = 7000;
/// Room for every line of a test.
const LIMITS: ChatLimits = ChatLimits {
    messages_per_s: 50,
    burst: 50,
    max_text_chars: 255,
};
const SAY: i32 = 1;
const YELL: i32 = 2;
const WHISPER: i32 = 6;
const GLOBAL: i32 = 8;
/// Party, clan and alliance.
const GROUPS: [i32; 3] = [4, 5, 12];

fn identity(character: i64, name: &str) -> ChatIdentity {
    ChatIdentity {
        account: character,
        character,
        name: name.to_owned(),
        nation: 1,
        is_gm: false,
        zone_number: DORION,
        instance: 1,
        clan_id: -1,
        transfer_to: None,
    }
}

const fn mute(lines: MutedLines) -> Mute {
    Mute {
        lines,
        from: None,
        until: None,
    }
}

/// A chat socket bound to `character`.
async fn bound(server: &Running, guid: &str, character: i64) -> SioClient {
    let query = format!("&GUID={guid}&RND=r&TKN=t");
    let mut client =
        SioClient::connect(server.chat_auction, CHAT, Some(&server.cert), &query).await;
    client
        .emit(
            "ClientRegistration",
            json!({"clanID": "-1", "zoneID": DORION.to_string()}),
        )
        .await;
    wait_for_log(&["chat socket bound", &format!("character_id={character}")]).await;
    client
}

/// Two players that see each other: `speaker` and `speaker + 1`.
async fn two(speaker: i64) -> (TestChat, Running, SioClient, SioClient) {
    let listener = speaker + 1;
    let chat = TestChat::of(&[
        ("s", identity(speaker, "Speaker")),
        ("l", identity(listener, "Listener")),
    ]);
    chat.set_in_range(speaker, &[listener]);
    chat.set_in_range(listener, &[speaker]);
    let server = start_chat(chat.clone(), LIMITS).await;
    let s = bound(&server, "s", speaker).await;
    let l = bound(&server, "l", listener).await;
    (chat, server, s, l)
}

/// Writes one line of `message_type` that `listener` would hear.
async fn write(client: &mut SioClient, message_type: i32, text: &str, listener: i64) {
    let id = listener.to_string();
    client
        .emit(
            "chatMessage",
            json!({
                "Message": text,
                "MessageType": f64::from(message_type),
                "IRP": [id],
                "RMP": id,
            }),
        )
        .await;
}

/// The text of the next line `client` hears.
async fn heard(client: &mut SioClient) -> String {
    let (event, data) = client.next_event().await;
    assert_eq!(event, "chatMessage");
    data["Message"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_muted_player_is_silent_in_every_channel() {
    let (chat, server, mut speaker, mut listener) = two(3101).await;
    server.mutes.set(3101, vec![mute(MutedLines::All)]).await;
    for message_type in [SAY, YELL, GROUPS[0], GROUPS[1], WHISPER, GLOBAL, GROUPS[2]] {
        write(&mut speaker, message_type, "muted words", 3102).await;
        wait_for_log(&[
            "chat line of a muted player dropped",
            "character_id=3101",
            &format!("message_type={message_type}"),
        ])
        .await;
    }
    speaker.expect_quiet().await;
    listener.expect_quiet().await;
    // It is told each time, by the game.
    let told = [false, false, false, false, true, false, false].map(|whisper| (3101, whisper));
    assert_eq!(chat.told_muted(), told);
    // Only this player is muted: the other one is heard, by the muted one too.
    write(&mut listener, GLOBAL, "still here", 3101).await;
    assert_eq!(heard(&mut speaker).await, "still here");
    assert_eq!(heard(&mut listener).await, "still here");
    // Lifted: the next line passes.
    server.mutes.set(3101, Vec::new()).await;
    write(&mut speaker, GLOBAL, "back again", 3102).await;
    assert_eq!(heard(&mut listener).await, "back again");
    assert!(!support::log_text().contains("muted words"), "R-SEC-1");
}

#[tokio::test]
async fn a_whisper_mute_and_its_opposite_split_the_channels() {
    let (_chat, server, mut speaker, mut listener) = two(3201).await;
    server
        .mutes
        .set(3201, vec![mute(MutedLines::Whispers)])
        .await;
    write(&mut speaker, WHISPER, "w1", 3202).await;
    write(&mut speaker, YELL, "y1", 3202).await;
    assert_eq!(heard(&mut listener).await, "y1");
    server
        .mutes
        .set(3201, vec![mute(MutedLines::AllButWhispers)])
        .await;
    write(&mut speaker, YELL, "y2", 3202).await;
    write(&mut speaker, WHISPER, "w2", 3202).await;
    assert_eq!(heard(&mut listener).await, "w2");
    // Two mutes at once add up.
    server
        .mutes
        .set(
            3201,
            vec![mute(MutedLines::Whispers), mute(MutedLines::AllButWhispers)],
        )
        .await;
    write(&mut speaker, WHISPER, "w3", 3202).await;
    write(&mut speaker, GLOBAL, "g3", 3202).await;
    listener.expect_quiet().await;
}

#[tokio::test]
async fn a_mute_holds_between_its_times() {
    let (_chat, server, mut speaker, mut listener) = two(3301).await;
    let now = Instant::now();
    let hour = Duration::from_secs(3_600);
    let ended = Mute {
        lines: MutedLines::All,
        from: None,
        until: Some(now),
    };
    let later = Mute {
        lines: MutedLines::All,
        from: Some(now + hour),
        until: None,
    };
    server.mutes.set(3301, vec![ended, later]).await;
    write(&mut speaker, GLOBAL, "free", 3302).await;
    assert_eq!(heard(&mut listener).await, "free");
    let running = Mute {
        lines: MutedLines::All,
        from: Some(now),
        until: Some(now + hour),
    };
    server.mutes.set(3301, vec![ended, running]).await;
    write(&mut speaker, GLOBAL, "not free", 3302).await;
    listener.expect_quiet().await;
}

#[tokio::test]
async fn a_new_socket_does_not_lift_a_mute() {
    let (_chat, server, speaker, mut listener) = two(3401).await;
    server.mutes.set(3401, vec![mute(MutedLines::All)]).await;
    speaker.close().await;
    wait_for_log(&["chat socket gone"]).await;
    let query = "&GUID=s&RND=r&TKN=t";
    let mut again = SioClient::connect(server.chat_auction, CHAT, Some(&server.cert), query).await;
    again
        .emit(
            "ClientRegistration",
            json!({"clanID": "-1", "zoneID": DORION.to_string()}),
        )
        .await;
    // A line of a socket that is not bound yet would be refused for that: write until the mute answers.
    for _ in 0..50 {
        write(&mut again, GLOBAL, "over again", 3402).await;
        if support::log_text().lines().any(|line| {
            line.contains("chat line of a muted player dropped")
                && line.contains("character_id=3401")
        }) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    wait_for_log(&["chat line of a muted player dropped", "character_id=3401"]).await;
    listener.expect_quiet().await;
}

#[tokio::test]
async fn a_mute_stops_a_say_that_waits_for_its_range() {
    let (chat, server, mut speaker, mut listener) = two(3501).await;
    chat.hold_range();
    write(&mut speaker, SAY, "too late", 3502).await;
    // The line waits: nobody hears it before its range is known. The mute comes meanwhile.
    listener.expect_quiet().await;
    server.mutes.set(3501, vec![mute(MutedLines::All)]).await;
    wait_for_log(&["chat mutes set", "character_id=3501"]).await;
    chat.release_range();
    wait_for_log(&["chat line of a muted player dropped", "character_id=3501"]).await;
    speaker.expect_quiet().await;
    listener.expect_quiet().await;
}
