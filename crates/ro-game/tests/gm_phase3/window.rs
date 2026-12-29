//! The item, set, drop, skill and trigger pages of the game's own GM window in the instance (K240 (4), Phase 8
//! Task 22): the calls go on to World for a full GM only (every one of them from everybody else: `gate.rs`),
//! the answers reach the GM's client, and the rows of edited skills reach every client. The edit itself:
//! `ro-server`, `tests/content_editor/window.rs`.

use super::*;
use ro_content::ContentHandle;
use ro_content::overrides::window::WindowRow;
use ro_game::gm::{GmAction, GmClientCall, GmDecodeError, GmOrder, WINDOW_RPCS, WindowCall};
use ro_game::instance::InstanceInput;
use ro_protocol::bits::BitCodec;
use ro_protocol::structs::{Itemtable, Kmonsteritemtable, MagicTable, MagicTrigger, SetItems};
use tokio::sync::oneshot;

const ROW: i32 = 900_001;

/// A drop page as the GM changed it: a group, an item and another group in slots 1, 5 and 8 (the page of the
/// capture of monster 50036, `docs/phase-3/blockers.md`), with other chances and a rune code.
fn drop_page() -> Kmonsteritemtable {
    Kmonsteritemtable {
        s_index: ROW,
        i_item: vec![3, 0, 0, 0, 614_200_000, 0, 0, 8_001, 0, 0, 0, 0],
        s_percent: vec![500, 0, 0, 0, 2_000, 0, 0, 30, 0, 0, 0, 0],
        ruin_type: vec![0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0],
    }
}

/// The write of the drop page `page` as the client sends it: three lists of `int32` (P9-021).
fn drop_save(page: &Kmonsteritemtable) -> social::ServerSetItemDropInfoOnServerParams {
    social::ServerSetItemDropInfoOnServerParams {
        s_index: Some(page.s_index),
        i_item: Some(page.i_item.clone()),
        s_percent: Some(page.s_percent.clone()),
        ruin_type: Some(page.ruin_type.clone()),
    }
}

/// A row struct of the client with 0 and empty texts in it, after `set`.
fn row<T: BitCodec>(set: impl FnOnce(&mut T)) -> T {
    let mut w = BitWriter::new();
    for _ in 0..8_192 {
        w.write_bit(false);
    }
    let bits = Bits::from_writer(w);
    let mut row = T::read(&mut bits.reader(), "a row of zeros").unwrap();
    set(&mut row);
    row
}

/// Every call of the pages as the client writes it, and what it is read as.
fn calls() -> Vec<(BitWriter, WindowCall)> {
    let item: Itemtable = row(|r: &mut Itemtable| {
        r.num = ROW;
        r.damage = 12;
        r.str_name = FString::new("K\u{131}l\u{131}\u{e7}");
    });
    let set: SetItems = row(|r: &mut SetItems| r.set_index = ROW);
    let magic: MagicTable = row(|r: &mut MagicTable| {
        r.i_num = ROW;
        r.cast_time = 1.5;
    });
    let trigger: MagicTrigger = row(|r: &mut MagicTrigger| r.base_num = ROW);
    let mut calls = vec![
        (
            call(
                &social::ServerGetItemDataOnServerParams { item_id: Some(ROW) },
                component(),
            ),
            WindowCall::LoadItem(ROW),
        ),
        (
            call(
                &social::ServerGetSetItemDataOnServerParams {
                    set_index: Some(ROW),
                    is_set_extra: true,
                },
                component(),
            ),
            WindowCall::LoadSet {
                index: ROW,
                is_extra: true,
            },
        ),
        (
            call(
                &social::ServerGetItemDropInfoOnServerParams { s_index: Some(ROW) },
                component(),
            ),
            WindowCall::LoadDrops(ROW),
        ),
        (
            call(&drop_save(&drop_page()), component()),
            WindowCall::SaveDrops(Box::new(drop_page())),
        ),
        (
            call(
                &social::ServerSetItemDataOnServerParams {
                    new_item_table: Some(item.clone()),
                },
                component(),
            ),
            WindowCall::Save(WindowRow::Item(Box::new(item))),
        ),
        (
            call(
                &social::ServerSetSetItemDataOnServerParams {
                    new_set_item_table: Some(set.clone()),
                    is_set_extra: false,
                },
                component(),
            ),
            WindowCall::Save(WindowRow::Set(Box::new(set.clone()))),
        ),
        (
            call(
                &social::ServerSetSetItemDataOnServerParams {
                    new_set_item_table: Some(set.clone()),
                    is_set_extra: true,
                },
                component(),
            ),
            WindowCall::Save(WindowRow::SetExtra(Box::new(set))),
        ),
        (
            call(
                &social::ServerUpdateSkillMainParams {
                    p_skill_info: Some(magic.clone()),
                },
                component(),
            ),
            WindowCall::Save(WindowRow::Magic(Box::new(magic))),
        ),
        (
            call(
                &social::ServerUpdateMagicTriggerParams {
                    p_magic_trigger: Some(trigger.clone()),
                },
                component(),
            ),
            WindowCall::Save(WindowRow::Trigger(Box::new(trigger))),
        ),
    ];
    macro_rules! effect {
        ($params:ident, $member:ident, $wire:ident, $page:ident, $key:ident) => {{
            let effect = row(|r: &mut ro_protocol::structs::$wire| r.$key = ROW);
            calls.push((
                call(
                    &social::$params {
                        $member: Some(effect.clone()),
                    },
                    component(),
                ),
                WindowCall::Save(WindowRow::$page(Box::new(effect))),
            ));
        }};
    }
    effect!(
        ServerUpdateSkillType1Params,
        p_type1_info,
        MagicType1,
        Type1,
        i_num
    );
    effect!(
        ServerUpdateSkillType2Params,
        p_type2_info,
        MagicType2,
        Type2,
        i_num
    );
    effect!(
        ServerUpdateSkillType3Params,
        p_type3_info,
        MagicType3,
        Type3,
        i_num
    );
    effect!(
        ServerUpdateSkillType4Params,
        p_type4_info,
        MagicType4,
        Type4,
        i_num
    );
    effect!(
        ServerUpdateSkillType5Params,
        p_type5_info,
        MagicType5,
        Type5,
        i_num
    );
    effect!(
        ServerUpdateSkillType6Params,
        p_type6_info,
        MagicType6,
        Type6,
        i_num
    );
    effect!(
        ServerUpdateSkillType7Params,
        p_type7_info,
        MagicType7,
        Type7,
        n_index
    );
    effect!(
        ServerUpdateSkillType8Params,
        p_type8_info,
        MagicType8,
        Type8,
        i_num
    );
    effect!(
        ServerUpdateSkillType9Params,
        p_type9_info,
        MagicType9,
        Type9,
        i_num
    );
    effect!(
        ServerUpdateSkillType18Params,
        p_type18_info,
        MagicType18,
        Type18,
        i_num
    );
    calls
}

/// A full GM's call goes on to World with every member of the row; the audit names the row's number only.
// covers: rpc:SocialSystemComponent_C.Server_GetItemDataOnServer
// covers: rpc:SocialSystemComponent_C.Server_SetItemDataOnServer
// covers: rpc:SocialSystemComponent_C.Server_GetSetItemDataOnServer
// covers: rpc:SocialSystemComponent_C.Server_SetSetItemDataOnServer
// covers: rpc:SocialSystemComponent_C.Server_GetItemDropInfoOnServer
// covers: rpc:SocialSystemComponent_C.Server_SetItemDropInfoOnServer
// covers: rpc:SocialSystemComponent_C.Server_UpdateMagicTrigger
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillMain
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType1
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType2
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType3
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType4
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType5
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType6
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType7
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType8
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType9
// covers: rpc:SocialSystemComponent_C.Server_UpdateSkillType18
#[tokio::test]
async fn a_full_gms_call_goes_on_with_the_whole_row() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let mut seen = Vec::new();
    for (bits, expected) in calls() {
        g.panel(&[bits]);
        let forward = g.forwards.try_recv().expect("handed on");
        assert_eq!(forward.gm, g.h.character);
        let expected = GmCall::Window(Box::new(expected));
        assert_eq!(forward.call, expected);
        assert_eq!(
            forward.call.audit_text(),
            format!("{} {ROW}", expected.rpc())
        );
        seen.push(expected.rpc());
    }
    for rpc in WINDOW_RPCS {
        assert!(seen.contains(&rpc), "{rpc}");
    }
    assert_eq!(g.violations("malformed_packet"), 0.0);
}

/// World has no content to change: only the server's own task serves these calls.
#[tokio::test]
async fn the_game_itself_never_edits_the_content() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    for (bits, _) in calls() {
        g.panel(&[bits]);
        let refused = g.forwarded().await;
        assert!(matches!(refused, Err(GmError::NotServed(_))), "{refused:?}");
    }
}

/// A row that is not there at all is refused: there is no row 0.
#[test]
fn a_save_without_a_row_is_malformed() {
    // The parameters of a call without its row: nothing at all (the encoder refuses to write one).
    let read = decode_gm_call(
        component().name,
        social::ServerSetItemDataOnServerParams::NAME,
        &Bits::from_writer(BitWriter::new()),
    );
    assert!(read.is_err(), "{read:?}");
}

/// The three lists of a drop page are the columns of one table (G-P8-64): lists of unequal length, or longer
/// than the client's twelve slots, are malformed, and a full GM's call with them goes nowhere. Absent lists are
/// empty ones; the edit refuses such a page with a line (`ro-server`, `tests/content_editor/window.rs`).
#[tokio::test]
async fn a_drop_page_of_unequal_lists_is_malformed() {
    let read = |p: &social::ServerSetItemDropInfoOnServerParams| {
        let mut w = BitWriter::new();
        p.encode(&mut w).unwrap();
        decode_gm_call(
            component().name,
            social::ServerSetItemDropInfoOnServerParams::NAME,
            &Bits::from_writer(w),
        )
    };
    // Vacuum guard: the page of twelve slots is read whole.
    let whole = drop_save(&drop_page());
    assert_eq!(
        read(&whole),
        Ok(Some(GmCall::Window(Box::new(WindowCall::SaveDrops(
            Box::new(drop_page())
        )))))
    );
    let mut short = whole.clone();
    short.s_percent = Some(vec![500; 11]);
    let mut long = whole.clone();
    long.ruin_type = Some(vec![0; 13]);
    let mut none = whole.clone();
    none.i_item = None;
    let thirteen = social::ServerSetItemDropInfoOnServerParams {
        s_index: Some(ROW),
        i_item: Some(vec![3; 13]),
        s_percent: Some(vec![500; 13]),
        ruin_type: Some(vec![0; 13]),
    };
    for (params, list) in [
        (&short, "sPercent"),
        (&long, "RuinType"),
        (&none, "sPercent"),
        (&thirteen, "iItem"),
    ] {
        assert_eq!(read(params), Err(GmDecodeError::Value(list)), "{params:?}");
    }
    let empty = social::ServerSetItemDropInfoOnServerParams {
        s_index: Some(ROW),
        i_item: None,
        s_percent: None,
        ruin_type: None,
    };
    let page = Kmonsteritemtable {
        s_index: ROW,
        i_item: Vec::new(),
        s_percent: Vec::new(),
        ruin_type: Vec::new(),
    };
    assert_eq!(
        read(&empty),
        Ok(Some(GmCall::Window(Box::new(WindowCall::SaveDrops(
            Box::new(page)
        )))))
    );

    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.panel(&[call(&short, component())]);
    assert!(g.forwards.try_recv().is_err(), "nothing goes on to World");
    assert_eq!(g.violations("malformed_packet"), 1.0);
    assert_eq!(g.violations("unauthorized_gm"), 0.0);
}

/// A player and a GM of the lower rank: the write of a drop page that a full GM's client would send is held
/// against the sender and goes nowhere (K240 (5); every GM request: `gate.rs`).
#[tokio::test]
async fn nobody_else_saves_a_drop_page() {
    for authority in [
        Authority::AuthorityPlayer,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let mut g = gm(authority).await;
        g.panel(&[call(&drop_save(&drop_page()), component())]);
        assert!(g.forwards.try_recv().is_err(), "{authority:?}");
        assert_eq!(g.violations("unauthorized_gm"), 1.0, "{authority:?}");
        assert_eq!(g.violations("malformed_packet"), 0.0, "{authority:?}");
    }
    // Vacuum guard: the same call from a full GM goes on.
    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.panel(&[call(&drop_save(&drop_page()), component())]);
    let forward = g.forwards.try_recv().expect("handed on");
    assert_eq!(
        forward.call,
        GmCall::Window(Box::new(WindowCall::SaveDrops(Box::new(drop_page()))))
    );
}

fn tell(g: &mut Gm, call: GmClientCall) {
    let (reply, _answer) = oneshot::channel();
    let character = g.h.character;
    g.h.input(InstanceInput::Gm(Box::new(GmOrder {
        action: GmAction::Tell { character, call },
        reply,
    })));
    g.h.update();
    g.h.ack();
}

// covers: rpc:SocialSystemComponent_C.Client_GetItemDataOnServer
// covers: rpc:SocialSystemComponent_C.Client_GetSetItemDataOnServer
// covers: rpc:SocialSystemComponent_C.Client_GetItemDropInfoOnServer
#[tokio::test]
async fn the_answers_fill_the_pages() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    // The component of the answers exists after the first call.
    g.panel(&[call(&social::ServerGmGetGameTimeParams {}, component())]);
    let mark = g.mark();
    assert!(
        ro_protocol::bits::zeroed::<SetItems>().is_some(),
        "vacuum guard: a zero row exists"
    );
    let item = social::ClientGetItemDataOnServerParams {
        is_founded: true,
        new_item_table: Some(row(|r: &mut Itemtable| r.num = ROW)),
    };
    let set = social::ClientGetSetItemDataOnServerParams {
        is_founded: false,
        // A struct parameter is always written: a page without its row carries a zero one.
        new_set_item_table: ro_protocol::bits::zeroed(),
        is_set_extra: true,
    };
    let drops = social::ClientGetItemDropInfoOnServerParams {
        is_founded: true,
        monster_item_table: Some(Kmonsteritemtable {
            s_index: 50_036,
            i_item: vec![3; 12],
            s_percent: vec![300; 12],
            ruin_type: vec![0; 12],
        }),
    };
    tell(&mut g, GmClientCall::ItemPage(Box::new(item.clone())));
    tell(&mut g, GmClientCall::SetPage(Box::new(set.clone())));
    tell(&mut g, GmClientCall::DropPage(Box::new(drops.clone())));
    assert_eq!(
        g.social_rpcs::<social::ClientGetItemDataOnServerParams>(mark),
        [item]
    );
    assert_eq!(
        g.social_rpcs::<social::ClientGetSetItemDataOnServerParams>(mark),
        [set]
    );
    assert_eq!(
        g.social_rpcs::<social::ClientGetItemDropInfoOnServerParams>(mark),
        [drops]
    );
}

/// The content with an edited skill of `mana` and its trigger.
fn edited(mana: i32) -> Content {
    let mut content = content().build().unwrap();
    let skill = row(|r: &mut MagicTable| {
        r.i_num = ROW;
        r.msp = mana;
    });
    let trigger = row(|r: &mut MagicTrigger| r.base_num = ROW);
    content.client_rows = vec![
        Arc::new(WindowRow::Magic(Box::new(skill))),
        Arc::new(WindowRow::Trigger(Box::new(trigger))),
    ];
    content
}

/// The mana costs a client was told of since `mark`, and how many triggers.
fn told(g: &Gm, mark: usize) -> (Vec<i32>, usize) {
    let skills: Vec<social::ClientUpdateSkillMainParams> = g.social_rpcs(mark);
    let triggers: Vec<social::ClientUpdateMagicTriggerParams> = g.social_rpcs(mark);
    let costs = skills.into_iter().map(|s| s.p_skill_info.unwrap().msp);
    (costs.collect(), triggers.len())
}

/// A player, no GM: the client is told of a row when it changed, one row in a tick, and not again.
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillMain
// covers: rpc:SocialSystemComponent_C.Client_UpdateMagicTrigger
#[tokio::test]
async fn every_client_is_told_of_an_edited_skill() {
    let mut g = gm(Authority::AuthorityPlayer).await;
    g.panel(&[call(&social::ServerPingParams {}, component())]);
    let mark = g.mark();
    let handle = ContentHandle::new(edited(33));
    g.h.instance.follow_content(handle.clone());
    g.h.ack();
    assert_eq!(told(&g, mark), (vec![33], 0), "one in a tick");
    for _ in 0..3 {
        g.h.ack();
    }
    assert_eq!(told(&g, mark), (vec![33], 1));

    // The edit is taken back; the trigger stays as it is.
    handle.replace(edited(20)).unwrap();
    for _ in 0..3 {
        g.h.ack();
    }
    assert_eq!(told(&g, mark), (vec![33, 20], 1));
}

/// The parameter bits of every call `R` on the controller's component since `mark`.
fn social_bits<R: Rpc>(g: &Gm, mark: usize) -> Vec<Bits> {
    let pc_channel = g.h.pc_channel();
    g.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == pc_channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            ue_client::Item::SubRpc(_, name, params) if name == R::INFO.name => Some(params),
            _ => None,
        })
        .collect()
}

/// The parameter bits a server writes for `params`.
fn written<R: Rpc>(params: &R) -> Bits {
    let mut w = BitWriter::new();
    params
        .write_params(&mut w, &mut ue_client::AnyRefs)
        .unwrap();
    Bits::from_writer(w)
}

/// A player, no GM: an edited row of each effect page of the skill editor (K240 (4), P9-020) reaches the
/// client in the call of its own page, bit for bit as the server writes it, once. The row of each page has
/// its own number, so a row told in another page's call would show.
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType1
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType2
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType3
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType4
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType5
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType6
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType7
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType8
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType9
// covers: rpc:SocialSystemComponent_C.Client_UpdateSkillType18
#[tokio::test]
async fn every_client_is_told_of_each_edited_effect_page() {
    let mut g = gm(Authority::AuthorityPlayer).await;
    g.panel(&[call(&social::ServerPingParams {}, component())]);
    let mark = g.mark();

    let mut rows = Vec::new();
    macro_rules! page {
        ($variant:ident, $wire:ident, $key:ident, $n:expr) => {{
            let r: ro_protocol::structs::$wire =
                row(|r: &mut ro_protocol::structs::$wire| r.$key = ROW + $n);
            rows.push(Arc::new(WindowRow::$variant(Box::new(r.clone()))));
            r
        }};
    }
    let type1 = page!(Type1, MagicType1, i_num, 1);
    let type2 = page!(Type2, MagicType2, i_num, 2);
    let type3 = page!(Type3, MagicType3, i_num, 3);
    let type4 = page!(Type4, MagicType4, i_num, 4);
    let type5 = page!(Type5, MagicType5, i_num, 5);
    let type6 = page!(Type6, MagicType6, i_num, 6);
    let type7 = page!(Type7, MagicType7, n_index, 7);
    let type8 = page!(Type8, MagicType8, i_num, 8);
    let type9 = page!(Type9, MagicType9, i_num, 9);
    let type18 = page!(Type18, MagicType18, i_num, 18);
    assert_eq!(rows.len(), 10, "vacuum guard: every effect page has a row");
    let mut content = content().build().unwrap();
    content.client_rows = rows;
    let handle = ContentHandle::new(content);
    g.h.instance.follow_content(handle.clone());
    // One row in a tick; the ticks after the last row tell nothing again.
    for _ in 0..20 {
        g.h.ack();
    }
    assert_eq!(g.h.session().waiting_client_rows(), 0);

    macro_rules! told {
        ($params:ident, $member:ident, $row:expr) => {{
            let expected = social::$params {
                $member: Some($row),
            };
            assert_eq!(
                g.social_rpcs::<social::$params>(mark),
                std::slice::from_ref(&expected),
                stringify!($params)
            );
            assert_eq!(
                social_bits::<social::$params>(&g, mark),
                [written(&expected)],
                stringify!($params)
            );
        }};
    }
    told!(ClientUpdateSkillType1Params, p_type1_info, type1);
    told!(ClientUpdateSkillType2Params, p_type2_info, type2);
    told!(ClientUpdateSkillType3Params, p_type3_info, type3);
    told!(ClientUpdateSkillType4Params, p_type4_info, type4);
    told!(ClientUpdateSkillType5Params, p_type5_info, type5);
    told!(ClientUpdateSkillType6Params, p_type6_info, type6);
    told!(ClientUpdateSkillType7Params, p_type7_info, type7);
    told!(ClientUpdateSkillType8Params, p_type8_info, type8);
    told!(ClientUpdateSkillType9Params, p_type9_info, type9);
    told!(ClientUpdateSkillType18Params, p_type18_info, type18);
    // Only the effect pages were edited: no skill or trigger row is told.
    assert_eq!(told(&g, mark), (Vec::new(), 0));
}

/// A client that enters later has its own files' values: it is told of every row that was ever edited, once
/// the component is there to be told.
#[tokio::test]
async fn a_client_that_enters_is_told_too() {
    let mut g = gm_with(Authority::AuthorityPlayer, edited(33)).await;
    assert_eq!(g.h.session().waiting_client_rows(), 2);
    assert_eq!(told(&g, 0), (Vec::new(), 0));
    g.panel(&[call(&social::ServerPingParams {}, component())]);
    for _ in 0..3 {
        g.h.ack();
    }
    assert_eq!(told(&g, 0), (vec![33], 1));
    assert_eq!(g.h.session().waiting_client_rows(), 0);
}
