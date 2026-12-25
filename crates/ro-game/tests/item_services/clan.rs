//! The clan records of a player's zone sessions (Phase 6 Task 10, `ro_game::social::clan::wire`): what each
//! request of the client asks the clans' owner, and what the client hears of its clan, both over the wire.

use std::sync::{Arc, Mutex};

use glam::Vec3;
use ro_db::clan::{ClanAuthority, ClanCurrency, Recruitment};
use ro_game::instance::InstanceInput;
use ro_game::social::clan::{ClanDraft, ClanEvent, MemberRef};
use ro_game::social::{
    ActorPorts, Asker, ClanCommand, ClanTag, MarketCommand, Port, Projection, Receipt, ShowPort,
    ShownItem, SocialDelivery, SocialEvent, SocialInput, SocialUpdate,
};
use ro_protocol::enums::Eclanyetki;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::{self, ClanMembershipSet};
use ro_protocol::{FString, TcpMessage, facts, udp};
use ro_util::{CharacterId, ClanId};
use tokio::sync::mpsc;

use crate::ue_client::call;
use crate::{Services, services};

/// Keeps what the clans are asked; the market and the shown items take nothing.
#[derive(Debug, Default)]
struct Owner(Mutex<Vec<ClanCommand>>);

impl Owner {
    /// What was asked since the last look.
    fn asked(&self) -> Vec<ClanCommand> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl Port<ClanCommand> for Owner {
    fn send(&self, _by: Asker, command: ClanCommand) -> bool {
        self.0.lock().unwrap().push(command);
        true
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

impl Port<MarketCommand> for Owner {
    fn send(&self, _by: Asker, _command: MarketCommand) -> bool {
        false
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

impl ShowPort for Owner {
    fn show(&self, _shown: ShownItem) -> bool {
        false
    }
}

/// A joined player whose instance reaches the test's clans' owner.
async fn with_an_owner() -> (Services, Arc<Owner>) {
    let s = services().await;
    let owner = Arc::new(Owner::default());
    let ports = ActorPorts {
        clan: owner.clone(),
        shows: owner.clone(),
        market: owner.clone(),
        merchants: tokio::sync::watch::channel(Default::default()).1,
        rules: ro_game::social::market::MarketRules::default(),
    };
    s.told_world.social.set(ports).unwrap();
    (s, owner)
}

/// The client calls `rpc` on its PlayerState (one tick).
fn state_rpc<R: Rpc>(s: &mut Services, rpc: &R) {
    let channel = s.h.channel_of(s.h.session().actor_ids().unwrap().state);
    let fields = [call(rpc, &udp::MMO_PLAYER_STATE_C)];
    let bunch = s.h.client.actor_calls(channel, true, &fields);
    s.h.send(&[bunch]);
}

/// Hands `input` to the player as World does, and runs the tick that takes it.
fn give(s: &mut Services, input: SocialInput) {
    let to = Asker {
        character: s.player().character,
        admission: s.h.admission,
    };
    let delivery = InstanceInput::Social(Box::new(SocialDelivery { to, input }));
    s.h.inbound.try_send(delivery).unwrap();
    s.h.tick();
}

fn tell(s: &mut Services, event: ClanEvent) {
    give(s, SocialInput::Event(SocialEvent::Clan(event)));
}

/// Each clan request of the client, over the zone's TCP and as an RPC, asks the clans' owner one command
/// with the ids and the names as the client said them; the one invited is the player the server knows.
// covers: tcp:0x27:clan_create tcp:0x27:clan_disband tcp:0x27:clan_leave tcp:0x27:clan_change_leader
// covers: tcp:0x27:clan_invite tcp:0x27:clan_invite_accept tcp:0x27:clan_invite_decline
// covers: tcp:0x27:clan_kick_member tcp:0x27:clan_set_assistant tcp:0x27:clan_donate_np
// covers: rpc:ModularPlayerCharacter_C.Server_InviteClanMember rpc:MMOPlayerState_C.ServerStatePartyInviteClan
// covers: rpc:ModularPlayerCharacter_C.Server_ClanInviteAccepted rpc:ModularPlayerCharacter_C.Server_ClanInviteRejected
// covers: rpc:ModularPlayerCharacter_C.Server_ClanMemberRemoved rpc:SocialSystemComponent_C.ServerGetGuildMemberInfo
// covers: rpc:SocialSystemComponent_C.Server_UpdateClanNotice rpc:SocialSystemComponent_C.Server_ClanNameChangeRequest
#[tokio::test]
async fn every_clan_request_asks_the_owner_once() {
    let (mut s, owner) = with_an_owner().await;
    let (mate, _) = s.h.subject(s.h.viewer_at() + Vec3::Y * 200.0);
    let invited = s.h.instance.player(mate).unwrap().player.character;
    let invited_name = s.h.instance.player(mate).unwrap().player.name.clone();
    let invited_id = i32::try_from(invited.0).unwrap();
    let level = s.player().level;
    let mut asked = Vec::new();
    for message in [
        TcpMessage::ClanCreate(tcp::ClanCreate {
            new_clan_name: "Bears".into(),
            motd: "hi".into(),
        }),
        TcpMessage::ClanDisband(tcp::ClanDisband {}),
        TcpMessage::ClanLeave(tcp::ClanLeave {}),
        TcpMessage::ClanChangeLeader(tcp::ClanChangeLeader { new_leader_id: 17 }),
        TcpMessage::ClanInvite(tcp::ClanInvite {
            target_player_id: invited_id,
        }),
        TcpMessage::ClanInviteAccept(tcp::ClanInviteAccept {
            leader_player_id: 18,
            leader_session_id: 3,
        }),
        TcpMessage::ClanInviteDecline(tcp::ClanInviteDecline {
            leader_player_id: 19,
            leader_session_id: 3,
        }),
        TcpMessage::ClanKickMember(tcp::ClanKickMember {
            target_player_name: "Cem".into(),
        }),
        TcpMessage::ClanSetAssistant(tcp::ClanSetAssistant {
            is_remove: false,
            target_player_name: "Cem".into(),
        }),
        TcpMessage::ClanSetAssistant(tcp::ClanSetAssistant {
            is_remove: true,
            target_player_name: "Cem".into(),
        }),
        TcpMessage::ClanDonateNp(tcp::ClanDonateNp { donate_np: 300 }),
    ] {
        s.h.send_tcp(message);
        asked.extend(owner.asked());
        // Out of the window that bounds the requests of a second.
        s.rest();
    }
    s.pawn_rpc(&pawn::ServerInviteClanMemberParams {
        target_id: Some(invited_id),
    });
    asked.extend(owner.asked());
    s.rest();
    state_rpc(
        &mut s,
        &ps::ServerStatePartyInviteClanParams {
            user_id: Some(invited_id),
        },
    );
    asked.extend(owner.asked());
    s.rest();
    s.pawn_rpc(&pawn::ServerClanInviteAcceptedParams {
        clan_atan_player_id: Some(20),
    });
    asked.extend(owner.asked());
    s.rest();
    s.pawn_rpc(&pawn::ServerClanInviteRejectedParams {
        clan_atan_player_id: Some(21),
    });
    asked.extend(owner.asked());
    s.rest();
    s.pawn_rpc(&pawn::ServerClanMemberRemovedParams {
        removed_player_id: Some(22),
    });
    asked.extend(owner.asked());
    s.rest();
    s.social_rpc(&social::ServerGetGuildMemberInfoParams {});
    asked.extend(owner.asked());
    s.rest();
    s.social_rpc(&social::ServerUpdateClanNoticeParams {
        new_notice: Some(FString::new("hello")),
    });
    asked.extend(owner.asked());
    s.rest();
    s.social_rpc(&social::ServerClanNameChangeRequestParams {
        new_clan_name: Some(FString::new("Foxes")),
    });
    asked.extend(owner.asked());

    let invites: Vec<_> = asked
        .iter()
        .filter_map(|command| match command {
            ClanCommand::Invite { to, by_socket } => {
                Some((to.character, to.name.clone(), *by_socket))
            }
            _ => None,
        })
        .collect();
    assert_eq!(invites, vec![(invited, invited_name, false); 3]);
    let others: Vec<_> = asked
        .into_iter()
        .filter(|command| !matches!(command, ClanCommand::Invite { .. }))
        .collect();
    let named = |name: &str| MemberRef::Name(name.to_owned());
    let expected = [
        ClanCommand::Create(ClanDraft {
            name: "Bears".to_owned(),
            symbol: 0,
            recruitment: Recruitment {
                description: "hi".to_owned(),
                ..Recruitment::default()
            },
            level,
        }),
        ClanCommand::Disband,
        ClanCommand::Leave,
        ClanCommand::SetLeader(MemberRef::Id(CharacterId(17))),
        ClanCommand::AcceptInvite(CharacterId(18)),
        ClanCommand::DeclineInvite(CharacterId(19)),
        ClanCommand::Kick(named("Cem")),
        ClanCommand::SetAssistant {
            who: named("Cem"),
            on: true,
        },
        ClanCommand::SetAssistant {
            who: named("Cem"),
            on: false,
        },
        ClanCommand::Donate {
            currency: ClanCurrency::BattlePoints,
            amount: 300,
        },
        ClanCommand::AcceptInvite(CharacterId(20)),
        ClanCommand::DeclineInvite(CharacterId(21)),
        ClanCommand::Kick(MemberRef::Id(CharacterId(22))),
        ClanCommand::Members,
        ClanCommand::Notice("hello".to_owned()),
        ClanCommand::Rename("Foxes".to_owned()),
    ];
    assert_eq!(others, expected);
}

/// What the clans' owner tells the player reaches its client as the call its window reads.
// covers: rpc:ModularPlayerCharacter_C.Client_ClanInvite rpc:ModularPlayerCharacter_C.Client_AtanPlayerNotify
// covers: rpc:SocialSystemComponent_C.Client_UpdateClanNotice rpc:SocialSystemComponent_C.Client_ClanNameChangeInfo
#[tokio::test]
async fn the_word_of_the_clans_reaches_the_client() {
    let (mut s, _) = with_an_owner().await;
    let mark = s.mark();
    tell(
        &mut s,
        ClanEvent::Invited {
            by: CharacterId(17),
            by_name: "Bea".to_owned(),
        },
    );
    for (who, accepted) in [(18, true), (19, false)] {
        let who = CharacterId(who);
        tell(&mut s, ClanEvent::Answered { who, accepted });
    }
    tell(&mut s, ClanEvent::Notice("hello".to_owned()));
    tell(&mut s, ClanEvent::Renamed("Foxes".to_owned()));
    s.h.ack();
    assert_eq!(
        s.pawn_calls::<pawn::ClientClanInviteParams>(mark),
        [pawn::ClientClanInviteParams {
            clan_atan_player_id: Some(17),
            clan_atan_player_name: Some(FString::new("Bea")),
        }]
    );
    let answers: Vec<_> = s
        .pawn_calls::<pawn::ClientAtanPlayerNotifyParams>(mark)
        .into_iter()
        .map(|call| (call.target_player_id, call.is_accepted))
        .collect();
    assert_eq!(answers, [(Some(18), true), (Some(19), false)]);
    assert_eq!(
        s.controller_calls::<social::ClientUpdateClanNoticeParams>(mark),
        [social::ClientUpdateClanNoticeParams {
            new_notice: Some(FString::new("hello")),
        }]
    );
    assert_eq!(
        s.controller_calls::<social::ClientClanNameChangeInfoParams>(mark),
        [social::ClientClanNameChangeInfoParams {
            new_clan_name: Some(FString::new("Foxes")),
        }]
    );
}

/// A clan of the player as its owner projects it: the client reads it in s2c 0x27/0x17 and hears the cape and
/// the grade that are new; the same clan again is no news.
// covers: tcp:0x27:clan_membership_set rpc:ModularPlayerCharacter_C.Client_ClanCapeSkinUpdate
// covers: rpc:ModularPlayerCharacter_C.Client_ClanGradeUpdate
#[tokio::test]
async fn a_new_clan_is_shown_with_its_cape_and_its_grade() {
    let (mut s, _) = with_an_owner().await;
    let character = s.player().character;
    let (lost, _lost) = mpsc::unbounded_channel();
    let tag = Arc::new(ClanTag {
        id: ClanId(12),
        name: "Wolves".to_owned(),
        authority: ClanAuthority::Assistant,
        grade: 2,
        cape: Some(5),
        alliance: None,
        bonuses: Vec::new(),
    });
    let update = |version| {
        let clan = SocialUpdate::Clan(Some(tag.clone()));
        SocialInput::Update(Projection::new(
            version,
            clan,
            Receipt::new(character, lost.clone()),
        ))
    };
    let memberships = |messages: Vec<TcpMessage>| -> Vec<ClanMembershipSet> {
        messages
            .into_iter()
            .filter_map(|message| match message {
                TcpMessage::ClanMembershipSet(record) => Some(record),
                _ => None,
            })
            .collect()
    };
    s.h.tcp.drain().await;
    let mark = s.mark();
    give(&mut s, update(1));
    s.h.ack();
    let none = i32::try_from(facts::TCP_PLAYER_ID_NONE).unwrap();
    let expected = ClanMembershipSet {
        actor_id: s.player().actor_id.get(),
        clan_id: 12,
        clan_authority: Eclanyetki::Assistant,
        clan_name: "Wolves".into(),
        pending_guild_invite_id: none,
        pending_guild_invite_player_id: none,
        pending_guild_invite_player_ses_id: none,
        player_clan_grade: 2,
        player_cape_skin_id: 5,
        clan_alliance_id: none,
    };
    assert_eq!(memberships(s.h.tcp.drain().await), [expected]);
    assert_eq!(
        s.pawn_calls::<pawn::ClientClanCapeSkinUpdateParams>(mark),
        [pawn::ClientClanCapeSkinUpdateParams {
            n_cape_skin_id: Some(5),
        }]
    );
    assert_eq!(
        s.pawn_calls::<pawn::ClientClanGradeUpdateParams>(mark),
        [pawn::ClientClanGradeUpdateParams {
            n_clan_grade: Some(2),
        }]
    );

    let mark = s.mark();
    give(&mut s, update(2));
    s.h.ack();
    assert!(memberships(s.h.tcp.drain().await).is_empty());
    assert!(
        s.pawn_calls::<pawn::ClientClanCapeSkinUpdateParams>(mark)
            .is_empty()
    );
    assert!(
        s.pawn_calls::<pawn::ClientClanGradeUpdateParams>(mark)
            .is_empty()
    );
}
