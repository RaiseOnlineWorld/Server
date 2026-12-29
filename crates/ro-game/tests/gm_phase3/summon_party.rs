//! `Server_GmSummonParty(strPlayerName)` (Phase 9, K383): the panel's form of the typed `/PartyTeleport`
//! (G-P8-56). A full GM's call goes to World as [`GmCall::SummonParty`], where it is the typed command's own path
//! (`ro_game::gm::forward`; its end-to-end test is `ro-server`'s `gm_panel.rs`); anyone else's is an
//! `UnauthorizedGm` violation and goes nowhere.

use super::*;

fn summon_party(player: &str) -> BitWriter {
    call(
        &social::ServerGmSummonPartyParams {
            str_player_name: name(player),
        },
        component(),
    )
}

#[tokio::test]
async fn a_player_is_refused_a_party_summon() {
    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let mut g = gm(authority).await;
        g.panel(&[summon_party("Ali_hero")]);
        assert_eq!(g.violations("unauthorized_gm"), 1.0, "{authority:?}");
        assert!(
            g.forwards.try_recv().is_err(),
            "{authority:?}: nothing for World"
        );
    }
}

// covers: rpc:SocialSystemComponent_C.Server_GmSummonParty
#[tokio::test]
async fn a_full_gms_party_summon_goes_to_world_by_name() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.panel(&[summon_party("Ali_hero")]);
    let forward = g.forwards.try_recv().unwrap();
    assert_eq!(forward.gm, g.h.character);
    assert_eq!(
        forward.call,
        GmCall::SummonParty {
            name: "Ali_hero".to_owned()
        }
    );
    assert_eq!(g.violations("unauthorized_gm"), 0.0);
}

/// The parameters decode to the call; a payload with a bit too many is refused (R-PROTO-7).
#[test]
fn the_summon_decodes_and_a_longer_payload_is_refused() {
    let class = component().name;
    let mut w = BitWriter::new();
    social::ServerGmSummonPartyParams {
        str_player_name: name("Ali_hero"),
    }
    .write_params(&mut w, &mut crate::ue_client::AnyRefs)
    .unwrap();
    let exact = Bits::from_writer(w.clone());
    assert_eq!(
        decode_gm_call(class, social::ServerGmSummonPartyParams::NAME, &exact).unwrap(),
        Some(GmCall::SummonParty {
            name: "Ali_hero".to_owned()
        })
    );
    w.write_bit(true);
    let longer = Bits::from_writer(w);
    assert!(decode_gm_call(class, social::ServerGmSummonPartyParams::NAME, &longer).is_err());
}
