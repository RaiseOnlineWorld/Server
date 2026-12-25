//! The channel a player enters (K298 (3), P9-197; Phase 6 Task 4, plan question U7): beside a member of its
//! party, else beside a member of its clan, else by the rule before (the stored channel at a login, then
//! fill-first). A channel without a free seat is skipped; a channel the player asks for is never overruled.
//!
//! A dropped admission reports its leave (`LeaveReporter`), so every companion keeps its own.
//!
//! Every test ends with a vacuum guard: the same choice without the companion shows that the channel the
//! rule picked is not what fill-first or the stored channel would have picked anyway.

use super::*;
use ro_db::clan::ClanAuthority;
use ro_game::party::{PartyCommand, PartyMember, PartyUpdate, PartyVitals};
use ro_game::social::{ClanTag, Projection, Receipt, SocialInput, SocialUpdate};
use ro_game::world::{TransferIssued, TransferKind, TransferRefusal, TransferRequest};
use ro_util::ClanId;
use std::net::SocketAddr;

/// A zone of its own endpoint, to travel to Dorion from.
const LUNASKAR: ZoneId = ZoneId(9000);
const LUNASKAR_ENDPOINT: EndpointId = EndpointId(9);
const CLAN: ClanId = ClanId(7);

/// A player with its open login session.
struct Player {
    account: AccountRow,
    key: SessionKey,
    character: CharacterId,
}

/// Opens channel `channel` of Dorion with `seats`, its own endpoint and an advertised address.
async fn dorion(f: &Fixture, channel: u16, seats: u32) -> mpsc::Receiver<InstanceInput> {
    open(f, DORION, channel, EndpointId(u32::from(channel)), seats).await
}

async fn open(
    f: &Fixture,
    zone: ZoneId,
    channel: u16,
    endpoint: EndpointId,
    seats: u32,
) -> mpsc::Receiver<InstanceInput> {
    let (tx, rx) = mpsc::channel(QUEUE);
    let key = ChannelKey::new(zone, ChannelNo::new(channel).unwrap());
    let id = InstanceId(u32::try_from(zone.0).unwrap() + u32::from(channel));
    let mut open = ChannelOpen::new(key, "Zone", endpoint, InstanceHandle { id, tx }).unwrap();
    open.capacity = Some(seats);
    open.address = Some(SocketAddr::from(([127, 0, 0, 1], 7000 + channel)));
    f.world.open_channel(open).await.unwrap();
    rx
}

async fn player(f: &Fixture, name: &str, zone: ZoneId) -> Player {
    let (account, character) = f.account_with_character(name, zone).await;
    let key = f.session(&account).await;
    Player {
        account,
        key,
        character,
    }
}

/// The channel a selection of `p` takes now (its seat stays reserved).
async fn selected(f: &Fixture, p: &Player) -> u16 {
    f.world
        .select(p.account.id, &p.key, p.character)
        .await
        .unwrap()
        .channel
        .get()
}

/// Selects and logs in at the endpoint the selection names; the test plays the instance. The channel and
/// the admission.
async fn play(f: &Fixture, p: &Player) -> (u16, HandedOver) {
    let selection = f
        .world
        .select(p.account.id, &p.key, p.character)
        .await
        .unwrap();
    let handed = f
        .world
        .resolve_tcp_login(selection.zone_endpoint, p.key.as_str(), p.character)
        .await
        .unwrap()
        .hand_over();
    (selection.channel.get(), handed)
}

fn leave(f: &Fixture, p: &Player, handed: &HandedOver) {
    f.world
        .player_left(p.character, handed.admission, SaveCommitted::Saved)
        .unwrap();
}

fn member(p: &Player) -> PartyMember {
    PartyMember {
        character: p.character,
        player_id: PartyMember::wire_id(p.character).unwrap(),
        name: format!("member{}", p.character.0),
        class: 101,
        level: 1,
        awake_level: 0,
        channel: None,
        vitals: PartyVitals::default(),
    }
}

/// `to` joins the party of `leader`; both play.
async fn form_party(f: &Fixture, leader: &Player, to: &Player) {
    let mut updates = f.world.subscribe_party();
    let invite = PartyCommand::Invite {
        to: to.character,
        mixed_nations: false,
    };
    f.world
        .party_command(member(leader), invite)
        .await
        .unwrap()
        .unwrap();
    let party = loop {
        if let PartyUpdate::Invited { invite, .. } = updates.recv().await.unwrap() {
            break invite.party;
        }
    };
    f.world
        .party_command(member(to), PartyCommand::Accept(party))
        .await
        .unwrap()
        .unwrap();
    let members = f.world.party_of(to.character).await.unwrap().unwrap();
    assert_eq!(members.members.len(), 2);
}

/// The clans' owner tells the instance of `p` its clan; the projection passes World.
fn clan_projection(f: &Fixture, p: &Player, clan: Option<ClanId>) {
    let (lost, _) = mpsc::unbounded_channel();
    let tag = clan.map(|id| {
        Arc::new(ClanTag {
            id,
            name: format!("Clan{}", id.0),
            authority: ClanAuthority::Member,
            grade: 1,
            cape: None,
            alliance: None,
            bonuses: Vec::new(),
        })
    });
    let projection = Projection::new(1, SocialUpdate::Clan(tag), Receipt::new(p.character, lost));
    f.world
        .try_social(p.character, None, SocialInput::Update(projection));
}

/// Saves `p` as last seen on channel `channel` of its zone (K127).
async fn store_channel(f: &Fixture, p: &Player, channel: u16) {
    let row = f.characters.load(p.character).await.unwrap().unwrap();
    f.characters
        .save_snapshot(&CharacterSnapshot {
            id: row.id,
            zone_id: row.zone_id,
            channel: Some(channel),
            position: Vec3::new(1.0, 2.0, 3.0),
            rotation_yaw: row.rotation_yaw,
            level: row.level,
            experience: row.experience,
            health: row.health,
            mana: row.mana,
            appearance: row.appearance.clone(),
            game_total_seconds: row.game_total_seconds,
            logged_out_at: None,
            shortcuts: None,
            progress: None,
            saved_skills: None,
            professions: None,
            item_durations: Vec::new(),
            item_rune_flags: Vec::new(),
            item_decrements: Vec::new(),
            premiums: None,
            helper: None,
            auto_loot: None,
            points: None,
            quests: ro_db::QuestSave::default(),
        })
        .await
        .unwrap();
}

/// World's answer to a transfer of `handed`, read from the queue of the instance it plays in.
async fn transfer(
    f: &Fixture,
    handed: &HandedOver,
    zone: ZoneId,
    channel: Option<u16>,
    kind: TransferKind,
    origin: &mut mpsc::Receiver<InstanceInput>,
) -> Result<TransferIssued, TransferRefusal> {
    let request = TransferRequest {
        character: handed.character,
        admission: handed.admission,
        zone,
        channel: channel.map(|n| ChannelNo::new(n).unwrap()),
        kind,
    };
    f.world.request_transfer(request).await.unwrap();
    loop {
        let input = tokio::time::timeout(Duration::from_secs(5), origin.recv())
            .await
            .unwrap()
            .unwrap();
        // The channel lists and the party changes are not the answer.
        if let InstanceInput::Transfer(answer) = input {
            assert_eq!(answer.character, handed.character);
            return answer.outcome;
        }
    }
}

/// Fills Dorion: two channels of two seats, Ali and Dan on channel 1, Bea and Cem on channel 2; Cem joins the
/// party of Bea; then Dan and Cem leave, so channel 1 has a free seat again.
#[tokio::test]
async fn selection_follows_the_party() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 2).await;
    let _d2 = dorion(&f, 2, 2).await;
    let (ali, dan, bea, cem) = (
        player(&f, "Ali", DORION).await,
        player(&f, "Dan", DORION).await,
        player(&f, "Bea", DORION).await,
        player(&f, "Cem", DORION).await,
    );
    let (ali_channel, _ali) = play(&f, &ali).await;
    let (dan_channel, dan_in) = play(&f, &dan).await;
    let (bea_channel, _bea) = play(&f, &bea).await;
    let (cem_channel, cem_in) = play(&f, &cem).await;
    assert_eq!(
        [ali_channel, dan_channel, bea_channel, cem_channel],
        [1, 1, 2, 2]
    );
    form_party(&f, &bea, &cem).await;
    leave(&f, &dan, &dan_in);
    leave(&f, &cem, &cem_in);

    assert_eq!(selected(&f, &cem).await, 2, "beside Bea, its party");
    // Vacuum guard: channel 1 had a free seat, so fill-first alone would have taken it.
    let eve = player(&f, "Eve", DORION).await;
    assert_eq!(selected(&f, &eve).await, 1);
}

/// Three channels: Ali and Dan on 1, Bea (Joe's clan) and Fay on 2, Cem (Joe's party) and Joe on 3; then
/// Dan, Fay and Joe leave. Joe goes beside its party, then, once Cem is gone, beside its clan, then, once
/// Bea left the clan, by fill-first.
#[tokio::test]
async fn then_a_clan_member() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 2).await;
    let _d2 = dorion(&f, 2, 2).await;
    let _d3 = dorion(&f, 3, 2).await;
    let mut channels = Vec::new();
    let mut players = Vec::new();
    for name in ["Ali", "Dan", "Bea", "Fay", "Cem", "Joe"] {
        let p = player(&f, name, DORION).await;
        let (channel, handed) = play(&f, &p).await;
        channels.push(channel);
        players.push((p, handed));
    }
    assert_eq!(channels, [1, 1, 2, 2, 3, 3]);
    let [
        _,
        (dan, dan_in),
        (bea, _bea_in),
        (fay, fay_in),
        (cem, cem_in),
        (joe, joe_in),
    ] = <[_; 6]>::try_from(players).unwrap_or_else(|_| panic!("the players"));
    form_party(&f, &cem, &joe).await;
    clan_projection(&f, &bea, Some(CLAN));
    clan_projection(&f, &joe, Some(CLAN));
    leave(&f, &dan, &dan_in);
    leave(&f, &fay, &fay_in);
    leave(&f, &joe, &joe_in);

    assert_eq!(selected(&f, &joe).await, 3, "the party comes first");
    leave(&f, &cem, &cem_in);
    assert_eq!(selected(&f, &joe).await, 2, "then the clan");
    // Vacuum guard: without a companion, fill-first takes channel 1, which had a seat all along.
    clan_projection(&f, &bea, None);
    assert_eq!(selected(&f, &joe).await, 1);
}

/// `full_channel_falls_back` of the plan: Bea's channel is full, so Cem goes by fill-first.
#[tokio::test]
async fn a_full_channel_is_skipped() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 2).await;
    let _d2 = dorion(&f, 2, 2).await;
    let _d3 = dorion(&f, 3, 2).await;
    let mut channels = Vec::new();
    let mut players = Vec::new();
    for name in ["Ali", "Dan", "Bea", "Fay", "Cem"] {
        let p = player(&f, name, DORION).await;
        let (channel, handed) = play(&f, &p).await;
        channels.push(channel);
        players.push((p, handed));
    }
    assert_eq!(channels, [1, 1, 2, 2, 3]);
    let [
        _,
        (dan, dan_in),
        (bea, _bea_in),
        (fay, fay_in),
        (cem, cem_in),
    ] = <[_; 5]>::try_from(players).unwrap_or_else(|_| panic!("the players"));
    form_party(&f, &bea, &cem).await;
    clan_projection(&f, &bea, Some(CLAN));
    clan_projection(&f, &cem, Some(CLAN));
    leave(&f, &dan, &dan_in);
    leave(&f, &cem, &cem_in);

    assert_eq!(
        selected(&f, &cem).await,
        1,
        "Bea and Fay hold both seats of channel 2"
    );
    // Vacuum guard: with a free seat there, Cem follows Bea.
    leave(&f, &fay, &fay_in);
    assert_eq!(selected(&f, &cem).await, 2);
}

/// Cem was last on channel 3 (K127); its party plays on channel 2; channel 1 has a free seat.
#[tokio::test]
async fn the_party_comes_before_the_stored_channel() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 2).await;
    let _d2 = dorion(&f, 2, 2).await;
    let _d3 = dorion(&f, 3, 2).await;
    let mut channels = Vec::new();
    let mut players = Vec::new();
    for name in ["Ali", "Dan", "Bea", "Fay", "Cem"] {
        let p = player(&f, name, DORION).await;
        let (channel, handed) = play(&f, &p).await;
        channels.push(channel);
        players.push((p, handed));
    }
    assert_eq!(channels, [1, 1, 2, 2, 3]);
    let [
        _,
        (dan, dan_in),
        (bea, bea_in),
        (fay, fay_in),
        (cem, cem_in),
    ] = <[_; 5]>::try_from(players).unwrap_or_else(|_| panic!("the players"));
    form_party(&f, &bea, &cem).await;
    for (p, handed) in [(&dan, &dan_in), (&fay, &fay_in), (&cem, &cem_in)] {
        leave(&f, p, handed);
    }
    store_channel(&f, &cem, 3).await;

    assert_eq!(selected(&f, &cem).await, 2, "beside Bea, not on channel 3");
    // Vacuum guard: without Bea in the game, the stored channel holds, not fill-first.
    leave(&f, &bea, &bea_in);
    assert_eq!(selected(&f, &cem).await, 3);
}

/// Cem plays in Lunaskar, its party member Bea on Dorion 2; Dorion 1 has a free seat. A gate into Dorion takes
/// Cem beside Bea.
#[tokio::test]
async fn a_zone_transfer_follows_the_party() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 2).await;
    let _d2 = dorion(&f, 2, 2).await;
    let mut lunaskar = open(&f, LUNASKAR, 1, LUNASKAR_ENDPOINT, 10).await;
    let (ali, bea, fay) = (
        player(&f, "Ali", DORION).await,
        player(&f, "Bea", DORION).await,
        player(&f, "Fay", DORION).await,
    );
    let (cem, eve) = (
        player(&f, "Cem", LUNASKAR).await,
        player(&f, "Eve", LUNASKAR).await,
    );
    let mut channels = Vec::new();
    let mut admitted = Vec::new();
    for p in [&ali, &fay, &bea, &cem, &eve] {
        let (channel, handed) = play(&f, p).await;
        channels.push(channel);
        admitted.push(handed);
    }
    assert_eq!(channels, [1, 1, 2, 1, 1]);
    let [_ali_in, fay_in, _bea_in, cem_in, eve_in] =
        <[_; 5]>::try_from(admitted).unwrap_or_else(|_| panic!("the admissions"));
    form_party(&f, &bea, &cem).await;
    leave(&f, &fay, &fay_in);

    let gate = TransferKind::Zone;
    let issued = transfer(&f, &cem_in, DORION, None, gate, &mut lunaskar).await;
    assert_eq!(issued.unwrap().channel.get(), 2, "beside Bea");
    // Vacuum guard: Eve, in no party, goes by fill-first to channel 1, which has a seat.
    let issued = transfer(&f, &eve_in, DORION, None, gate, &mut lunaskar).await;
    assert_eq!(issued.unwrap().channel.get(), 1);
}

/// Cem asks for channel 3 while its party member Bea plays beside it on channel 2, which has a free seat: the
/// asked channel stands. (Asked first, Bea's channel would be taken, and the change refused as full.)
#[tokio::test]
async fn a_channel_change_keeps_the_asked_channel() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 1).await;
    let mut d2 = dorion(&f, 2, 2).await;
    let _d3 = dorion(&f, 3, 10).await;
    let (ali, bea, cem) = (
        player(&f, "Ali", DORION).await,
        player(&f, "Bea", DORION).await,
        player(&f, "Cem", DORION).await,
    );
    let (ali_channel, ali_in) = play(&f, &ali).await;
    let (bea_channel, _bea) = play(&f, &bea).await;
    let (cem_channel, cem_in) = play(&f, &cem).await;
    assert_eq!([ali_channel, bea_channel, cem_channel], [1, 2, 2]);
    form_party(&f, &bea, &cem).await;
    leave(&f, &ali, &ali_in);

    let change = TransferKind::ChannelChange;
    let issued = transfer(&f, &cem_in, DORION, Some(3), change, &mut d2).await;
    assert_eq!(issued.unwrap().channel.get(), 3, "not beside Bea");
    // Vacuum guard: the same player, entering without a choice, goes beside Bea (fill-first: channel 1).
    leave(&f, &cem, &cem_in);
    assert_eq!(selected(&f, &cem).await, 2);
}

/// After a start of the server no projection has passed World yet: the clans' owner's roster places.
#[tokio::test]
async fn the_clan_roster_of_the_start_places_too() {
    let f = fixture(10);
    let _d1 = dorion(&f, 1, 2).await;
    let _d2 = dorion(&f, 2, 2).await;
    let mut channels = Vec::new();
    let mut players = Vec::new();
    for name in ["Ali", "Dan", "Bea"] {
        let p = player(&f, name, DORION).await;
        let (channel, handed) = play(&f, &p).await;
        channels.push(channel);
        players.push((p, handed));
    }
    assert_eq!(channels, [1, 1, 2]);
    let [_, (dan, dan_in), (bea, _bea_in)] =
        <[_; 3]>::try_from(players).unwrap_or_else(|_| panic!("the players"));
    leave(&f, &dan, &dan_in);
    let cem = player(&f, "Cem", DORION).await;
    let other = player(&f, "Eve", DORION).await;
    f.world
        .clan_roster(vec![
            (bea.character, CLAN),
            (cem.character, CLAN),
            (other.character, ClanId(8)),
        ])
        .await
        .unwrap();

    assert_eq!(selected(&f, &cem).await, 2, "beside Bea, of its clan");
    // Vacuum guard: Eve's clan plays nowhere, so it goes by fill-first.
    assert_eq!(selected(&f, &other).await, 1);
}
