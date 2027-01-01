//! The argument parsers of the GM routes of the admin API (Phase 2 Task 29, Phase 3 Task 32; split
//! from `admin_commands` under R-RUST-12, fix round 1): each turns a route's arguments into a
//! [`GmCommand`], or the usage text.

use crate::game_server_admin::{
    LAN_PUBLIC_IP_COMMAND, LISTENER_COMMAND, NAME_COMMAND, STATE_COMMAND, ZONE_ENDPOINT_COMMAND,
};
use crate::moderation::event_ban::EVENT_BAN_COMMAND;
use crate::moderation::{PARDON_COMMAND, PUNISH_COMMAND};
use glam::Vec3;
use ro_content::PremiumKind;
use ro_game::gm::{GmCommand, GmTarget, MAX_COORDINATE_CM, MAX_NOTICE_CHARS, PremiumOrder};
use ro_util::{CharacterId, Gold, ItemId, NpcId, ZoneId};

pub(super) fn character(text: &str) -> Result<CharacterId, String> {
    text.parse::<i64>()
        .map(CharacterId)
        .map_err(|_| format!("`{text}` is not a character id"))
}

fn coordinate(text: &str, axis: &str) -> Result<f32, String> {
    text.parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= MAX_COORDINATE_CM)
        .ok_or_else(|| format!("{axis} `{text}` is not a number within ±{MAX_COORDINATE_CM} cm"))
}

/// Whether the parser of route `route` reads its argument at `index` as a number (final re-review
/// N-3; K125, R-SEC-1, R-LOG-8): a character id, a coordinate, a zone, a channel, an npc, item or
/// actor id, a count, a level, a class, a gold amount, a speed, an authority value. Every other
/// argument is free text a GM typed (`authority`'s login, a notice's words), and so is every
/// argument of a route not named here: the audit line carries only its length, whatever its shape
/// (a login may be all digits or look like `1e5`). An argument beyond the most the route's parser
/// takes (its usage) is not read at all, so it is free text too (K177): the call is refused with
/// the usage, and the audit line carries its length only.
pub(super) fn reads_number(route: &str, index: usize) -> bool {
    match route {
        // `kick <character>`, `inventory <character>`, `cheat_move <character> <fly|ghost|walk>`.
        "kick" | "inventory" | "cheat_move" => index < 1,
        // `channel <character> <channel>`, `summon <character> <to-character>`,
        // `speed_limit_override <character> <cm/s or off>`, `kill <character> [npc actor id]`,
        // `level <character> <level>`, `class <character> <class>`, `gold <character> <amount>`,
        // `inspect <character> [npc actor id]`, `cash_give <character> <amount>` (review M-6).
        "cash_give"
        | "channel"
        | "summon"
        | "speed_limit_override"
        | "kill"
        | "level"
        | "class"
        | "gold"
        | "captcha"
        | "inspect" => index < 2,
        // `give_item <character> <item> [count]`, `premium_give <character> <kind> <hours>`.
        "give_item" | "premium_give" => index < 3,
        // `premium_complete <character> <hours>`, `premium_switch <character> <kind>`,
        // `premium_remove <character> <kind>`.
        "premium_complete" | "premium_switch" | "premium_remove" => index < 2,
        // `teleport <character> <x> <y> <z> [zone]`.
        "teleport" => index < 5,
        // `debug_call <character> <call> <repeat> [up to three parameters]`.
        "debug_call" => index < 6,
        // `spawn <character> <npc> [count] [x y z]`.
        "spawn" => index < 6,
        // `punish <gm login> <account or character> <id> <kind> <minutes>`, `pardon <gm login> <id>`.
        PUNISH_COMMAND => (2..5).contains(&index),
        PARDON_COMMAND => index == 1,
        // `event_ban <gm login> <character id> <events> <reason...>` (K413 (3)).
        EVENT_BAN_COMMAND => (1..3).contains(&index),
        // `authority <login> <value>`: the login is text, the value a number.
        "authority" => index == 1,
        // The game-server commands: the server or listener id, and the endpoint id; the values are in
        // the line of the change.
        NAME_COMMAND | STATE_COMMAND | LAN_PUBLIC_IP_COMMAND | LISTENER_COMMAND => index < 1,
        ZONE_ENDPOINT_COMMAND => index < 2,
        // `event_start <code or id>`, `event_stop <run or code>`; `event_time <run> <minutes>`;
        // `event_score <room run> <team 1> <team 2>`; `event_register <character id> <code or id>`.
        "event_start" | "event_stop" => index < 1,
        "event_time" => index < 2,
        "event_score" => index < 3,
        // `event_register <character id> <code or id>` (K399 (1)).
        "event_register" => index < 1,
        // `notice <text...>`; `players` takes none.
        _ => false,
    }
}

/// `players` (`GET /cmd/players`): no arguments.
pub fn parse_players(args: &[String]) -> Result<GmCommand, String> {
    if args.is_empty() {
        Ok(GmCommand::Players)
    } else {
        Err("usage: players".to_owned())
    }
}

/// `teleport <character> <x> <y> <z> [zone]`.
pub fn parse_teleport(args: &[String]) -> Result<GmCommand, String> {
    let (c, x, y, z, zone) = match args {
        [c, x, y, z] => (c, x, y, z, None),
        [c, x, y, z, zone] => (c, x, y, z, Some(zone)),
        _ => return Err("usage: teleport <character> <x> <y> <z> [zone]".to_owned()),
    };
    let zone = zone
        .map(|z| {
            z.parse::<i32>()
                .map(ZoneId)
                .map_err(|_| format!("`{z}` is not a zone number"))
        })
        .transpose()?;
    Ok(GmCommand::Teleport {
        character: character(c)?,
        zone,
        position: Some(Vec3::new(
            coordinate(x, "x")?,
            coordinate(y, "y")?,
            coordinate(z, "z")?,
        )),
    })
}

/// `notice <text...>`: a global notice of 1 to [`MAX_NOTICE_CHARS`] characters.
pub fn parse_notice(args: &[String]) -> Result<GmCommand, String> {
    let text = args.join(" ");
    let chars = text.chars().count();
    if chars == 0 || chars > MAX_NOTICE_CHARS {
        return Err(format!(
            "usage: notice <text of 1 to {MAX_NOTICE_CHARS} characters>"
        ));
    }
    Ok(GmCommand::Notice {
        text,
        global: true,
        scope: None,
        top: true,
    })
}

/// `kick <character>`.
pub fn parse_kick(args: &[String]) -> Result<GmCommand, String> {
    let [c] = args else {
        return Err("usage: kick <character>".to_owned());
    };
    Ok(GmCommand::Disconnect {
        character: character(c)?,
    })
}

/// `channel <character> <channel>`: the channel number, 1 and up.
pub fn parse_channel(args: &[String]) -> Result<GmCommand, String> {
    let usage = || "usage: channel <character> <channel (1 and up)>".to_owned();
    let [c, n] = args else {
        return Err(usage());
    };
    let channel = n
        .parse::<u16>()
        .ok()
        .and_then(ro_game::world::ChannelNo::new)
        .ok_or_else(usage)?;
    Ok(GmCommand::Channel {
        character: character(c)?,
        channel,
    })
}

/// `summon <character> <to-character>`.
pub fn parse_summon(args: &[String]) -> Result<GmCommand, String> {
    let [c, to] = args else {
        return Err("usage: summon <character> <to-character>".to_owned());
    };
    Ok(GmCommand::Summon {
        character: character(c)?,
        to: character(to)?,
    })
}

/// `speed_limit_override <character> <cm/s or off>`.
pub fn parse_speed_limit_override(args: &[String]) -> Result<GmCommand, String> {
    let [c, limit] = args else {
        return Err("usage: speed_limit_override <character> <cm/s or off>".to_owned());
    };
    let run_cm_s = if limit == "off" {
        None
    } else {
        Some(
            limit
                .parse::<u32>()
                .ok()
                .filter(|v| *v > 0)
                .ok_or_else(|| format!("`{limit}` is no speed in cm/s"))?,
        )
    };
    Ok(GmCommand::SpeedLimitOverride {
        character: character(c)?,
        run_cm_s,
    })
}

fn number<T: std::str::FromStr>(text: &str, what: &str) -> Result<T, String> {
    text.parse::<T>()
        .map_err(|_| format!("`{text}` is not {what}"))
}

/// `spawn <character> <npc> [count] [x y z]`: one body where the character stands by default.
pub fn parse_spawn(args: &[String]) -> Result<GmCommand, String> {
    let usage = || "usage: spawn <character> <npc> [count] [x y z]".to_owned();
    let (c, npc, count, at) = match args {
        [c, npc] => (c, npc, None, None),
        [c, npc, count] => (c, npc, Some(count), None),
        [c, npc, count, x, y, z] => (c, npc, Some(count), Some((x, y, z))),
        _ => return Err(usage()),
    };
    let count = count
        .map(|n| number::<u16>(n, "a count"))
        .transpose()?
        .unwrap_or(1);
    let at = at
        .map(|(x, y, z)| -> Result<Vec3, String> {
            Ok(Vec3::new(
                coordinate(x, "x")?,
                coordinate(y, "y")?,
                coordinate(z, "z")?,
            ))
        })
        .transpose()?;
    Ok(GmCommand::SpawnMonster {
        near: character(c)?,
        npc: NpcId(number(npc, "an npc id")?),
        count,
        at,
        radius_cm: 0.0,
    })
}

/// `kill <character> [npc actor id]`.
pub fn parse_kill(args: &[String]) -> Result<GmCommand, String> {
    match args {
        [c] => Ok(GmCommand::KillPlayer {
            character: character(c)?,
        }),
        [c, actor] => Ok(GmCommand::KillNpc {
            near: character(c)?,
            actor_id: number(actor, "an actor id")?,
        }),
        _ => Err("usage: kill <character> [npc actor id]".to_owned()),
    }
}

/// `level <character> <level>`.
pub fn parse_level(args: &[String]) -> Result<GmCommand, String> {
    let [c, level] = args else {
        return Err("usage: level <character> <level>".to_owned());
    };
    Ok(GmCommand::SetLevel {
        character: character(c)?,
        level: number(level, "a level")?,
    })
}

/// `captcha <character> <kind>`: 1 selling, 2 macro reported, 3 upgrades, 4 native objects, 5 key presses.
pub fn parse_captcha(args: &[String]) -> Result<GmCommand, String> {
    let [c, kind] = args else {
        return Err("usage: captcha <character> <kind 1 to 5>".to_owned());
    };
    let raw: u8 = number(kind, "a captcha kind")?;
    Ok(GmCommand::Captcha {
        character: character(c)?,
        kind: ro_game::captcha::kind(raw)
            .ok_or_else(|| format!("`{raw}` is no captcha kind (1 to 5)"))?,
    })
}

/// `cheat_move <character> <fly|ghost|walk>` (Phase 8 Task 21): the engine's cheat move on the own pawn of a
/// full GM ([`ro_game::gm::CheatMove`]).
pub fn parse_cheat_move(args: &[String]) -> Result<GmCommand, String> {
    let [c, mode] = args else {
        return Err("usage: cheat_move <character> <fly|ghost|walk>".to_owned());
    };
    Ok(GmCommand::CheatMove {
        character: character(c)?,
        mode: ro_game::gm::CheatMove::parse(mode)
            .ok_or_else(|| "the mode is fly, ghost or walk".to_owned())?,
    })
}

/// `debug_call <character> <call 1-9> <repeat> [parameters]` (development only, K278): `repeat` sends of
/// the call the RE answer numbers `call` to the GM's own client ([`ro_game::gm::debug_call`]).
pub fn parse_debug_call(args: &[String]) -> Result<GmCommand, String> {
    let [c, call, repeat, params @ ..] = args else {
        return Err(
            "usage: debug_call <character> <call 1-9> <repeat 1-10> [parameters]".to_owned(),
        );
    };
    let which: u8 = number(call, "a call number")?;
    Ok(GmCommand::DebugCall {
        character: character(c)?,
        call: ro_game::gm::DebugCall::parse(which, params)?,
        repeat: number(repeat, "a repeat count")?,
    })
}

/// `class <character> <class>`: an `EPlayerClass` value.
pub fn parse_class(args: &[String]) -> Result<GmCommand, String> {
    let [c, class] = args else {
        return Err("usage: class <character> <class>".to_owned());
    };
    let class = ro_game::gm::character::class(number(class, "a class")?)
        .map_err(|_| format!("`{class}` is no class (EPlayerClass)"))?;
    Ok(GmCommand::SetClass {
        character: character(c)?,
        class,
    })
}

/// `give_item <character> <item> [count]`.
pub fn parse_give_item(args: &[String]) -> Result<GmCommand, String> {
    let (c, item, count) = match args {
        [c, item] => (c, item, None),
        [c, item, count] => (c, item, Some(count)),
        _ => return Err("usage: give_item <character> <item> [count]".to_owned()),
    };
    Ok(GmCommand::GiveItem {
        character: character(c)?,
        item: ItemId(number(item, "an item id")?),
        count: count
            .map(|n| number::<u32>(n, "a count"))
            .transpose()?
            .unwrap_or(1),
    })
}

/// `gold <character> <amount>`: negative takes gold.
pub fn parse_gold(args: &[String]) -> Result<GmCommand, String> {
    let [c, amount] = args else {
        return Err("usage: gold <character> <amount>".to_owned());
    };
    Ok(GmCommand::GiveGold {
        character: character(c)?,
        amount: Gold(number(amount, "a gold amount")?),
    })
}

/// `inspect <character> [npc actor id]`.
pub fn parse_inspect(args: &[String]) -> Result<GmCommand, String> {
    let target = match args {
        [c] => GmTarget::Player(character(c)?),
        [c, actor] => GmTarget::Npc {
            near: character(c)?,
            actor_id: number(actor, "an actor id")?,
        },
        _ => return Err("usage: inspect <character> [npc actor id]".to_owned()),
    };
    Ok(GmCommand::InspectTarget { target })
}

/// `inventory <character>`.
pub fn parse_inventory(args: &[String]) -> Result<GmCommand, String> {
    let [c] = args else {
        return Err("usage: inventory <character>".to_owned());
    };
    Ok(GmCommand::UserInventory {
        character: character(c)?,
    })
}

/// A premium kind: a number of `content.premium_type`, 1 and up (whether the content has it is the
/// instance's check).
fn premium_kind(text: &str) -> Result<PremiumKind, String> {
    number::<u8>(text, "a premium kind")
        .ok()
        .filter(|kind| *kind > 0)
        .map(PremiumKind)
        .ok_or_else(|| format!("`{text}` is not a premium kind (1 and up)"))
}

/// `premium_give <character> <kind> <hours>`.
pub fn parse_premium_give(args: &[String]) -> Result<GmCommand, String> {
    let [c, kind, hours] = args else {
        return Err("usage: premium_give <character> <kind> <hours>".to_owned());
    };
    Ok(GmCommand::Premium {
        character: character(c)?,
        order: PremiumOrder::Give {
            kind: premium_kind(kind)?,
            hours: number(hours, "a number of hours")?,
        },
    })
}

/// `premium_complete <character> <hours>`.
pub fn parse_premium_complete(args: &[String]) -> Result<GmCommand, String> {
    let [c, hours] = args else {
        return Err("usage: premium_complete <character> <hours>".to_owned());
    };
    Ok(GmCommand::Premium {
        character: character(c)?,
        order: PremiumOrder::GiveComplete {
            hours: number(hours, "a number of hours")?,
        },
    })
}

/// `premium_switch <character> <kind>`.
pub fn parse_premium_switch(args: &[String]) -> Result<GmCommand, String> {
    let [c, kind] = args else {
        return Err("usage: premium_switch <character> <kind>".to_owned());
    };
    Ok(GmCommand::Premium {
        character: character(c)?,
        order: PremiumOrder::Switch {
            kind: premium_kind(kind)?,
        },
    })
}

/// `premium_remove <character> <kind>`.
pub fn parse_premium_remove(args: &[String]) -> Result<GmCommand, String> {
    let [c, kind] = args else {
        return Err("usage: premium_remove <character> <kind>".to_owned());
    };
    Ok(GmCommand::Premium {
        character: character(c)?,
        order: PremiumOrder::Remove {
            kind: premium_kind(kind)?,
        },
    })
}
