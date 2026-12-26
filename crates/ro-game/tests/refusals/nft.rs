//! NFT is not offered (Phase 8 Task 17, K206 (4)): the window that turns a character into an NFT gets
//! an answer, so that it does not wait for ever; everything else about NFTs is refused. That the
//! client gets the empty NFT list at the entry is `ro-game::udp_join` (`join.rs`).

use super::groups::{beside_an_npc, client_call, violations};
use super::*;
use ro_protocol::enums::{CharacterNftMintOpcodes, EquipmentType, NftCostumeBonusTypes};
use ro_protocol::refusal::{Answer, refused_rpc};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use std::sync::{Arc, Mutex};

const WALLET: &str = "0x-test-wallet-1234";
const PASSWORD: &str = "test-protection-5678";

pub(super) fn mint() -> pc::CreateNftCharterParams {
    pc::CreateNftCharterParams {
        player_id: Some(1),
        wallet_address: Some(FString::new(WALLET)),
        protection_password: Some(FString::new(PASSWORD)),
    }
}

/// The mint results the client got after delivered index `from`.
fn results(h: &Harness, from: usize) -> Vec<Option<CharacterNftMintOpcodes>> {
    let channel = h.pc_channel();
    h.client.delivered[from..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            ue_client::Item::SubRpc(_, "Client_CharacterNFTMintResult", params) => Some(
                ue_client::decode::<social::ClientCharacterNftMintResultParams>(&params)
                    .result_code,
            ),
            _ => None,
        })
        .collect()
}

/// The request is counted, is no violation (the player only used a window of the client) and gets the
/// one answer "wallet not registered"; nothing changes. Two requests in one packet get one answer.
// covers: rpc:MMOPlayerController_C.CreateNftCharter
// covers: rpc:SocialSystemComponent_C.Client_CharacterNFTMintResult
#[tokio::test]
async fn a_mint_request_is_answered_and_changes_nothing() {
    let refusal = refused_rpc("MMOPlayerController_C", "CreateNftCharter").unwrap();
    assert_eq!(refusal.level, RefusalLevel::Expected);
    assert_eq!(
        refusal.answer,
        Answer::Record("rpc:SocialSystemComponent_C.Client_CharacterNFTMintResult")
    );
    let (mut h, metrics) = beside_an_npc().await;
    // The answer goes to the social component, which exists once the entry is authorised.
    h.authorize_entry();
    // The entry's own answers (the whole inventory and the rest) are not what this test looks at.
    h.tcp.drain().await;
    let before = state(&h);
    let counted = |metrics: &PrometheusHandle| {
        sample(metrics, "ro_refused_calls_total", "level=\"expected\"")
    };
    let mark = h.client.delivered.len();
    client_call(&mut h, &mint());
    let refused = Some(CharacterNftMintOpcodes::CnftMintWalletNotRegistered);
    assert_eq!(results(&h, mark), [refused]);
    assert_eq!(counted(&metrics), 1.0);

    let mark = h.client.delivered.len();
    let channel = h.pc_channel();
    let field = || ue_client::call(&mint(), &udp::MMO_PLAYER_CONTROLLER_C);
    let bunch = h.client.actor_calls(channel, true, &[field(), field()]);
    h.send(&[bunch]);
    assert_eq!(results(&h, mark), [refused]);
    assert_eq!(counted(&metrics), 3.0);

    assert_eq!(violations(&metrics), 0.0);
    assert_eq!(state(&h), before);
    // The player is told where characters are transferred, once for each packet (K245 (1)).
    let lines = h.tcp.drain().await;
    assert_eq!(lines.len(), 2, "{lines:?}");
    // The texts of the lines: their Debug form shows the bytes, not the words.
    let told: Vec<&str> = lines
        .iter()
        .filter_map(|m| match m {
            TcpMessage::WriteLogFromServer(line) => Some(line.log_text.to_str().unwrap()),
            _ => None,
        })
        .collect();
    assert_eq!(
        told,
        [ro_game::character_service::TRANSFER_LINE; 2],
        "{lines:?}"
    );
}

/// Everything the server logs while it reads and answers the request, on this thread.
#[derive(Clone, Default)]
pub(super) struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    /// Everything this thread logs goes here until the guard is dropped.
    pub(super) fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    pub(super) fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_wallet_and_password_never_reach_a_log() {
    let (mut h, _metrics) = beside_an_npc().await;
    let log = Captured::default();
    {
        let _guard = log.install();
        client_call(&mut h, &mint());
    }
    let text = log.text();
    // Vacuum guard: the refusal itself is logged.
    assert!(text.contains("CreateNftCharter"), "{text}");
    let shown = format!("{:?}", mint());
    for secret in [WALLET, PASSWORD] {
        assert!(!text.contains(secret), "in the log");
        assert!(!shown.contains(secret), "in the Debug form");
    }
}

/// Without an NFT there is nothing to put on, take off or give a bonus to: refused without an answer.
// covers: rpc:MMOPlayerController_C.NativeServerNftEquip
// covers: rpc:MMOPlayerController_C.NativeServerNftUnEquip
// covers: rpc:MMOPlayerController_C.NativeServerNftUnEquipBySlot
// covers: rpc:MMOPlayerController_C.Server_SetNFTBonus
#[tokio::test]
async fn an_nft_equip_request_is_refused() {
    let (mut h, metrics) = beside_an_npc().await;
    // The answer goes to the social component, which exists once the entry is authorised.
    h.authorize_entry();
    // The entry's own answers (the whole inventory and the rest) are not what this test looks at.
    h.tcp.drain().await;
    let before = state(&h);
    let mark = h.client.delivered.len();
    client_call(
        &mut h,
        &pc::NativeServerNftEquipParams {
            nft_token_id: Some(1),
            type_value: Some(1),
        },
    );
    client_call(
        &mut h,
        &pc::NativeServerNftUnEquipParams {
            nft_token_id: Some(1),
        },
    );
    client_call(
        &mut h,
        &pc::NativeServerNftUnEquipBySlotParams {
            slot: Some(EquipmentType::Head),
        },
    );
    client_call(
        &mut h,
        &pc::ServerSetNftBonusParams {
            item_id: Some(1),
            slot: Some(EquipmentType::Head),
            bonus_type: Some(NftCostumeBonusTypes::BonusHp),
        },
    );
    assert_eq!(violations(&metrics), 4.0);
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark);
    assert!(h.tcp.drain().await.is_empty());
}
