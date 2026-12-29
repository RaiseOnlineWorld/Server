//! `Server_UserItemShowWithRegion`: an item shown in the chat (Phase 4 Task 35, K210 (3); to a party, a
//! clan and an alliance Phase 6 Task 5), and the two chat records beside it that go over the zone.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use glam::Vec3;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::instance::InstanceInput;
use ro_game::item::ItemInstance;
use ro_game::moderation::punishment::{Forbidden, Punishments};
use ro_game::moderation::report::{REPORTS_PER_WINDOW, ReportStore, spawn_reports};
use ro_game::player::{ItemSlot, RuneSlot};
use ro_game::social::{
    ActorPorts, Asker, ClanCommand, GroupScope, MarketCommand, Port, ShowPort, ShownItem,
    SocialDelivery, SocialInput,
};
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::enums::{
    AuthorityTypes, ERuinType, ItemFlag, MmoEChannelTypes, MmoESystemMessageType,
};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::ChatItemLink;
use ro_protocol::{FString, TcpMessage};
use ro_util::CharacterId;

use crate::{ORB, RED, SWORD, Services, flagged, held, inv, services};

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
    for (channel, expected) in [(SAY, [1, 1, 0]), (YELL, [1, 1, 1]), (0, [0; 3])] {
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

/// Keeps what is shown to a group, or takes nothing.
#[derive(Debug, Default)]
struct Shows {
    is_full: AtomicBool,
    shown: Mutex<Vec<ShownItem>>,
}

impl ShowPort for Shows {
    fn show(&self, shown: ShownItem) -> bool {
        let takes = !self.is_full.load(Ordering::SeqCst);
        if takes {
            self.shown.lock().unwrap().push(shown);
        }
        takes
    }
}

#[derive(Debug)]
struct NoClans;

impl Port<MarketCommand> for NoClans {
    fn send(&self, _by: Asker, _command: MarketCommand) -> bool {
        false
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

impl Port<ClanCommand> for NoClans {
    fn send(&self, _by: Asker, _command: ClanCommand) -> bool {
        false
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

/// Keeps what the clans are asked.
#[derive(Debug, Default)]
struct Clans(Mutex<Vec<ClanCommand>>);

impl Port<ClanCommand> for Clans {
    fn send(&self, _by: Asker, command: ClanCommand) -> bool {
        self.0.lock().unwrap().push(command);
        true
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

/// The line of a party, a clan and an alliance leaves the instance as one record: this instance does not
/// know who is a member elsewhere, and shows it to nobody by itself.
#[tokio::test]
async fn an_item_for_a_group_goes_to_the_groups_task() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, SWORD, 1))]);
    let shows = Arc::new(Shows::default());
    let ports = ActorPorts {
        clan: Arc::new(NoClans),
        shows: shows.clone(),
        market: Arc::new(NoClans),
        merchants: tokio::sync::watch::channel(Default::default()).1,
        rules: ro_game::social::market::MarketRules::default(),
    };
    s.told_world.social.set(ports).unwrap();
    let me = s.player().character;
    for (channel, scope) in [
        (18, GroupScope::Party),
        (19, GroupScope::Clan),
        (9, GroupScope::Alliance),
    ] {
        s.h.clock.advance(Duration::from_secs(20));
        s.social_rpc(&show(SWORD.0, 7, channel));
        let shown = shows.shown.lock().unwrap().pop().expect("handed over");
        assert_eq!((shown.by, shown.scope), (me, scope), "{channel}");
        assert_eq!(
            (shown.record.item_id, shown.record.chat_type),
            (SWORD.0, channel)
        );
        assert!(links(s.h.tcp.drain().await).is_empty(), "{channel}");
    }
    // The limit of 20 seconds holds here too.
    s.social_rpc(&show(SWORD.0, 7, 18));
    assert!(shows.shown.lock().unwrap().is_empty());
    assert_eq!(s.lines().await.len(), 1);
    // A full queue is told, and does not cost the player the 20 seconds.
    s.h.clock.advance(Duration::from_secs(20));
    shows.is_full.store(true, Ordering::SeqCst);
    s.social_rpc(&show(SWORD.0, 7, 18));
    let busy = ("Not possible now. Try again in a moment.".to_owned(), false);
    assert_eq!(s.lines().await, [busy]);
    shows.is_full.store(false, Ordering::SeqCst);
    s.social_rpc(&show(SWORD.0, 7, 18));
    assert_eq!(shows.shown.lock().unwrap().len(), 1);
}

/// Hands `input` to the player as World does, and runs a tick.
fn give(s: &mut Services, input: SocialInput) {
    let to = Asker {
        character: s.player().character,
        admission: s.h.admission,
    };
    let delivery = InstanceInput::Social(Box::new(SocialDelivery { to, input }));
    s.h.inbound.try_send(delivery).unwrap();
    s.h.tick();
}

/// A member's instance sends the record as it came.
#[tokio::test]
async fn a_member_gets_the_item_another_one_shows() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, SWORD, 1))]);
    s.social_rpc(&show(SWORD.0, 7, SAY));
    let mut got = links(s.h.tcp.drain().await);
    let record = ChatItemLink {
        sender_name: "Bora".into(),
        chat_type: 18,
        ..got.pop().expect("a record to change")
    };
    give(&mut s, SocialInput::Item(Arc::new(record.clone())));
    assert_eq!(links(s.h.tcp.drain().await), [record]);
}

/// The answer of the server body to a whisper to somebody who is not online.
#[tokio::test]
async fn a_whisper_to_nobody_is_answered_with_the_official_line() {
    let mut s = services().await;
    let mark = s.mark();
    give(&mut s, SocialInput::NotOnline);
    let told = s.controller_calls::<social::ClientReceiveSystemMessageParams>(mark);
    let [line] = &told[..] else {
        panic!("one line, got {told:?}");
    };
    assert_eq!(
        line.system_message_type,
        Some(MmoESystemMessageType::Status)
    );
    let text = line.message.as_ref().unwrap().to_text().unwrap();
    assert_eq!(text, "Player is not online");
}

/// General and Trade are the global chat channels; a client that asks for another one is recorded.
// covers: rpc:SocialSystemComponent_C.Server_JoinChannelID
#[tokio::test]
async fn only_a_global_chat_channel_can_be_joined() {
    let mut s = services().await;
    let join = |kind| social::ServerJoinChannelIdParams {
        channel_type: kind,
        channel_id: Some(1),
    };
    // An absent type is 0.
    for kind in [None, Some(MmoEChannelTypes::Trade)] {
        s.social_rpc(&join(kind));
    }
    assert_eq!(s.violations("unexpected_message"), 0.0);
    for (kind, recorded) in [
        (MmoEChannelTypes::Party, 1.0),
        (MmoEChannelTypes::Guild, 2.0),
    ] {
        s.social_rpc(&join(Some(kind)));
        assert_eq!(s.violations("unexpected_message"), recorded, "{kind:?}");
    }
}

/// The kinds of the punishments the client was told of since `mark`.
fn told_kinds(s: &Services, mark: usize) -> Vec<Kind> {
    s.pawn_calls::<pawn::ClientUpdatePunishmentParams>(mark)
        .iter()
        .map(|call| call.punishment_type.unwrap())
        .collect()
}

fn punish(s: &mut Services, kind: Kind) {
    let row = PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner: PunishmentOwner::Character(s.player().character),
        kind: i16::from(u8::from(kind)),
        starts_at: jiff::Timestamp::UNIX_EPOCH,
        ends_at: None,
    };
    s.player_mut().punishments = Arc::new(Punishments::from_rows(&[row]));
}

/// Phase 6 Task 19: an item shown in the chat is a line, and so are the notice, the name and the description of
/// a clan. Leaving one stays open.
#[tokio::test]
async fn a_muted_player_shows_no_item_and_writes_no_text_of_a_clan() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, SWORD, 1))]);
    let clans = Arc::new(Clans::default());
    let ports = ActorPorts {
        clan: clans.clone(),
        shows: Arc::new(Shows::default()),
        market: Arc::new(NoClans),
        merchants: tokio::sync::watch::channel(Default::default()).1,
        rules: ro_game::social::market::MarketRules::default(),
    };
    s.told_world.social.set(ports).unwrap();
    let notice = social::ServerUpdateClanNoticeParams {
        new_notice: Some(FString::new("hello")),
    };
    let rename = social::ServerClanNameChangeRequestParams {
        new_clan_name: Some(FString::new("Wolves")),
    };
    // A mute of whispers alone leaves everything open.
    for (kind, is_heard) in [
        (Kind::ChatWithoutWhisperPunishment, false),
        (Kind::ChatWhisperPunishment, true),
    ] {
        punish(&mut s, kind);
        clans.0.lock().unwrap().clear();
        let mark = s.mark();
        s.social_rpc(&show(SWORD.0, 7, SAY));
        assert_eq!(links(s.h.tcp.drain().await).len(), usize::from(is_heard));
        s.social_rpc(&notice);
        s.social_rpc(&rename);
        s.h.send_tcp(TcpMessage::ClanCreate(ro_protocol::tcp::ClanCreate {
            new_clan_name: "Wolves".into(),
            motd: "hello".into(),
        }));
        s.h.send_tcp(TcpMessage::ClanLeave(ro_protocol::tcp::ClanLeave {}));
        let written = clans
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    ClanCommand::Notice(_)
                        | ClanCommand::Rename(_)
                        | ClanCommand::RenameWithItem(_)
                        | ClanCommand::Create(_)
                )
            })
            .count();
        assert_eq!(written, if is_heard { 3 } else { 0 });
        let commands = std::mem::take(&mut *clans.0.lock().unwrap());
        assert!(commands.contains(&ClanCommand::Leave));
        s.h.ack();
        let told = if is_heard { vec![] } else { vec![kind; 4] };
        assert_eq!(told_kinds(&s, mark), told);
    }
}

/// The word of another service that refused a line: the client's own text about it, once.
#[tokio::test]
async fn a_player_reads_why_its_chat_line_was_not_sent() {
    let mut s = services().await;
    punish(&mut s, Kind::ChatPunishment);
    let mark = s.mark();
    give(&mut s, SocialInput::Forbidden(Forbidden::Whisper));
    s.h.ack();
    assert_eq!(told_kinds(&s, mark), [Kind::ChatPunishment]);
    // Over meanwhile: nothing to say.
    s.player_mut().punishments = Arc::default();
    let mark = s.mark();
    give(&mut s, SocialInput::Forbidden(Forbidden::Whisper));
    s.h.ack();
    assert!(told_kinds(&s, mark).is_empty());
}

/// Keeps the reports in memory.
#[derive(Default, Clone)]
struct Reports(Arc<Mutex<Vec<ro_db::ChatReport>>>);

impl ReportStore for Reports {
    async fn find_character(&self, name: &str) -> Result<Option<CharacterId>, ro_db::DbError> {
        Ok((name == "Bora").then_some(CharacterId(900)))
    }

    async fn insert(&self, report: &ro_db::ChatReport) -> Result<(), ro_db::DbError> {
        self.0.lock().unwrap().push(report.clone());
        Ok(())
    }
}

/// Phase 6 Task 19: a report goes to the task that keeps it, five an hour of one player.
// covers: rpc:SocialSystemComponent_C.ReportPMChat
#[tokio::test]
async fn a_report_about_chat_is_kept() {
    let mut s = services().await;
    let store = Reports::default();
    let (port, task) = spawn_reports(store.clone());
    s.told_world.reports.set(port).unwrap();
    let report = |name: &str| social::ReportPmChatParams {
        target_user_name: Some(FString::new(name)),
        log_title: Some(FString::new("insult")),
        log_body: Some(FString::new("the lines")),
    };
    // Unreadable or empty ones do not count.
    s.social_rpc(&social::ReportPmChatParams {
        log_title: None,
        log_body: None,
        ..report("Bora")
    });
    for _ in 0..REPORTS_PER_WINDOW + 2 {
        s.social_rpc(&report("Bora"));
    }
    let me = s.player().character;
    // The last port goes, so the task ends after what waits.
    drop(s);
    tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap();
    let kept = store.0.lock().unwrap();
    assert_eq!(kept.len(), REPORTS_PER_WINDOW);
    assert!(
        kept.iter()
            .all(|r| r.reporter == me && r.target == CharacterId(900))
    );
    assert_eq!(
        (kept[0].title.as_str(), kept[0].body.as_str()),
        ("insult", "the lines")
    );
}

/// Whoever shows a character's name reads it again: the clan is its own test, here the market, whose merchant
/// and orders stand under it.
#[derive(Debug, Default)]
pub struct Market(pub Mutex<Vec<MarketCommand>>);

impl Port<MarketCommand> for Market {
    fn send(&self, _by: Asker, command: MarketCommand) -> bool {
        self.0.lock().unwrap().push(command);
        true
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

/// The ways to `market`, and to nothing else.
pub fn ports_to(market: Arc<Market>) -> ActorPorts {
    ActorPorts {
        clan: Arc::new(NoClans),
        shows: Arc::new(Shows::default()),
        market,
        merchants: tokio::sync::watch::channel(Default::default()).1,
        rules: ro_game::social::market::MarketRules::default(),
    }
}
