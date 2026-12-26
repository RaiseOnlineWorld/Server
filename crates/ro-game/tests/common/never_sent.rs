//! The messages the server never sends on purpose (catalog key `never_sent`; K112, K219 (7)) as a viewer's
//! client sees a session (`common/remote.rs`): every RPC the client read, on every actor channel, under
//! the class of the channel's actor, and every zone TCP record it read. A test runs an activity, reads
//! what the client got with [`Seen::read`] and checks with [`Seen::assert_none_never_sent`] that no
//! `never_sent` row of the generated table (`ro_protocol::refusal::never_sent`) is among it.
//!
//! The class of a channel comes from its open: the archetype `Default__<Class>` of a spawned actor, or
//! the class of a placed level actor by its name (the WorldSettings by its name). A spawned monster's
//! actor is a `BP_NPC_Base_C`, whose RPCs are `NPC_C`'s records with the monster's net cache size
//! (G-P3-36, `RPC_NET_CACHE_CLASS`): its channel is read and counted as `NPC_C`'s. A channel whose class
//! is not known stops the test: its RPCs could not be read, and an unread channel would prove nothing.
//! The RPCs of a sub-object are read as the `SocialSystemComponent_C`'s (`ue_client::items`), the one
//! component the server calls RPCs on and the one component with `never_sent` rows, but for the
//! helper component's `StartHelperClinet` (K368), which `item_services`
//! `a_running_assistant_gets_no_start_call_on_its_component` checks by the component's own NetGUID.
#![allow(
    dead_code,
    reason = "each test binary compiles this module; not all use all of it"
)]

use std::collections::{BTreeMap, BTreeSet};

use ro_game::npc::replicated::RPC_NET_CACHE_CLASS;
use ro_game::unit::LevelActorIndex;
use ro_net_ue::NetGuid;
use ro_protocol::refusal::never_sent;
use ro_protocol::tables::ClassInfo;
use ro_protocol::{TcpMessage, udp};

use crate::remote::{Harness, new_actor};
use crate::ue_client::{Item, items};

/// The prefix of an archetype's name: the class default object.
const DEFAULT_OBJECT: &str = "Default__";

/// The record ids of the `never_sent` rows of `decision` whose id starts with `prefix` (`rpc:`,
/// `rpc:NPC_C.`, `tcp:0x02:` …), in the table's order.
pub fn rows(decision: &str, prefix: &str) -> Vec<&'static str> {
    never_sent()
        .iter()
        .filter(|row| row.decision == decision && row.record.starts_with(prefix))
        .map(|row| row.record)
        .collect()
}

/// What the viewer's client got.
#[derive(Debug, Default)]
pub struct Seen {
    /// The record ids: `rpc:<class>.<name>` of every RPC, `tcp:<opcode>:<name>` of every TCP message.
    pub records: BTreeSet<String>,
    /// The bunches read per class of the channel's actor (an open, properties or calls).
    pub bunches: BTreeMap<&'static str, usize>,
    /// The TCP messages read.
    pub tcp_messages: usize,
}

impl Seen {
    /// Every bunch the client of `h` processed since its join and the TCP messages `tcp` (read from the
    /// viewer's connection by the test).
    pub fn read(h: &Harness, tcp: &[TcpMessage]) -> Self {
        let mut seen = Self::default();
        seen.read_rpcs(h);
        for msg in tcp {
            seen.read_tcp(msg);
        }
        seen
    }

    fn read_rpcs(&mut self, h: &Harness) {
        // The class of each channel, as its last open before the bunch named it.
        let mut classes: BTreeMap<u32, &'static ClassInfo> = BTreeMap::new();
        for d in h.client.delivered.iter().filter(|d| d.channel != 0) {
            if d.open {
                classes.insert(d.channel, rpc_class(class_of_open(h, d)));
            }
            let Some(class) = classes.get(&d.channel).copied() else {
                assert!(
                    d.data.is_empty(),
                    "a bunch with content on channel {} before its open",
                    d.channel
                );
                continue;
            };
            *self.bunches.entry(class.name).or_default() += 1;
            for item in items(d, class) {
                match item {
                    Item::Rpc(name, _) => {
                        self.records.insert(format!("rpc:{}.{name}", class.name));
                    }
                    Item::SubRpc(_, name, _) => {
                        let component = udp::SOCIAL_SYSTEM_COMPONENT_C.name;
                        self.records.insert(format!("rpc:{component}.{name}"));
                    }
                    Item::Open | Item::Props | Item::SubObject(_) => {}
                }
            }
        }
    }

    fn read_tcp(&mut self, msg: &TcpMessage) {
        self.tcp_messages += 1;
        if let TcpMessage::ZlibEnvelopeS2c(envelope) = msg {
            self.read_tcp(&envelope.compressed_block);
            return;
        }
        let record = ro_protocol::matrix::tcp_record(msg)
            .unwrap_or_else(|| panic!("a TCP message without a record: {msg:?}"));
        self.records.insert(record.id.to_owned());
    }

    /// Whether the client got the record `id`.
    pub fn has(&self, id: &str) -> bool {
        self.records.contains(id)
    }

    /// The bunches read on the channels of actors of `class`.
    pub fn bunches_of(&self, class: &ClassInfo) -> usize {
        self.bunches.get(class.name).copied().unwrap_or(0)
    }

    /// No row of the `never_sent` table, whatever its decision, reached the client. Returns how many
    /// rows were checked.
    pub fn assert_none_never_sent(&self) -> usize {
        let rows = never_sent();
        for row in rows {
            assert!(
                !self.has(row.record),
                "{} was sent ({}: {})",
                row.record,
                row.decision,
                row.reason
            );
        }
        rows.len()
    }
}

/// The class whose RPC records the channel of an actor of `class` carries: `NPC_C`'s with the net cache
/// size of a spawned monster's `BP_NPC_Base_C` (G-P3-36), else the class itself.
fn rpc_class(class: &'static ClassInfo) -> &'static ClassInfo {
    if class.name == udp::BP_NPC_BASE_C.name {
        RPC_NET_CACHE_CLASS
    } else {
        class
    }
}

/// The class of the actor an open bunch opens.
fn class_of_open(h: &Harness, d: &crate::ue_client::Delivered) -> &'static ClassInfo {
    let zone = h.instance.zone().expect("a zone");
    let name_of = |guid: NetGuid| -> Option<String> {
        let path = zone.netguids().lookup(guid)?.path.as_ref()?;
        path.name.to_text().ok()
    };
    let actor = new_actor(d);
    if let Some(spawn) = actor.spawn {
        let archetype = name_of(spawn.archetype)
            .unwrap_or_else(|| panic!("the archetype of channel {} is not named", d.channel));
        let class = archetype
            .strip_prefix(DEFAULT_OBJECT)
            .unwrap_or_else(|| panic!("the archetype {archetype} is no class default object"));
        return udp::CLASSES
            .iter()
            .find(|c| c.name == class)
            .unwrap_or_else(|| {
                panic!("tell this reader the class {class} (channel {})", d.channel)
            });
    }
    let name = name_of(actor.actor)
        .unwrap_or_else(|| panic!("the placed actor of channel {} is not named", d.channel));
    if name.starts_with(udp::WORLD_SETTINGS.name) {
        return &udp::WORLD_SETTINGS;
    }
    let class = (0..)
        .map_while(|i| {
            let index = LevelActorIndex::new(i)?;
            let named = zone.level_actor_name(index)?;
            Some((named == name).then(|| zone.level_actor_placement(index)))
        })
        .flatten()
        .next()
        .flatten()
        .map(|(class, _)| class)
        .unwrap_or_else(|| panic!("the placed actor {name} has no known class"));
    udp::CLASSES
        .iter()
        .find(|c| c.name == class)
        .unwrap_or_else(|| panic!("tell this reader the class {class} of {name}"))
}
