//! The GM panel's calls in the server (Phase 8 Task 21, `ro_server::gm_panel`): the rank is looked at again,
//! an authority changes in the database and in the game, no GM gives more than an hour allows, and each call
//! leaves its row.

use super::*;
use ro_db::AccountAuthority;
use ro_game::gm::{GmAudit, GmClientCall, GmRefusal, ITEMS_PER_HOUR};
use ro_protocol::enums::AuthorityTypes as Authority;
use ro_util::AccountId;

struct Panel {
    f: Fixture,
    dorion: mpsc::Receiver<InstanceInput>,
    calls: mpsc::Sender<GmForward>,
    rows: mpsc::Receiver<GmAudit>,
    gm: CharacterId,
    ali: CharacterId,
}

impl Panel {
    /// A GM of rank `rank` and the player Ali in Dorion.
    async fn new(rank: i32) -> Self {
        let mut f = Fixture::new(false);
        let dorion = f.open(DORION, 1).await;
        let gm = f.playing_as("Boss", rank).await;
        let ali = f.playing("Ali", DORION).await;
        let (audit, rows) = mpsc::channel(16);
        f.gm.audit = Some(audit);
        let calls = spawn_gm_forward(f.gm.clone(), f.accounts.clone(), Desks::default());
        Self {
            f,
            dorion,
            calls,
            rows,
            gm,
            ali,
        }
    }

    async fn call(&self, call: GmCall) {
        let forward = GmForward { gm: self.gm, call };
        self.calls.send(forward).await.unwrap();
    }

    /// The next order of the instance, answered with `reply` where somebody waits.
    async fn order(&mut self, reply: GmReply) -> GmAction {
        let wait = async {
            loop {
                match self.dorion.recv().await.unwrap() {
                    InstanceInput::Gm(order) => {
                        let _ = order.reply.send(reply);
                        return order.action;
                    }
                    _ => continue,
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(5), wait)
            .await
            .expect("an order in time")
    }

    async fn row(&mut self) -> GmAudit {
        tokio::time::timeout(Duration::from_secs(5), self.rows.recv())
            .await
            .expect("a row in time")
            .unwrap()
    }

    async fn authority_of(&self, login: &str) -> i32 {
        let row = self.f.accounts.find_by_login(login).await.unwrap().unwrap();
        row.authority
    }

    async fn account_of(&self, login: &str) -> AccountId {
        self.f
            .accounts
            .find_by_login(login)
            .await
            .unwrap()
            .unwrap()
            .id
    }

    /// The text of a line the GM gets.
    async fn line(&mut self) -> String {
        match self.order(GmReply::Done).await {
            GmAction::Line { character, text } => {
                assert_eq!(character, self.gm);
                text
            }
            other => panic!("expected a line, got {other:?}"),
        }
    }
}

fn authority(name: &str, authority: Authority) -> GmCall {
    GmCall::UpdateAuthority {
        name: name.to_owned(),
        authority,
    }
}

fn give(count: i32) -> GmCall {
    GmCall::GiveItem {
        name: "Ali_hero".to_owned(),
        item: 389_020_000,
        count,
        plain: true,
    }
}

#[tokio::test]
async fn an_authority_change_reaches_the_database_the_game_and_the_session() {
    let mut p = Panel::new(0).await;
    let ali = p.account_of("Ali").await;
    p.call(authority("Ali_hero", Authority::AuthorityLimitedGameMaster))
        .await;
    assert_eq!(
        p.order(GmReply::Done).await,
        GmAction::Tell {
            character: p.ali,
            call: GmClientCall::AuthorityChanged(Authority::AuthorityLimitedGameMaster),
        }
    );
    assert_eq!(p.authority_of("Ali").await, 250);
    let row = p.row().await;
    assert_eq!(row.actor, Some(p.account_of("Boss").await));
    assert_eq!(row.target, Some((ali, p.ali)));
    assert_eq!(row.detail, "Server_GmUpdatePlayerAuthority 250: done");
    // The session began with the old authority: it ends.
    let key = p.f.keys[1].clone();
    let ended = async {
        while p.f.gm.world.session_account(&key).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), ended)
        .await
        .expect("the session ends");
    assert!(p.f.gm.world.session_account(&p.f.keys[0]).await.is_ok());
}

/// Nobody makes a full GM here, nobody changes the own account, and another full GM is out of reach.
#[tokio::test]
async fn nobody_rises_by_the_panel() {
    let mut p = Panel::new(0).await;
    for (name, wanted, refused) in [
        (
            "Ali_hero",
            Authority::AuthorityGameMaster,
            "authority_not_given",
        ),
        (
            "Ali_hero",
            Authority::AuthorityBanned,
            "authority_not_given",
        ),
        ("Boss_hero", Authority::AuthorityGameMaster, "own_account"),
        ("Boss_hero", Authority::AuthorityPlayer, "own_account"),
        ("Nobody_hero", Authority::AuthorityPlayer, "unknown_name"),
    ] {
        p.call(authority(name, wanted)).await;
        let row = p.row().await;
        assert!(row.detail.ends_with(refused), "{name}: {}", row.detail);
        assert!(p.line().await.starts_with("Not done: "));
    }
    p.f.accounts.set_authority("Ali", 0).await.unwrap();
    p.call(authority("Ali_hero", Authority::AuthorityPlayer))
        .await;
    assert!(p.row().await.detail.ends_with("target_is_a_gm"));
    assert_eq!(p.authority_of("Boss").await, 0);
    assert_eq!(p.authority_of("Ali").await, 0);
}

/// The instance lets only a full GM's calls through. Should one of a lower rank come here all the same, or
/// one of a GM who lost the rank in the database meanwhile, it does nothing.
#[tokio::test]
async fn a_lower_rank_is_refused_here_too() {
    for rank in [1, 250, 11, 12] {
        let mut p = Panel::new(rank).await;
        for call in [
            authority("Ali_hero", Authority::AuthorityLimitedGameMaster),
            authority("Boss_hero", Authority::AuthorityGameMaster),
            give(1),
            GmCall::MapCount,
        ] {
            p.call(call).await;
        }
        // The calls are taken in order: once the queue is free again, all four are done.
        drop(std::mem::replace(&mut p.calls, mpsc::channel(1).0));
        p.f.gm.audit = None;
        assert_eq!(p.rows.recv().await, None, "rank {rank}: no row");
        assert!(no_order(&mut p.dorion), "rank {rank}");
        assert_eq!(p.authority_of("Boss").await, rank);
        assert_eq!(p.authority_of("Ali").await, 1);
    }

    let mut p = Panel::new(0).await;
    p.f.accounts.set_authority("Boss", 1).await.unwrap();
    p.call(authority("Ali_hero", Authority::AuthorityLimitedGameMaster))
        .await;
    assert!(p.row().await.detail.ends_with("not_a_gm"));
    assert_eq!(p.authority_of("Ali").await, 1);
}

#[tokio::test]
async fn a_gm_gives_no_more_than_the_hour_allows() {
    let mut p = Panel::new(0).await;
    let most = i32::try_from(ITEMS_PER_HOUR).unwrap();
    // Refused by the instance: it does not count.
    p.call(give(most)).await;
    p.order(GmReply::Refused(ro_game::gm::GmRefusal::Busy))
        .await;
    assert!(p.row().await.detail.ends_with("refused"));
    assert!(p.line().await.contains("busy"));

    p.call(give(most)).await;
    assert!(matches!(
        p.order(GmReply::Done).await,
        GmAction::Grant { .. }
    ));
    assert_eq!(
        p.row().await.detail,
        format!("Server_GmGiveRewardItem item 389020000 x{most}: done")
    );
    // One more piece, by the panel or typed: refused before the instance hears of it.
    let typed = GmCall::Command {
        name: "GiveItem".to_owned(),
        message: "389020000".to_owned(),
    };
    for call in [give(1), typed, GmCall::BagExpansion { index: 0 }] {
        p.call(call).await;
        assert!(p.row().await.detail.ends_with("hourly_limit"));
        assert!(p.line().await.contains("within an hour"));
    }
}

/// A typed command: the answer is a line, and the row has its numbers and no name.
#[tokio::test]
async fn a_typed_command_is_answered_and_noted_without_a_name() {
    let mut p = Panel::new(0).await;
    let command = |name: &str, message: &str| GmCall::Command {
        name: name.to_owned(),
        message: message.to_owned(),
    };
    p.call(command("where", "Ali_hero")).await;
    let row = p.row().await;
    assert_eq!(row.detail, "command where: done");
    assert_eq!(row.target.map(|(_, character)| character), Some(p.ali));
    assert_eq!(p.line().await, "In Zone 1 (zone 7000)");

    p.call(command("LevelJump", "60")).await;
    let gm = p.gm;
    assert_eq!(
        p.order(GmReply::Done).await,
        GmAction::Change {
            character: gm,
            change: CharacterChange::Level(60),
        }
    );
    assert_eq!(p.row().await.detail, "command LevelJump 60: done");

    p.call(command("Banned", "Ali_hero")).await;
    assert_eq!(p.row().await.detail, "command Banned: not_served");
    assert!(p.line().await.contains("punishments"));
}

/// K291: the typed commands built for it go to the instance as their orders and leave their rows; a refused
/// one says why, after its arguments were read.
#[tokio::test]
async fn the_typed_commands_of_k291_are_ordered_and_noted() {
    let mut p = Panel::new(0).await;
    let command = |name: &str, message: &str| GmCall::Command {
        name: name.to_owned(),
        message: message.to_owned(),
    };
    let (gm, ali) = (p.gm, p.ali);

    p.call(command("whisper", "Ali_hero are you there")).await;
    let row = p.row().await;
    assert_eq!(row.detail, "command whisper: done");
    assert_eq!(row.target.map(|(_, character)| character), Some(ali));
    assert_eq!(p.line().await, "Ali_hero is online.");
    p.call(command("whisper", "Nobody hello")).await;
    assert_eq!(p.row().await.detail, "command whisper: done");
    assert_eq!(p.line().await, "Player is not online");

    p.call(command("RobItem", "4")).await;
    assert_eq!(
        p.order(GmReply::Done).await,
        GmAction::DestroyItem {
            character: gm,
            slot: 4
        }
    );
    assert_eq!(p.row().await.detail, "command RobItem 4: done");

    p.call(command("NpcKill", "52021")).await;
    assert_eq!(
        p.order(GmReply::Done).await,
        GmAction::KillNearest {
            near: gm,
            npc: NpcId(52_021)
        }
    );
    assert_eq!(p.row().await.detail, "command NpcKill 52021: done");

    p.call(command("Hide", "Ali_hero")).await;
    assert_eq!(
        p.order(GmReply::Refused(GmRefusal::NotAGmCharacter)).await,
        GmAction::Hide {
            character: ali,
            hide: true
        }
    );
    let row = p.row().await;
    assert_eq!(row.detail, "command Hide: refused");
    assert_eq!(row.target.map(|(_, character)| character), Some(ali));
    assert!(p.line().await.contains("only the character of a GM"));

    // `/Cutoff Nick`, a `System` row sent the same way (inferred): the panel's disconnect.
    p.call(command("Cutoff", "Ali_hero")).await;
    assert_eq!(
        p.order(GmReply::Done).await,
        GmAction::Disconnect { character: ali }
    );
    let row = p.row().await;
    assert_eq!(row.detail, "command Cutoff: done");
    assert_eq!(row.target.map(|(_, character)| character), Some(ali));

    // `/spy` is served since K368 (P9-452); `/zblock` is still refused: its effect is not known (G-P8-56).
    for (name, message, kind, said) in [
        ("zblock", "Ali_hero", "not_served", "not known"),
        ("ModifyEventScore", "3 4", "not_served", "own room"),
        ("ModifyEventScore", "3", "out_of_range", "score"),
    ] {
        p.call(command(name, message)).await;
        let row = p.row().await;
        assert!(row.detail.ends_with(&format!(": {kind}")), "{}", row.detail);
        assert!(p.line().await.contains(said), "{name} {message}");
    }
}

/// A party member as the party code builds it.
fn member(character: CharacterId) -> ro_game::party::PartyMember {
    ro_game::party::PartyMember {
        character,
        player_id: ro_game::party::PartyMember::wire_id(character).unwrap(),
        name: format!("member{}", character.0),
        class: 101,
        level: 1,
        awake_level: 0,
        channel: None,
        vitals: ro_game::party::PartyVitals::default(),
    }
}

/// G-P8-56: `/PartyTeleport <name>` brings every member of that player's party that plays to the GM, each by the
/// GM's summon; a player in no party is answered so.
#[tokio::test]
async fn a_party_comes_to_the_gm_by_the_name_of_one_member() {
    use ro_game::party::{PartyCommand, PartyUpdate};
    let mut p = Panel::new(0).await;
    let kaan = p.f.playing("Kaan", DORION).await;
    let (gm, ali) = (p.gm, p.ali);
    let typed = GmCall::Command {
        name: "PartyTeleport".to_owned(),
        message: "Ali_hero".to_owned(),
    };
    p.call(typed.clone()).await;
    assert_eq!(p.row().await.detail, "command PartyTeleport: not_served");
    assert!(p.line().await.contains("no party"));

    let world = p.f.gm.world.clone();
    let mut updates = world.subscribe_party();
    let invite = PartyCommand::Invite {
        to: kaan,
        mixed_nations: false,
    };
    world
        .party_command(member(ali), invite)
        .await
        .unwrap()
        .unwrap();
    let party = loop {
        if let PartyUpdate::Invited { invite, .. } = updates.recv().await.unwrap() {
            break invite.party;
        }
    };
    world
        .party_command(member(kaan), PartyCommand::Accept(party))
        .await
        .unwrap()
        .unwrap();

    p.call(typed).await;
    let at = Vec3::new(1.0, 2.0, 3.0);
    let mut placed = Vec::new();
    for _ in 0..2 {
        let located = GmReply::Located {
            zone: DORION,
            position: at,
        };
        assert_eq!(p.order(located).await, GmAction::Locate { character: gm });
        match p.order(GmReply::Done).await {
            GmAction::Place {
                character,
                position,
            } => placed.push((character, position)),
            other => panic!("expected a placement, got {other:?}"),
        }
    }
    assert_eq!(placed, [(ali, at), (kaan, at)]);
    let row = p.row().await;
    assert_eq!(row.detail, "command PartyTeleport: done");
    assert_eq!(row.target.map(|(_, character)| character), Some(ali));
    assert_eq!(p.line().await, "2 of 2 members of the party come.");
}

/// K383: the panel's `Server_GmSummonParty(strPlayerName)` is the typed `/PartyTeleport` (G-P8-56): every member of
/// the named player's party that plays comes to the GM, each by the GM's summon, and the GM reads the count; a player
/// in no party is answered so.
// covers: rpc:SocialSystemComponent_C.Server_GmSummonParty
#[tokio::test]
async fn the_panels_party_summon_brings_the_party_to_the_gm() {
    use ro_game::party::{PartyCommand, PartyUpdate};
    let mut p = Panel::new(0).await;
    let kaan = p.f.playing("Kaan", DORION).await;
    let (gm, ali) = (p.gm, p.ali);
    let summon = GmCall::SummonParty {
        name: "Ali_hero".to_owned(),
    };
    p.call(summon.clone()).await;
    assert_eq!(p.row().await.detail, "Server_GmSummonParty: not_served");
    assert!(p.line().await.contains("no party"));

    let world = p.f.gm.world.clone();
    let mut updates = world.subscribe_party();
    let invite = PartyCommand::Invite {
        to: kaan,
        mixed_nations: false,
    };
    world
        .party_command(member(ali), invite)
        .await
        .unwrap()
        .unwrap();
    let party = loop {
        if let PartyUpdate::Invited { invite, .. } = updates.recv().await.unwrap() {
            break invite.party;
        }
    };
    world
        .party_command(member(kaan), PartyCommand::Accept(party))
        .await
        .unwrap()
        .unwrap();

    p.call(summon).await;
    let at = Vec3::new(4.0, 5.0, 6.0);
    let mut placed = Vec::new();
    for _ in 0..2 {
        let located = GmReply::Located {
            zone: DORION,
            position: at,
        };
        assert_eq!(p.order(located).await, GmAction::Locate { character: gm });
        match p.order(GmReply::Done).await {
            GmAction::Place {
                character,
                position,
            } => placed.push((character, position)),
            other => panic!("expected a placement, got {other:?}"),
        }
    }
    assert_eq!(placed, [(ali, at), (kaan, at)]);
    let row = p.row().await;
    assert_eq!(row.detail, "Server_GmSummonParty: done");
    assert_eq!(row.target.map(|(_, character)| character), Some(ali));
    assert_eq!(p.line().await, "2 of 2 members of the party come.");
}
