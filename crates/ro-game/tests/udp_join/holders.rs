//! The holders of the game state (Phase 7 Task 26): the kings of both nations with their 16 titles
//! (`KingSystemInfo`, `KingTitleOwnerInfo`) and the owner of the castle (`CDWOptions.OwnerClanId`,
//! `CDWOptions.OwnerClanAllianceID`, and the holder of the castle's Hearth, `m_iHearthOfCrystalOwnerClan` with its
//! alliance), as the client gets them.

use super::*;

use ro_game::event::castle_war::owner::CastleOwner;
use ro_game::event::message::EventInput;
use ro_game::world::ranking::message::RankingInput;
use ro_game::world::ranking::service::KingHolders;
use ro_util::ClanId;

impl Harness {
    /// The game state's values the client got since `mark` in the bunches that carry `field`. The game state
    /// sends its world time with every update, so a bunch alone says nothing.
    fn game_states_since(
        &self,
        mark: usize,
        field: impl Fn(&SocialGameStateCRep) -> bool,
    ) -> Vec<SocialGameStateCRep> {
        let game_state = self.game_state();
        self.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == game_state)
            .filter_map(actor_props::<SocialGameStateCRep>)
            .map(|props| props.values)
            .filter(|values| field(values))
            .collect()
    }
}

fn owner_sent(rep: &SocialGameStateCRep) -> bool {
    rep.cdw_options_owner_clan_id.value().is_some()
        || rep.cdw_options_owner_clan_alliance_id.value().is_some()
        || rep.m_i_hearth_of_crystal_owner_clan.value().is_some()
        || rep
            .m_i_hearth_of_crystal_owner_clan_alliance
            .value()
            .is_some()
}

fn kings() -> KingHolders {
    let mut lunaskar = [0; 16];
    lunaskar[0] = 101; // the king
    lunaskar[1] = 102; // the queen
    lunaskar[15] = 116; // the fool: held without a tag
    let mut protean = [0; 16];
    protean[0] = 201;
    protean[8] = 209; // the bounty hunter
    KingHolders { lunaskar, protean }
}

#[tokio::test]
async fn the_game_state_shows_the_kings_and_their_titles() {
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    h.input(InstanceInput::Event(EventInput::Ranking(
        RankingInput::Kings(Arc::new(kings())),
    )));
    h.update_period();
    let sent = h.game_states_since(mark, |rep| {
        rep.king_system_info_lunaskar_king_system_details_character_id
            .value()
            .is_some()
    });
    assert_eq!(sent.len(), 1, "one update carries the holders");
    let rep = &sent[0];
    assert_eq!(
        rep.king_system_info_lunaskar_king_system_details_character_id
            .value(),
        Some(&101)
    );
    assert_eq!(
        rep.king_system_info_protean_king_system_details_character_id
            .value(),
        Some(&201)
    );
    assert_eq!(
        rep.king_title_owner_info_lunaskar_title_data_title_king
            .value(),
        Some(&101)
    );
    assert_eq!(
        rep.king_title_owner_info_lunaskar_title_data_title_queen
            .value(),
        Some(&102)
    );
    assert_eq!(
        rep.king_title_owner_info_lunaskar_title_data_title_foolish
            .value(),
        Some(&116)
    );
    assert_eq!(
        rep.king_title_owner_info_protean_title_data_title_bounty_hunter
            .value(),
        Some(&209)
    );
    // A title nobody holds keeps its class default and is not sent.
    assert_eq!(
        rep.king_title_owner_info_protean_title_data_title_queen
            .value(),
        None
    );
    // The tax beside the king is not sent (not known what the client does with it).
    assert_eq!(
        rep.king_system_info_lunaskar_king_system_details_tax_value
            .value(),
        None
    );
    // The king loses the throne: the 0 goes out, because the client holds the old number.
    let mark = h.mark();
    let mut fallen = kings();
    fallen.lunaskar[0] = 0;
    h.input(InstanceInput::Event(EventInput::Ranking(
        RankingInput::Kings(Arc::new(fallen)),
    )));
    h.update_period();
    let sent = h.game_states_since(mark, |rep| {
        rep.king_system_info_lunaskar_king_system_details_character_id
            .value()
            .is_some()
    });
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]
            .king_system_info_lunaskar_king_system_details_character_id
            .value(),
        Some(&0)
    );
}

#[tokio::test]
async fn the_game_state_shows_the_owner_of_the_castle() {
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    let owner = CastleOwner {
        clan: Some(ClanId(41)),
        alliance: Some(7),
    };
    h.input(InstanceInput::Event(EventInput::Castle(owner)));
    h.update_period();
    let sent = h.game_states_since(mark, owner_sent);
    assert_eq!(sent.len(), 1, "one update carries the owner");
    assert_eq!(sent[0].cdw_options_owner_clan_id.value(), Some(&41));
    assert_eq!(sent[0].cdw_options_owner_clan_alliance_id.value(), Some(&7));
    // The holder of the castle's Hearth is the same clan with its alliance (RE P7-R2, inferred).
    assert_eq!(sent[0].m_i_hearth_of_crystal_owner_clan.value(), Some(&41));
    assert_eq!(
        sent[0].m_i_hearth_of_crystal_owner_clan_alliance.value(),
        Some(&7)
    );
    // The tax fields of the castle stay unset (Task 23b).
    assert_eq!(sent[0].cdw_options_lunaskar_tax_percent.value(), None);
    assert_eq!(sent[0].cdw_options_tax_gold_balance.value(), None);
    // The castle loses its owner: all four go back to 0.
    let mark = h.mark();
    h.input(InstanceInput::Event(EventInput::Castle(
        CastleOwner::default(),
    )));
    h.update_period();
    let sent = h.game_states_since(mark, owner_sent);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].cdw_options_owner_clan_id.value(), Some(&0));
    assert_eq!(sent[0].cdw_options_owner_clan_alliance_id.value(), Some(&0));
    assert_eq!(sent[0].m_i_hearth_of_crystal_owner_clan.value(), Some(&0));
    assert_eq!(
        sent[0].m_i_hearth_of_crystal_owner_clan_alliance.value(),
        Some(&0)
    );
}

/// Nobody owns the castle as an instance starts: an owner of nobody changes no field.
#[tokio::test]
async fn nobody_owning_the_castle_sends_nothing() {
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    h.input(InstanceInput::Event(EventInput::Castle(
        CastleOwner::default(),
    )));
    h.update_period();
    assert!(h.game_states_since(mark, owner_sent).is_empty());
    let rep = h.instance.zone().unwrap().game_state();
    assert_eq!(rep.cdw_options_owner_clan_id.value(), None);
    assert_eq!(rep.m_i_hearth_of_crystal_owner_clan.value(), None);
    // Vacuum guard: the game state is there and replicates.
    assert!(
        !h.game_states_since(0, |_| true).is_empty(),
        "the game state replicates"
    );
}
