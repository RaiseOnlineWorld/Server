//! `Server_UserItemShowWithRegion`: an item shown in the chat (Phase 4 Task 35, K210 (3)).

use std::time::Duration;

use glam::Vec3;
use ro_game::item::ItemInstance;
use ro_game::player::{ItemSlot, RuneSlot};
use ro_protocol::enums::{AuthorityTypes, ERuinType, ItemFlag};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::ChatItemLink;
use ro_protocol::{FString, TcpMessage};

use crate::{ORB, RED, SWORD, flagged, held, inv, services};

const SAY: u8 = 16;
const YELL: u8 = 17;

fn show(item: i32, duration: i32, channel: u8) -> social::ServerUserItemShowWithRegionParams {
    social::ServerUserItemShowWithRegionParams {
        message: Some(FString::new("look")),
        item_id: Some(item),
        // What the client says about the item is not believed.
        item_count: Some(77),
        item_duration: Some(duration),
        item_rental_time: Some(0),
        item_expiration_time: Some(0),
        item_flag: Some(0),
        rune_details: Some(ro_game::item::wire::slot_info(&ItemSlot::default()).ruin),
        i_type: Some(17),
        i_chat_type: Some(channel),
    }
}

fn links(messages: Vec<TcpMessage>) -> Vec<ChatItemLink> {
    messages
        .into_iter()
        .filter_map(|message| match message {
            TcpMessage::ChatItemLink(link) => Some(link),
            _ => None,
        })
        .collect()
}

/// The record says what the player holds: of two swords the one the client named by its duration, with
/// its flag and its runes.
// covers: rpc:SocialSystemComponent_C.Server_UserItemShowWithRegion tcp:0x27:chat_item_link
#[tokio::test]
async fn a_shown_item_is_the_one_the_player_holds() {
    let mut s = services().await;
    let rune = RuneSlot {
        is_empty: false,
        is_open: true,
        kind: ERuinType::Hpbonus,
        value: 40,
        ..RuneSlot::default()
    };
    let shown = ItemInstance {
        duration: 9,
        runes: [
            RuneSlot::default(),
            rune,
            RuneSlot::default(),
            RuneSlot::default(),
        ],
        ..flagged(held(2, RED, 1), ItemFlag::ItemFlagSoulbound)
    };
    s.set_items(&[(inv(0), held(1, RED, 1)), (inv(3), shown)]);
    let mut asked = show(RED.0, 9, SAY);
    asked.item_flag = Some(u8::from(ItemFlag::ItemFlagSoulbound));
    s.social_rpc(&asked);
    let got = links(s.h.tcp.drain().await);
    let [link] = &got[..] else {
        panic!("one link, got {got:?}");
    };
    let player = s.player();
    assert_eq!(link.sender_name, player.name.as_str().into());
    assert_eq!(i64::from(link.my_player_id), player.character.0);
    assert_eq!(
        (
            link.item_id,
            link.item_count,
            link.item_duration,
            link.item_flag
        ),
        (RED.0, 1, 9, u8::from(ItemFlag::ItemFlagSoulbound))
    );
    assert_eq!((link.item_type, link.chat_type), (17, SAY));
    assert_eq!(
        (link.rune_slot2.slot_type, link.rune_slot2.slot_value),
        (u8::from(ERuinType::Hpbonus), 40)
    );
    assert!(!link.rune_slot1.is_slot_open);
    assert_eq!(link.message_text, "look".into());
    assert_eq!(link.sender_nation, u8::from(player.nation));
}

/// Say reaches those that see the player, Yell the whole instance; the other channels nobody.
#[tokio::test]
async fn the_channel_says_who_gets_it() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, SWORD, 1))]);
    let at = s.h.viewer_at();
    let mut near = s.h.zone_login("near", at + Vec3::Y * 200.0).await;
    let mut far = s.h.zone_login("far", at + Vec3::Y * 60_000.0).await;
    for login in [&near, &far] {
        let id = s.h.instance.player_id(login.character).unwrap();
        s.h.instance.set_view_ready(id);
    }
    s.h.update();
    for (channel, expected) in [
        (SAY, [1, 1, 0]),
        (YELL, [1, 1, 1]),
        (18, [0; 3]),
        (0, [0; 3]),
    ] {
        for client in [&mut near, &mut far] {
            client.tcp.drain().await;
        }
        s.h.tcp.drain().await;
        s.h.clock.advance(Duration::from_secs(20));
        s.social_rpc(&show(SWORD.0, 7, channel));
        let got = [
            links(s.h.tcp.drain().await).len(),
            links(near.tcp.drain().await).len(),
            links(far.tcp.drain().await).len(),
        ];
        assert_eq!(got, expected, "channel {channel}");
    }
}

/// The official limits: 100 characters, no muted player, one item in 20 seconds with the seconds left.
#[tokio::test]
async fn what_the_official_body_refuses_is_not_shown() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, SWORD, 1))]);
    let line = |length: usize| {
        let mut asked = show(SWORD.0, 7, SAY);
        asked.message = Some(FString::new(&"x".repeat(length)));
        asked
    };
    for asked in [show(ORB.0, 7, SAY), show(0, 0, SAY), line(101)] {
        s.social_rpc(&asked);
        assert!(s.h.tcp.drain().await.is_empty(), "{asked:?}");
    }
    let authority = s.player().authority;
    s.player_mut().authority = AuthorityTypes::AuthorityMuted;
    s.social_rpc(&line(100));
    assert!(s.h.tcp.drain().await.is_empty(), "muted");
    s.player_mut().authority = authority;
    // Vacuum guard: the longest line passes.
    s.social_rpc(&line(100));
    assert_eq!(links(s.h.tcp.drain().await).len(), 1);
    s.h.clock.advance(Duration::from_secs(15));
    s.social_rpc(&line(1));
    let lines = s.lines().await;
    let [(text, false)] = &lines[..] else {
        panic!("one refusal, got {lines:?}");
    };
    assert_eq!(
        text,
        "You tried to item share system within 20 sec. Wait for 5 sec."
    );
    s.h.clock.advance(Duration::from_secs(5));
    s.social_rpc(&line(1));
    assert_eq!(links(s.h.tcp.drain().await).len(), 1);
}
