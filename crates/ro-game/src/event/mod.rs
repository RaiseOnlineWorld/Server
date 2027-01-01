//! The rules of the events and dungeons as they run in an instance (Phase 7), which need nothing but their
//! input: the bonus events ([`bonus`], Task 24), the owner's share of the castle's tax ([`castle_war`], Task 23b), the collection races
//! ([`collection_race`], Task 31), dungeon entries and the group pool ([`dungeon`], Task 10), the fights of
//! everybody against everybody ([`free_for_all`], Task 17), the mount race ([`mount_race`], Task 18) and the
//! votes of a team ([`vote`], Task 16). The Five Clan crystal's machine is [`five_clan`] (K394); the lucky draw's Kill Coin is [`kill_coin`] (PN 10.0.6).
//!
//! **A running event** (Task 6): its clock, scores and result ([`run`], [`state`]), what its kind does by
//! itself ([`module`]), what it changes of the rules around it ([`rules`], [`side`]), its Lua script
//! ([`script`]), what the director and the instances tell each other ([`message`]) and what the clients are
//! told ([`notice`]). The registration for one stands in [`registration`] (Task 14). Inferno Temple's rooms run in
//! [`temple`] (Phase 11).

pub mod bonus;
pub mod castle_war;
pub mod collection_race;
pub mod dungeon;
pub mod five_clan;
pub mod free_for_all;
pub mod gifts;
pub mod kill_coin;
pub mod message;
pub mod module;
pub mod mount_race;
pub mod notice;
pub mod registration;
pub mod rules;
pub mod run;
pub mod script;
pub mod sevenfold;
pub mod side;
pub mod state;
pub mod status_wire;
pub mod temple;
pub mod titan_base;
pub mod titan_combat;
pub mod vote;
