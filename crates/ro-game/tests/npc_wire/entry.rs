//! The monster entry of s2c 0x03/0x05 and the kind byte of every record (K148).

use super::*;

// covers: tcp:0x03:actor_spawn_full_list
#[tokio::test]
async fn monster_entry_extends_the_spawn_list_record() {
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let _ = tcp(&mut w).await;
    w.h.instance.npc_mut(key).unwrap().unit.health = 999;
    w.h.send_tcp(request(&[npc.actor_id.get()]));
    let got = tcp(&mut w).await;
    let list = entries(&got);
    assert_eq!(list.len(), 1, "the monster's entry");
    // Then the empty 0x03/0x06, as after every official answer that names no player.
    let identities: Vec<_> = got
        .iter()
        .filter_map(|m| match m {
            TcpMessage::ActorSpawnCompactRemoteList(l) => Some(l.entries.len()),
            _ => None,
        })
        .collect();
    assert_eq!(identities, [0]);
    let e = &list[0];
    assert_eq!(e.selector, 1);
    assert_eq!(e.actor_id, npc.actor_id.get());
    let c = &e.character;
    assert_eq!((c.max_hp, c.hp), (1500, 999));
    assert_eq!((c.mana, c.max_mana), (300, 300));
    assert_eq!(c.nation, Nation::None);
    assert_eq!(c.unit_type, UnitType::UnitMonster);
    assert!(c.full_body.is_none());
    let short = c.short_body.as_ref().expect("a monster has the short body");
    assert_eq!(short.player_name.to_ascii(), Some(MONSTER_NAME));
    assert_eq!(short.level, 12);
    assert_eq!(short.box_drop_type, 0);
    assert_eq!(short.ai_hp_turn, 0);
    assert_eq!((short.max_hp, short.hp), (1500, 999));
    assert_eq!(short.clan_id, u32::MAX, "no clan (-1)");
    assert_eq!(e.inner_sub, 3, "the name tail");
    assert_eq!(e.actor_name.as_deref(), Some(&[][..]), "an empty name");
    // A monster out of the viewer's view gets no entry.
    w.place(key, VIEWER + Vec3::X * 20_000.0, 0.0, None);
    w.update();
    w.h.send_tcp(request(&[npc.actor_id.get()]));
    assert!(entries(&tcp(&mut w).await).is_empty());
}

#[tokio::test]
async fn spawned_npc_records_carry_the_monster_kind() {
    // K148: the client keys its actors by (kind, id); every record about a spawned NPC carries the
    // kind of NPCs and monsters (1): the 0x03/0x05 entry's selector and the 0x02/0x02 actor kind.
    let mut w = Wire::new(1, 0).await;
    let (key, npc) = w.only();
    let _ = tcp(&mut w).await;
    w.h.send_tcp(request(&[npc.actor_id.get()]));
    let list = entries(&tcp(&mut w).await);
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].selector,
        u8::try_from(facts::TCP_ACTOR_MONSTER_LIST_SELECTOR).unwrap()
    );
    assert_eq!(list[0].selector, 1);
    assert_eq!(list[0].character.unit_type, UnitType::UnitMonster);
    let start = npc.unit.position;
    w.place(key, start, 0.0, Some(Vec3::new(300.0, 0.0, 0.0)));
    w.later(INTERVAL_MS);
    let moved = states(&tcp(&mut w).await);
    assert!(!moved.is_empty());
    for state in &moved {
        assert_eq!(
            state.actor_kind,
            u8::try_from(facts::TCP_POSITION_BROADCAST_ACTOR_KIND_MONSTER).unwrap()
        );
        assert_eq!(state.actor_kind, 1);
        assert_eq!(state.actor_id, npc.actor_id.get());
    }
}

#[test]
fn monster_entry_round_trips_and_a_cut_entry_is_refused() {
    let entry = ActorSpawnFullListEntries {
        selector: 1,
        actor_id: 2048,
        character: ro_protocol::tcp::ActorSpawnFullListEntriesCharacter {
            max_hp: 1500,
            hp: 1500,
            mana: 300,
            max_mana: 300,
            nation: Nation::None,
            unit_type: UnitType::UnitMonster,
            full_body: None,
            short_body: Some(
                ro_protocol::tcp::ActorSpawnFullListEntriesCharacterShortBody {
                    player_name: ro_protocol::text::AnsiString::from_ascii(MONSTER_NAME).unwrap(),
                    level: 12,
                    box_drop_type: 0,
                    ai_hp_turn: 0,
                    max_hp: 1500,
                    hp: 1500,
                    clan_id: u32::MAX,
                },
            ),
        },
        inner_sub: 3,
        post_state_value: None,
        post_state_byte: None,
        actor_name: Some(Vec::new()),
    };
    let msg = TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: vec![entry],
    });
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
    // Every cut of the record is refused, never a panic (R-PROTO-7).
    for len in 0..bytes.len() {
        assert!(decode_tcp(Dir::S2C, &bytes[..len]).is_err(), "cut at {len}");
    }
}
