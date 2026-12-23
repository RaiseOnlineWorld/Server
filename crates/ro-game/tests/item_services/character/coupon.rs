//! The premium coupons and the reload of the premiums.

use super::*;

fn use_coupon(s: &mut Services, item: ItemId, slot: i32) {
    s.controller_rpc(&pc::ServerExchangePremiumCouponParams {
        item_id: Some(item.0),
        itemslot: Some(slot),
    });
}

fn active(s: &Services) -> Option<(u8, i32)> {
    s.player()
        .premiums
        .active()
        .map(|e| (e.kind.0, e.ends_at_s()))
}

// covers: rpc:MMOPlayerController_C.Server_ExchangePremiumCoupon
#[tokio::test]
async fn a_coupon_becomes_thirty_days_of_its_premium() {
    for (item, kind) in [(ELITE, ELITE_KIND), (ROYAL, ROYAL_KIND)] {
        let mut s = with(item).await;
        assert_eq!(active(&s), None, "vacuum guard");
        let end = i32::try_from(s.now().as_second()).unwrap() + COUPON_S;
        let mark = s.mark();
        use_coupon(&mut s, item, 3);
        assert_eq!(active(&s), None, "nothing before the commit");
        let record = s.answer(Ok(()));
        took(&record, item);
        let Some(ServiceChange::Premium(save)) = record.service.as_deref() else {
            panic!("the premium rows, got {:?}", record.service);
        };
        let written: Vec<_> = save
            .rows
            .iter()
            .map(|r| (r.premium_type, r.expires_at.as_second(), r.is_active))
            .collect();
        assert_eq!(written, [(i16::from(kind), i64::from(end), true)]);
        assert_eq!(active(&s), Some((kind, end)));
        assert_eq!(s.items(), []);
        let told = s.controller_calls::<social::ClientPremiumStateChangeParams>(mark);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].i_premium_time, Some(end + 3 * 3600), "local time");
        let Ok(PersistJob::Snapshot(save)) = s.jobs.try_recv() else {
            panic!("a save follows");
        };
        assert_eq!(save.premiums.unwrap().rows.len(), 1);
    }
}

#[tokio::test]
async fn a_second_coupon_adds_its_time() {
    let mut s = with(ELITE).await;
    s.set_items(&[(inv(3), scroll(ELITE)), (inv(4), held(2, ELITE, 1))]);
    use_coupon(&mut s, ELITE, 3);
    s.answer(Ok(()));
    s.no_item_job();
    let first = active(&s).unwrap().1;
    s.rest();
    use_coupon(&mut s, ELITE, 4);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(active(&s), Some((ELITE_KIND, first + COUPON_S)));
}

#[tokio::test]
async fn a_coupon_that_is_not_there_gives_nothing() {
    for (what, item, slot) in [
        ("an empty slot", ELITE, 4),
        ("another coupon", ROYAL, 3),
        ("no coupon", SWORD, 3),
        ("a slot below 0", ELITE, -1),
    ] {
        let mut s = with(ELITE).await;
        use_coupon(&mut s, item, slot);
        s.no_job();
        assert_eq!(active(&s), None, "{what}");
        assert!(matches!(&s.lines().await[..], [(_, false)]), "{what}");
    }
    // The coupon is there, but the player is fishing.
    let mut s = with(ELITE).await;
    busy(&mut s);
    use_coupon(&mut s, ELITE, 3);
    s.no_job();
    assert_eq!(active(&s), None, "fishing");
    assert!(matches!(&s.lines().await[..], [(_, false)]), "fishing");
}

/// A coupon whose commit answer is lost: the player is disconnected, and its final save leaves the
/// stored premiums alone, since they may hold the coupon's time. A refused one is saved as usual.
#[tokio::test]
async fn no_save_undoes_a_coupon_whose_outcome_is_unknown() {
    let mut s = with(ELITE).await;
    // A premium changed in this stay: every save carries the rows.
    s.set_items(&[(inv(3), scroll(ELITE)), (inv(4), held(2, ELITE, 1))]);
    use_coupon(&mut s, ELITE, 3);
    s.answer(Ok(()));
    s.no_item_job();
    s.rest();
    use_coupon(&mut s, ELITE, 4);
    assert_eq!(s.player().snapshot().premiums, None, "while it waits");
    s.next_item_job()
        .done
        .send(Err(ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    s.h.tick();
    let final_save = std::iter::from_fn(|| s.jobs.try_recv().ok())
        .find_map(|job| match job {
            PersistJob::FinalSave { snapshot, .. } => Some(snapshot),
            _ => None,
        })
        .expect("the disconnect's final save");
    assert_eq!(final_save.premiums, None);

    let mut s = with(ELITE).await;
    s.set_items(&[(inv(3), scroll(ELITE)), (inv(4), held(2, ELITE, 1))]);
    use_coupon(&mut s, ELITE, 3);
    s.answer(Ok(()));
    s.no_item_job();
    s.rest();
    use_coupon(&mut s, ELITE, 4);
    s.next_item_job()
        .done
        .send(Err(ItemTxnFailure::Conflict))
        .unwrap();
    s.h.tick();
    assert!(s.player().snapshot().premiums.is_some());
    assert_eq!(s.items().len(), 1, "the coupon is kept");
}

// covers: rpc:SocialSystemComponent_C.Server_ReloadPremiumFromDB rpc:MMOPlayerController_C.ClientUpdatePremiumInfoNotice
#[tokio::test]
async fn a_premium_reload_is_a_full_gms() {
    for (authority, shown) in [
        (AuthorityTypes::AuthorityGameMaster, 1),
        (AuthorityTypes::AuthorityPlayer, 0),
        (AuthorityTypes::AuthorityLimitedGameMaster, 0),
    ] {
        let mut s = with(NAME_SCROLL).await;
        s.player_mut().authority = authority;
        let pawn = s.h.session().actor_ids().unwrap().pawn;
        let mark = s.mark();
        s.social_rpc(&social::ServerReloadPremiumFromDbParams {
            p_user: Some(ObjectRef::new(pawn.0)),
        });
        let state = s.controller_calls::<social::ClientPremiumStateChangeParams>(mark);
        let notice = s.controller_calls::<pc::ClientUpdatePremiumInfoNoticeParams>(mark);
        assert_eq!((state.len(), notice.len()), (shown, shown), "{authority:?}");
    }
}
