//! `Server_ExecuteServerCommand(Command, Message)`: what a GM types into the chat (Phase 8 Task 21, K291).
//! The client knows 37 names, its `DT_ChatCommands` rows of type `Server` (`docs/phase-8/re-gm.md` RE8-7,
//! `docs/phase-4/re-a1-chat-commands-emotes.md`), and shows how each is used (`Usage`), which gives the
//! order of the arguments. A command without a name of a player is about the GM itself. Each name is one
//! of the commands we have, with the same checks and the same audit, or is refused by its name after its
//! arguments were read; `docs/phase-8/gm-chat-commands.md` has the table and the reason of each refusal.
//!
//! One GM command of a `System` row, `/Cutoff`, reaches the server the same way (inferred,
//! `docs/phase-4/re-live-batch2-20261223.md`); it is the panel's disconnect.
//!
//! The client lets **every** player type them, so one of the 37 from a player is no sign of a changed
//! client: a violation of level `low`, which never has a consequence. Another name is `medium`.
//!
//! `Message` is data: at most [`MAX_MESSAGE_CHARS`] characters, split at blanks, each argument parsed for
//! what it has to be. It is never logged; the audit has the numbers in it only.
//!
//! The five commands of an event room (`/PauseEvent`, `/ForceCloseEvent`, `/ModifyEventTime`,
//! `/ModifyEventScore`, `/RebaseUsers`) act on the room the GM stands in ([`Typed::Event`]): its instance holds
//! the run and carries them out itself (`instance/event/gm.rs`, Phase 8 Task 21). On the official server every
//! room is a process of its own, and the commands work on the `MMOEventRoom` of that process
//! (`docs/phase-4/re-class-defaults.md`); what each does beyond its row's description is `guessed`.

use glam::Vec3;
use ro_protocol::enums::{EPunishmentTypes, Nation};
use ro_util::{CharacterId, ItemId, NpcId, ZoneId};

use super::{GmCommand, GmError, character, spawn};
use crate::jail::{JAIL_ZONE, JailOrder, JailTerm};

/// The longest message that is looked at: the chat's line limit.
pub const MAX_MESSAGE_CHARS: usize = 255;

/// What becomes of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    /// `/time`.
    Time,
    /// `/MapCount <MapName>`.
    MapCount,
    /// `/where playername`.
    Where,
    /// `/Teleport <name>`: the GM goes to the player, as the panel's `Server_GmTeleport` without
    /// `isSummon` (guessed: the usage names no direction).
    Teleport,
    /// `/ch <name>`: the player comes to the GM, as the panel's `Server_GmTeleport` with `isSummon` (P11-024,
    /// guessed: RE be6a1728c and 7b6631e44 read the GM actions "Teleport" and "Summon" over that one call and
    /// pair `/ch` with "Summon"; the native command parser that binds it is not read).
    Bring,
    /// `/GiveItem <ItemID>`: one piece.
    GiveItem,
    /// `/RobItem <Slot>` ("Item Silme", item deletion): the item in that slot of the GM's own inventory is
    /// destroyed, as the client's own `DestroyInventoryStack(slot)` (guessed: the slot is counted as that
    /// call counts it).
    RobItem,
    /// `/RaceChange <RaceID>`.
    Race,
    /// `/ChangePlayerClass <ClassId>`.
    Class,
    /// `/NationChange <1> Orc <2> Human`.
    Nation,
    /// `/AllPointChange` ("resets all points").
    ResetStats,
    /// `/AllSkillPointChange`.
    ResetSkills,
    /// `/ResetPlayerLvl` ("makes the player level 1").
    LevelOne,
    /// `/LevelJump <level>`: to that level (guessed: not by that many).
    Level,
    /// `/Goto X Y Z`.
    GoTo,
    /// `/zc <zone number>`: the GM itself. Ours: `/zc 5500 <name> <10, 30 or 60>` sends a player to Exile Island
    /// and `/zc 5500 <name> 0` lets it out. The client knows no command for it and sends only names of its
    /// table, with whatever is typed behind them.
    Zone,
    /// `/Hide <name>` (`true`) and `/UnHide <name>`: the GM mode `HideGmMode` of the panel on the named
    /// character, which must be a GM's (guessed: the usage names a player, the panel's mode is the only
    /// hiding the client knows).
    Hide(bool),
    /// `/ReLoadMagic <1 or 2>`: the server reads its skill tables again from the content database and tells
    /// the clients `ReloadMagicClinet` (K371). The server wiring carries it out ([`reload_magic_asked`]); which of
    /// the two the argument picks is guessed: both read again.
    ReloadMagic,
    /// `/spy <name>` ("Detect if player using macro"): the named player's macro watch is armed for the GM, or
    /// ended when it runs (K368, P9-452: the client's `ClientSpyMod` toggles).
    Spy,
    /// `/NpcKill NpcTarget`: the nearest living monster of that number in the GM's instance dies (guessed:
    /// the argument is the monster's number, the target of the GM's client does not come along).
    NpcKill,
    /// `/whisper <name> <message>` ("Karakter online mi kontrol", is the character online): a line says
    /// whether it plays. The message is not delivered (guessed: the description names the check only).
    Whisper,
    /// `/SpawnMonster <MonsterID> <Count> <Radius> …`; the other four are read and not served, as with the
    /// panel.
    Spawn,
    /// `/Cutoff Nick` (a `System` row): the named player leaves the game, as by the panel's
    /// `Server_GmDisconnectPlayer` (inferred: `docs/phase-4/re-live-batch2-20261223.md`).
    Cutoff,
    /// `/Mute`, `/DisableAttack`, `/Banned <name>` (given) and their `Un…` (lifted): a punishment of Phase 6's one
    /// store without an end (K293 (1)).
    Sanction(Sanction, bool),
    /// `/PartyTeleport <name>`: the named player's party comes to the GM, as the panel's `Server_GmSummonParty`
    /// (re-gm.md).
    PartyTeleport,
    /// A command about the event room the GM stands in.
    Event(EventUse),
    /// Refused after its arguments were read, and why.
    No(Args, &'static str),
}

/// The arguments of a refused command, as its `Usage` shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Args {
    /// A player's name.
    Name,
    /// `1` the server or `2` the client (`/ReLoadMagic`).
    ServerOrClient,
    /// A port (`/zcpvp MapPort`).
    Port,
}

/// The commands of an event room, as their `Usage` shows their arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EventUse {
    /// `/PauseEvent` (shortcut `/pausescore`): no argument, whatever follows is not looked at.
    Pause,
    /// `/ForceCloseEvent`: no argument.
    Close,
    /// `/ModifyEventTime dk`: minutes.
    Time,
    /// `/ModifyEventScore NewATeamScore NewBTeamScore`.
    Score,
    /// `/RebaseUsers <0> Both Team <1> Team A <2> Team B`.
    Rebase,
}

/// `/zcpvp MapPort`: the official server runs every pvp map as a process of its own, reached by its port; our
/// rooms are instances without a port, and what the number names here is open (questions.md P8-G3-1).
const PVP: &str =
    "where `MapPort` leads is not known: the rooms of this server have no port of their own";

/// The longest time `/ModifyEventTime` gives, minutes: a day, the bound of the admin API's `event_time` (guessed).
pub const MAX_EVENT_MINUTES: u32 = 1440;

/// The 37 names, in the client's order.
const COMMANDS: [(&str, Use); 37] = [
    ("Time", Use::Time),
    ("GiveItem", Use::GiveItem),
    ("RobItem", Use::RobItem),
    ("RaceChange", Use::Race),
    ("MapCount", Use::MapCount),
    ("ReLoadMagic", Use::ReloadMagic),
    ("ChangePlayerClass", Use::Class),
    ("AllSkillPointChange", Use::ResetSkills),
    ("AllPointChange", Use::ResetStats),
    ("ResetPlayerLvl", Use::LevelOne),
    ("LevelJump", Use::Level),
    ("NationChange", Use::Nation),
    ("Goto", Use::GoTo),
    ("zonechange", Use::Zone),
    ("Teleport", Use::Teleport),
    ("ch", Use::Bring),
    ("PartyTeleport", Use::PartyTeleport),
    ("Mute", Use::Sanction(Sanction::Mute, true)),
    ("UnMute", Use::Sanction(Sanction::Mute, false)),
    (
        "DisableAttack",
        Use::Sanction(Sanction::DisableAttack, true),
    ),
    (
        "UnDisableAttack",
        Use::Sanction(Sanction::DisableAttack, false),
    ),
    ("Banned", Use::Sanction(Sanction::Ban, true)),
    ("UnBanned", Use::Sanction(Sanction::Ban, false)),
    ("Hide", Use::Hide(true)),
    ("UnHide", Use::Hide(false)),
    ("NpcKill", Use::NpcKill),
    ("whisper", Use::Whisper),
    ("where", Use::Where),
    ("spy", Use::Spy),
    (
        "zblock",
        Use::No(
            Args::Name,
            "what the blocked client does, and how the block ends, is not known",
        ),
    ),
    ("zcpvp", Use::No(Args::Port, PVP)),
    ("PauseEvent", Use::Event(EventUse::Pause)),
    ("ForceCloseEvent", Use::Event(EventUse::Close)),
    ("ModifyEventTime", Use::Event(EventUse::Time)),
    ("ModifyEventScore", Use::Event(EventUse::Score)),
    ("RebaseUsers", Use::Event(EventUse::Rebase)),
    ("SpawnMonster", Use::Spawn),
];

/// The GM commands of the client's `System` rows that reach the server the same way: `Command` is the
/// row's name, `Message` the nick (inferred, `docs/phase-4/re-live-batch2-20261223.md`).
const SYSTEM_COMMANDS: [(&str, Use); 1] = [("Cutoff", Use::Cutoff)];

/// A punishment of a typed command (K293 (1)): it closes one thing and lasts until its `Un…` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sanction {
    /// `/Mute`: every chat line.
    Mute,
    /// `/DisableAttack`: attacks and skills.
    DisableAttack,
    /// `/Banned`: the login.
    Ban,
}

impl Sanction {
    /// The kind it is stored as (`EPunishmentTypes`; `docs/phase-8/re-gm.md` P6-R6).
    pub const fn kind(self) -> EPunishmentTypes {
        match self {
            Self::Mute => EPunishmentTypes::ChatPunishment,
            Self::DisableAttack => EPunishmentTypes::AttackAndSkillPunishment,
            Self::Ban => EPunishmentTypes::LoginPunishment,
        }
    }

    /// Whether it is given to the whole account rather than to the named character: a ban closes the login of
    /// the account (guessed: the usage names a character, and a ban of one character would leave the account
    /// its others).
    pub const fn is_of_the_account(self) -> bool {
        matches!(self, Self::Ban)
    }
}

/// The teams `/RebaseUsers` sends back to their base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Teams {
    /// `0`: both.
    Both,
    /// `1`: team A, the first team of the room.
    A,
    /// `2`: team B, the second.
    B,
}

impl Teams {
    /// Whether team `team` (1 or 2, as a run numbers them) is one of them.
    pub const fn holds(self, team: u8) -> bool {
        match self {
            Self::Both => matches!(team, 1 | 2),
            Self::A => team == 1,
            Self::B => team == 2,
        }
    }
}

/// A command about the event room the GM stands in (Phase 8 Task 21; the effects are `guessed` from the rows'
/// descriptions, `docs/phase-8/gm-chat-commands.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventOrder {
    /// `/PauseEvent`: the fight stands, or goes on after its countdown when it stands already.
    Pause,
    /// `/ForceCloseEvent`: the fight ends now and its result is decided as at the end of its time.
    Close,
    /// `/ModifyEventTime dk`: the fight ends so many minutes from now.
    Minutes(u32),
    /// `/ModifyEventScore A B`: the scores of team A and team B.
    Scores([u32; 2]),
    /// `/RebaseUsers t`: the players of those teams go back to their base.
    Rebase(Teams),
}

/// A typed punishment command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanctionOrder {
    /// The player's name, as typed.
    pub player: String,
    /// What it closes.
    pub sanction: Sanction,
    /// Given; otherwise lifted.
    pub give: bool,
}

/// What a typed command asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Typed {
    /// The server's time.
    Time,
    /// The players in the maps whose name holds this text; empty: every map.
    MapCount(String),
    /// Where the player of this name is.
    Where(String),
    /// Whether the player of this name plays.
    Online(String),
    /// The GM goes to the player of this name.
    GoTo(String),
    /// The player of this name comes to the GM (`/ch`, guessed).
    Bring(String),
    /// The player of this name leaves the game (a leave with its final save).
    Disconnect(String),
    /// The character of this name is hidden (`hide`) or shown again.
    /// The macro watch of the player of this name is armed for the GM, or ended (K368, P9-452).
    Spy(String),
    /// The skill tables are read again (K371); the server wiring carries it out.
    ReloadMagic,
    Hide {
        /// The character's name.
        player: String,
        /// Hidden; otherwise shown again.
        hide: bool,
    },
    /// A player goes to Exile Island or leaves it.
    Jail(JailOrder),
    /// A punishment of the one store is given or lifted; `ro-server` carries it out (`gm_panel.rs`).
    Sanction(SanctionOrder),
    /// The party of the player of this name comes to the GM.
    PartyTeleport(String),
    /// A command about the event room the GM stands in; its instance carries it out.
    Event(EventOrder),
    /// A command about the GM itself.
    Command(GmCommand),
}

/// The name as the table writes it, whatever its case; `None` for none of the 37 and of
/// `SYSTEM_COMMANDS`.
pub fn known(name: &str) -> Option<&'static str> {
    find(name).map(|(name, _)| name)
}

fn find(name: &str) -> Option<(&'static str, Use)> {
    COMMANDS
        .into_iter()
        .chain(SYSTEM_COMMANDS)
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
}

/// The words of a message.
struct Words<'a>(std::str::SplitWhitespace<'a>);

impl Words<'_> {
    /// The next word as a `T`; [`GmError::OutOfRange`] with `what` when it is missing or no `T`.
    fn word<T: std::str::FromStr>(&mut self, what: &'static str) -> Result<T, GmError> {
        self.0
            .next()
            .and_then(|word| word.parse().ok())
            .ok_or(GmError::OutOfRange(what))
    }

    /// The next word, if there is one, as a `T`; [`GmError::OutOfRange`] with `what` when it is no `T`.
    fn optional<T: std::str::FromStr>(&mut self, what: &'static str) -> Result<Option<T>, GmError> {
        self.0
            .next()
            .map(|word| word.parse().map_err(|_| GmError::OutOfRange(what)))
            .transpose()
    }
}

/// The player named by `message`: all of it, without the blanks around it.
fn player(message: &str) -> Result<String, GmError> {
    let name = message.trim();
    if name.is_empty() {
        Err(GmError::OutOfRange("name"))
    } else {
        Ok(name.to_owned())
    }
}

/// Reads the arguments `args` of a refused command, so that a wrong one is answered as wrong.
fn read_args(args: Args, message: &str) -> Result<(), GmError> {
    let mut words = Words(message.split_whitespace());
    match args {
        Args::Name => {
            player(message)?;
        }
        Args::ServerOrClient => {
            if !matches!(words.word::<u8>("server or client")?, 1 | 2) {
                return Err(GmError::OutOfRange("server or client"));
            }
        }
        Args::Port => {
            if words.word::<u16>("port")? == 0 {
                return Err(GmError::OutOfRange("port"));
            }
        }
    }
    Ok(())
}

/// Whether `call` asks the server to read its skill tables again (K371): the panel's
/// `Server_SocialCommand_ReloadMagic` or a typed `/ReLoadMagic` that reads. The server wiring carries it out,
/// for a full GM, checked at each call.
pub fn reload_magic_asked(gm: CharacterId, call: &super::GmCall) -> bool {
    match call {
        super::GmCall::NotOffered(super::NotOffered::ReloadMagic) => true,
        super::GmCall::Command { name, message } => {
            matches!(read(gm, name, message), Ok(Typed::ReloadMagic))
        }
        _ => false,
    }
}

/// Reads the arguments of a command of an event room.
fn event_order(what: EventUse, message: &str) -> Result<EventOrder, GmError> {
    let mut words = Words(message.split_whitespace());
    Ok(match what {
        EventUse::Pause => EventOrder::Pause,
        EventUse::Close => EventOrder::Close,
        EventUse::Time => {
            let minutes = u32::try_from(words.word::<i32>("minutes")?)
                .ok()
                .filter(|minutes| *minutes <= MAX_EVENT_MINUTES)
                .ok_or(GmError::OutOfRange("minutes"))?;
            EventOrder::Minutes(minutes)
        }
        EventUse::Score => EventOrder::Scores([words.word("score")?, words.word("score")?]),
        EventUse::Rebase => EventOrder::Rebase(match words.word::<u8>("team")? {
            0 => Teams::Both,
            1 => Teams::A,
            2 => Teams::B,
            _ => return Err(GmError::OutOfRange("team")),
        }),
    })
}

/// Reads the command `name` with `message` of the GM `gm`.
///
/// # Errors
/// [`GmError::NotServed`] for a name that is not offered or none of the 37, [`GmError::OutOfRange`] with
/// the argument that is missing or wrong.
pub fn read(gm: CharacterId, name: &str, message: &str) -> Result<Typed, GmError> {
    let (_, what) = find(name).ok_or(GmError::NotServed("there is no such command"))?;
    if message.chars().count() > MAX_MESSAGE_CHARS {
        return Err(GmError::OutOfRange("message"));
    }
    let mut words = Words(message.split_whitespace());
    let command = match what {
        Use::No(args, why) => {
            read_args(args, message)?;
            return Err(GmError::NotServed(why));
        }
        Use::Event(what) => return event_order(what, message).map(Typed::Event),
        Use::Time => return Ok(Typed::Time),
        Use::MapCount => return Ok(Typed::MapCount(message.trim().to_owned())),
        Use::Where => return player(message).map(Typed::Where),
        Use::Teleport => return player(message).map(Typed::GoTo),
        Use::Bring => return player(message).map(Typed::Bring),
        Use::Cutoff => return player(message).map(Typed::Disconnect),
        Use::PartyTeleport => return player(message).map(Typed::PartyTeleport),
        Use::Sanction(sanction, give) => {
            return player(message).map(|player| {
                Typed::Sanction(SanctionOrder {
                    player,
                    sanction,
                    give,
                })
            });
        }
        Use::Hide(hide) => {
            return player(message).map(|player| Typed::Hide { player, hide });
        }
        Use::Spy => return player(message).map(Typed::Spy),
        Use::ReloadMagic => {
            read_args(Args::ServerOrClient, message)?;
            return Ok(Typed::ReloadMagic);
        }
        Use::Whisper => {
            // The name is the first word; the message behind it is not looked at.
            let name = words.0.next().ok_or(GmError::OutOfRange("name"))?;
            return Ok(Typed::Online(name.to_owned()));
        }
        Use::GiveItem => GmCommand::GiveItem {
            character: gm,
            item: ItemId(words.word("item")?),
            count: 1,
        },
        Use::RobItem => GmCommand::DestroyItem {
            character: gm,
            slot: words.word("slot")?,
        },
        Use::NpcKill => GmCommand::KillNearest {
            near: gm,
            npc: NpcId(words.word("monster")?),
        },
        Use::Race => GmCommand::SetRace {
            character: gm,
            race: character::race(words.word("race")?)?,
        },
        Use::Class => GmCommand::SetClass {
            character: gm,
            class: character::class(words.word("class")?)?,
        },
        Use::Nation => GmCommand::SetNation {
            character: gm,
            nation: Nation::try_from(words.word::<u8>("nation")?)
                .map_err(|_| GmError::OutOfRange("nation"))?,
        },
        Use::ResetStats | Use::ResetSkills => GmCommand::ResetStatSkill {
            character: gm,
            stats: what == Use::ResetStats,
        },
        Use::LevelOne => GmCommand::SetLevel {
            character: gm,
            level: 1,
        },
        Use::Level => GmCommand::SetLevel {
            character: gm,
            level: words.word("level")?,
        },
        Use::GoTo => {
            let mut at = [0.0_f32; 3];
            for part in &mut at {
                *part = words.word("position")?;
            }
            GmCommand::MoveToPosition {
                character: gm,
                position: Vec3::from_array(at),
            }
        }
        Use::Zone => {
            let zone = ZoneId(words.word("zone")?);
            if let Some(player) = words.0.next().filter(|_| zone == JAIL_ZONE) {
                let minutes: i32 = words.word("minutes")?;
                let term = match minutes {
                    0 => None,
                    _ => Some(JailTerm::of_minutes(minutes).ok_or(GmError::OutOfRange("minutes"))?),
                };
                return Ok(Typed::Jail(JailOrder {
                    player: player.to_owned(),
                    term,
                }));
            }
            GmCommand::Teleport {
                character: gm,
                zone: Some(zone),
                position: None,
            }
        }
        Use::Spawn => {
            let npc = NpcId(words.word("monster")?);
            // A command typed with the monster alone brings one, where the GM stands.
            let count = words
                .optional::<i32>("count")?
                .map_or(Ok(1), spawn::count)?;
            let radius_cm = words
                .optional::<f32>("radius")?
                .map_or(Ok(0.0), spawn::radius)?;
            // `IsMapMonster`, `DeathTime`, `RespawnTime`, `SlotRadius`: read, not served.
            for what in ["map monster", "death time", "respawn time", "slot radius"] {
                if words
                    .optional::<f64>(what)?
                    .is_some_and(|value| !value.is_finite())
                {
                    return Err(GmError::OutOfRange(what));
                }
            }
            GmCommand::SpawnMonster {
                near: gm,
                npc,
                count,
                at: None,
                radius_cm,
            }
        }
    };
    command.check()?;
    Ok(Typed::Command(command))
}

/// The numbers among the first three words of `message`, for the audit: never a word, which can be a
/// player's name (`zonechange 5500 <name> 30` keeps `5500 30`), and nothing of a longer text after them.
pub(super) fn numbers_of(message: &str) -> String {
    message
        .split_whitespace()
        .take(3)
        .filter(|word| word.len() <= 16 && word.parse::<f64>().is_ok_and(f64::is_finite))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic, reason = "tests")]

    use super::*;

    const GM: CharacterId = CharacterId(9);

    /// A message each kind of refused command reads without fault.
    const fn example(args: Args) -> &'static str {
        match args {
            Args::Name => "Ali",
            Args::ServerOrClient => "1",
            Args::Port => "7000",
        }
    }

    #[test]
    fn every_name_the_client_knows_is_served_or_refused_by_its_name() {
        let mut names: Vec<_> = COMMANDS
            .iter()
            .map(|(name, _)| name.to_lowercase())
            .collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 37);
        let mut refused = 0;
        for (name, what) in COMMANDS {
            assert_eq!(known(&name.to_uppercase()), Some(name));
            if let Use::No(args, why) = what {
                assert_eq!(
                    read(GM, name, example(args)),
                    Err(GmError::NotServed(why)),
                    "{name}"
                );
                refused += 1;
            } else {
                assert_ne!(
                    read(GM, name, "1 1 1"),
                    Err(GmError::NotServed("there is no such command")),
                    "{name}"
                );
            }
        }
        // K291: 35 served (the five of an event room since the join of Phase 7, `/spy` since K368,
        // `/ReLoadMagic` since K371 and `/ch` since P11-024), `/zblock` has an effect nobody knows (G-P8-56), and
        // where `/zcpvp` leads is open (P8-G3-1).
        assert_eq!(refused, 2);
        assert_eq!(known("CUTOFF"), Some("Cutoff"));
        assert_eq!(
            read(GM, "cutoff", " Ali "),
            Ok(Typed::Disconnect("Ali".to_owned()))
        );
        assert_eq!(read(GM, "Cutoff", ""), Err(GmError::OutOfRange("name")));
        assert_eq!(known("shutdown"), None);
        assert_eq!(
            read(GM, "shutdown", ""),
            Err(GmError::NotServed("there is no such command"))
        );
    }

    /// A refused command still reads its arguments: a wrong one is answered as wrong, not as refused.
    #[test]
    fn a_refused_command_answers_a_wrong_argument_first() {
        for (name, message, what) in [
            ("Mute", " ", "name"),
            ("Banned", "", "name"),
            ("PartyTeleport", "", "name"),
            ("ReLoadMagic", "3", "server or client"),
            ("ReLoadMagic", "", "server or client"),
            ("ModifyEventTime", "ten", "minutes"),
            ("ModifyEventScore", "3", "score"),
            ("ModifyEventScore", "3 -1", "score"),
            ("RebaseUsers", "3", "team"),
            ("zcpvp", "0", "port"),
            ("zcpvp", "70000", "port"),
            ("spy", "", "name"),
        ] {
            assert_eq!(
                read(GM, name, message),
                Err(GmError::OutOfRange(what)),
                "{name} {message}"
            );
        }
        assert_eq!(read(GM, "zcpvp", "7000"), Err(GmError::NotServed(PVP)));
    }

    /// The five commands of an event room read their arguments as their `Usage` shows them, and become orders
    /// for the room the GM stands in.
    #[test]
    fn the_commands_of_an_event_room_read_their_arguments() {
        // Bound before the closure: the closure's argument lives as long as its first use.
        let longest = MAX_EVENT_MINUTES.to_string();
        let order = |name, message| match read(GM, name, message) {
            Ok(Typed::Event(order)) => order,
            other => panic!("{name} {message}: {other:?}"),
        };
        assert_eq!(order("PauseEvent", "whatever"), EventOrder::Pause);
        assert_eq!(order("forcecloseevent", ""), EventOrder::Close);
        assert_eq!(order("ModifyEventTime", " 15 "), EventOrder::Minutes(15));
        assert_eq!(order("ModifyEventTime", "0"), EventOrder::Minutes(0));
        assert_eq!(
            order("ModifyEventTime", &longest),
            EventOrder::Minutes(MAX_EVENT_MINUTES)
        );
        assert_eq!(order("ModifyEventScore", "3 4"), EventOrder::Scores([3, 4]));
        assert_eq!(order("RebaseUsers", "0"), EventOrder::Rebase(Teams::Both));
        assert_eq!(order("RebaseUsers", "1"), EventOrder::Rebase(Teams::A));
        assert_eq!(order("RebaseUsers", "2"), EventOrder::Rebase(Teams::B));
        let too_long = (MAX_EVENT_MINUTES + 1).to_string();
        for (name, message, what) in [
            ("ModifyEventTime", "-5", "minutes"),
            ("ModifyEventTime", too_long.as_str(), "minutes"),
            ("ModifyEventTime", "", "minutes"),
            ("ModifyEventScore", "", "score"),
            ("RebaseUsers", "", "team"),
            ("RebaseUsers", "-1", "team"),
        ] {
            assert_eq!(
                read(GM, name, message),
                Err(GmError::OutOfRange(what)),
                "{name} {message}"
            );
        }
        assert!(Teams::Both.holds(1) && Teams::Both.holds(2) && !Teams::Both.holds(0));
        assert!(Teams::A.holds(1) && !Teams::A.holds(2));
        assert!(Teams::B.holds(2) && !Teams::B.holds(1));
    }

    /// K291: the item in a slot of the GM's own inventory, the nearest monster of a number, the hiding of a
    /// GM's character and the question whether someone plays.
    #[test]
    fn the_commands_of_k291_read_their_arguments() {
        let command = |name, message| match read(GM, name, message) {
            Ok(Typed::Command(command)) => command,
            other => panic!("{name} {message}: {other:?}"),
        };
        assert_eq!(
            command("RobItem", "7"),
            GmCommand::DestroyItem {
                character: GM,
                slot: 7
            }
        );
        assert_eq!(
            command("npckill", " 750 "),
            GmCommand::KillNearest {
                near: GM,
                npc: NpcId(750)
            }
        );
        assert_eq!(
            read(GM, "Hide", " Ali "),
            Ok(Typed::Hide {
                player: "Ali".to_owned(),
                hide: true
            })
        );
        assert_eq!(
            read(GM, "UNHIDE", "Ali"),
            Ok(Typed::Hide {
                player: "Ali".to_owned(),
                hide: false
            })
        );
        assert_eq!(
            read(GM, "whisper", "Ali are you there"),
            Ok(Typed::Online("Ali".to_owned()))
        );
        for (name, message, what) in [
            ("RobItem", "", "slot"),
            ("RobItem", "-1", "slot"),
            ("RobItem", "first", "slot"),
            ("NpcKill", "", "monster"),
            ("NpcKill", "Harpy", "monster"),
            ("Hide", "  ", "name"),
            ("whisper", "", "name"),
        ] {
            assert_eq!(
                read(GM, name, message),
                Err(GmError::OutOfRange(what)),
                "{name} {message}"
            );
        }
    }

    /// K293 (1), G-P8-56: the six punishment commands name a player and give or lift one kind each, without
    /// an end; `/PartyTeleport` names the player whose party comes.
    #[test]
    fn the_punishment_and_party_commands_name_a_player() {
        let mut seen = 0;
        for (name, sanction, give, kind) in [
            ("Mute", Sanction::Mute, true, 2),
            ("UnMute", Sanction::Mute, false, 2),
            ("DisableAttack", Sanction::DisableAttack, true, 5),
            ("UnDisableAttack", Sanction::DisableAttack, false, 5),
            ("Banned", Sanction::Ban, true, 1),
            ("unbanned", Sanction::Ban, false, 1),
        ] {
            let order = SanctionOrder {
                player: "Ali".to_owned(),
                sanction,
                give,
            };
            assert_eq!(
                read(GM, name, " Ali "),
                Ok(Typed::Sanction(order)),
                "{name}"
            );
            assert_eq!(u8::from(sanction.kind()), kind, "{name}");
            assert_eq!(read(GM, name, " "), Err(GmError::OutOfRange("name")));
            seen += 1;
        }
        assert_eq!(seen, 6, "vacuum guard");
        assert!(Sanction::Ban.is_of_the_account());
        assert!(
            !Sanction::Mute.is_of_the_account() && !Sanction::DisableAttack.is_of_the_account()
        );
        assert_eq!(
            read(GM, "PartyTeleport", "Ali"),
            Ok(Typed::PartyTeleport("Ali".to_owned()))
        );
    }

    /// P11-024: `/Teleport <name>` takes the GM to the player and `/ch <name>` brings the player to the GM, the
    /// two directions of `Server_GmTeleport.isSummon` (guessed for `/ch`); both need the name.
    #[test]
    fn teleport_goes_to_the_player_and_ch_brings_it() {
        assert_eq!(
            read(GM, "Teleport", " Ali "),
            Ok(Typed::GoTo("Ali".to_owned()))
        );
        assert_eq!(read(GM, "CH", "Ali"), Ok(Typed::Bring("Ali".to_owned())));
        assert_eq!(read(GM, "ch", "  "), Err(GmError::OutOfRange("name")));
        assert_eq!(read(GM, "Teleport", ""), Err(GmError::OutOfRange("name")));
    }

    #[test]
    fn the_arguments_come_in_the_order_the_client_shows() {
        let command = |name, message| match read(GM, name, message) {
            Ok(Typed::Command(command)) => command,
            other => panic!("{name} {message}: {other:?}"),
        };
        assert_eq!(
            command("giveitem", " 389020000 "),
            GmCommand::GiveItem {
                character: GM,
                item: ItemId(389_020_000),
                count: 1
            }
        );
        assert_eq!(
            command("Goto", "1.5 -2 300"),
            GmCommand::MoveToPosition {
                character: GM,
                position: Vec3::new(1.5, -2.0, 300.0)
            }
        );
        assert_eq!(
            command("SpawnMonster", "750 3 500 1 0 0 0"),
            GmCommand::SpawnMonster {
                near: GM,
                npc: NpcId(750),
                count: 3,
                at: None,
                radius_cm: 500.0
            }
        );
        assert_eq!(
            command("LevelJump", "60"),
            GmCommand::SetLevel {
                character: GM,
                level: 60
            }
        );
        assert_eq!(
            read(GM, "where", " Ali "),
            Ok(Typed::Where("Ali".to_owned()))
        );
        assert_eq!(read(GM, "MapCount", ""), Ok(Typed::MapCount(String::new())));
    }

    /// `/zc 5500` alone is the GM's own way there; with a name it is an order about that player.
    #[test]
    fn a_player_is_sent_to_the_jail_for_one_of_three_times() {
        let order = |term| {
            Ok(Typed::Jail(JailOrder {
                player: "Ali".to_owned(),
                term,
            }))
        };
        assert_eq!(
            read(GM, "zonechange", "5500 Ali 10"),
            order(Some(JailTerm::Ten))
        );
        assert_eq!(
            read(GM, "zonechange", "5500 Ali 60"),
            order(Some(JailTerm::Sixty))
        );
        assert_eq!(read(GM, "zonechange", "5500 Ali 0"), order(None));
        for wrong in ["5500 Ali", "5500 Ali 20", "5500 Ali -10", "5500 Ali long"] {
            assert_eq!(
                read(GM, "zonechange", wrong),
                Err(GmError::OutOfRange("minutes")),
                "{wrong}"
            );
        }
        let own = |zone| {
            Ok(Typed::Command(GmCommand::Teleport {
                character: GM,
                zone: Some(ZoneId(zone)),
                position: None,
            }))
        };
        assert_eq!(read(GM, "zonechange", "5500"), own(5500));
        assert_eq!(read(GM, "zonechange", "2000 Ali 10"), own(2000));
    }

    #[test]
    fn a_missing_or_wrong_argument_does_nothing() {
        for (name, message) in [
            ("GiveItem", ""),
            ("GiveItem", "sword"),
            ("NationChange", "9"),
            ("LevelJump", "0"),
            ("Goto", "1 2"),
            ("Goto", "NaN 2 3"),
            ("Goto", "1e30 2 3"),
            ("SpawnMonster", "750 0"),
            ("SpawnMonster", "750 100000"),
            ("SpawnMonster", "750 1 inf"),
            ("SpawnMonster", "750 1 100 yes"),
            ("SpawnMonster", "750 1 100 1 0 NaN"),
            ("Teleport", "  "),
        ] {
            assert!(read(GM, name, message).is_err(), "{name} {message}");
        }
        let long = "1".repeat(MAX_MESSAGE_CHARS + 1);
        assert_eq!(
            read(GM, "where", &long),
            Err(GmError::OutOfRange("message"))
        );
    }

    #[test]
    fn the_audit_holds_numbers_and_no_name() {
        assert_eq!(numbers_of("750 3 Ali 5 6 7"), "750 3");
        assert_eq!(
            numbers_of("5500 Ali 30"),
            "5500 30",
            "a name between two numbers"
        );
        assert_eq!(numbers_of("Ali"), "");
        assert_eq!(numbers_of("inf NaN 12345678901234567890"), "");
    }
}
