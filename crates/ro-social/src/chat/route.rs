//! Where a chat line goes (K126; official session 3, `docs/phase-2/official-session.md` S3.1):
//!
//! - Say (1): the players the client lists in `IRP` that really see the sender now (the instance's
//!   observer index, asked per line) and are bound in the sender's instance, and the sender; `IRP`
//!   alone is never trusted (R-PROTO-7, controller ruling for Task 18). Without the in-range set
//!   (the ask failed) only the sender gets the line.
//! - Yell (2, UI "zone"): every player bound in the sender's instance.
//! - Global (8): every bound player.
//! - Whisper (6): the player whose `PlayerId` (the character id of its s2c `chatMessage` lines) is
//!   `RMP` (peer verdict 2026-12-11: `RMP` is the recipient's numeric player id,
//!   not a name), and nobody else: the sender gets no echo (official session 3 S3.1: no whisper
//!   came back to the sender), and a whisper to oneself delivers nothing. An `RMP` that is not
//!   an id as the server writes it (decimal digits, no leading zero, within `i64`) is malformed.
//!   When the id is not bound the sender reads that the player is not online (official server body,
//!   `Player is not online`). The whisper block is the client's own (`pmBlock` is notify-only, official
//!   session S3.8): the server does not filter, and the sender is not told.
//! - Party (4), Guild (5), Alliance (12): the members of the sender's group wherever they play, asked per
//!   line ([`super::hearers`]), the sender included (guessed: as with Say, Yell and Global). A sender that
//!   is in no such group reaches nobody.
//! - Any other type: an unexpected message.

use ro_protocol::socketio::ChatMessage;

/// Most `IRP` entries a Say may carry. Ours, not protocol: the client lists the players in range,
/// a longer list is refused.
pub(crate) const MAX_IRP_ENTRIES: usize = 200;

/// A bound chat socket as the router sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Online {
    /// The character.
    pub character: i64,
    /// The instance the character plays in.
    pub instance: u32,
}

/// The routing decision for one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    /// Send the s2c `chatMessage` to these characters, each once, in this order.
    Deliver(Vec<i64>),
    /// A line that reaches nobody, with the reason (logged).
    Undelivered(&'static str),
    /// A whisper to a player that is not online: the sender is told.
    NotOnline,
    /// The line breaks its type's shape (logged as a malformed message).
    Malformed(&'static str),
    /// A type Phase 2 does not take (logged as an unexpected message).
    Unexpected,
}

/// Where the line `message` of `sender` goes, given every bound socket `online` and, for a Say,
/// the characters that see the sender now, for a group line the group's members (`None` when unknown or in
/// no group).
pub(crate) fn route(
    sender: &Online,
    message: &ChatMessage,
    online: &[Online],
    hearers: Option<&[i64]>,
) -> Route {
    match message.message_type.get() {
        ChatMessage::MESSAGE_TYPE_SAY => say(sender, message, online, hearers),
        ChatMessage::MESSAGE_TYPE_YELL => Route::Deliver(
            online
                .iter()
                .filter(|o| o.instance == sender.instance)
                .map(|o| o.character)
                .collect(),
        ),
        ChatMessage::MESSAGE_TYPE_GLOBAL => {
            Route::Deliver(online.iter().map(|o| o.character).collect())
        }
        ChatMessage::MESSAGE_TYPE_WHISPER => whisper(sender, message, online),
        ChatMessage::MESSAGE_TYPE_PARTY
        | ChatMessage::MESSAGE_TYPE_GUILD
        | ChatMessage::MESSAGE_TYPE_ALLIANCE => group(sender, hearers),
        _ => Route::Unexpected,
    }
}

/// Whether a Say's `IRP` list is longer than [`MAX_IRP_ENTRIES`].
pub(crate) fn irp_too_long(message: &ChatMessage) -> bool {
    message.irp.len() > MAX_IRP_ENTRIES
}

fn say(
    sender: &Online,
    message: &ChatMessage,
    online: &[Online],
    in_range: Option<&[i64]>,
) -> Route {
    if irp_too_long(message) {
        return Route::Malformed("too many IRP entries");
    }
    let mut targets = vec![sender.character];
    let Some(in_range) = in_range else {
        return Route::Deliver(targets);
    };
    for id in message
        .irp
        .iter()
        .filter_map(|id| id.trim().parse::<i64>().ok())
    {
        let bound_here = online
            .iter()
            .any(|o| o.character == id && o.instance == sender.instance);
        if bound_here && in_range.contains(&id) && !targets.contains(&id) {
            targets.push(id);
        }
    }
    Route::Deliver(targets)
}

fn group(sender: &Online, members: Option<&[i64]>) -> Route {
    match members {
        Some(members) if members.contains(&sender.character) => Route::Deliver(members.to_vec()),
        _ => Route::Undelivered("the sender is in no such group"),
    }
}

fn whisper(sender: &Online, message: &ChatMessage, online: &[Online]) -> Route {
    let Some(raw) = message.rmp.as_deref().filter(|n| !n.is_empty()) else {
        return Route::Malformed("whisper without RMP");
    };
    // The recipient's player id, the `PlayerId` this server writes into its chat lines: the
    // character id, in decimal digits only, as the server writes it (no leading zero, G-Q-68).
    let canonical =
        raw.bytes().all(|b| b.is_ascii_digit()) && (raw == "0" || !raw.starts_with('0'));
    let id = canonical.then(|| raw.parse::<i64>().ok()).flatten();
    let Some(id) = id else {
        return Route::Malformed("RMP is not a player id");
    };
    let Some(target) = online.iter().find(|o| o.character == id) else {
        return Route::NotOnline;
    };
    // No echo to the sender: the official server sends none (official session 3 S3.1; the
    // client shows its own whisper locally), and a whisper to oneself delivers nothing.
    if target.character == sender.character {
        Route::Undelivered("whisper to oneself")
    } else {
        Route::Deliver(vec![target.character])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::sio::IntegralNumber;

    fn online(character: i64, instance: u32) -> Online {
        Online {
            character,
            instance,
        }
    }

    fn line(message_type: i32, irp: &[&str], rmp: Option<&str>) -> ChatMessage {
        ChatMessage {
            irp: irp.iter().map(|s| (*s).to_owned()).collect(),
            message: "hi".to_owned(),
            message_type: IntegralNumber(message_type),
            rmp: rmp.map(str::to_owned),
        }
    }

    fn world() -> Vec<Online> {
        vec![online(1, 10), online(2, 10), online(3, 11)]
    }

    #[test]
    fn say_takes_the_listed_players_that_see_the_sender_and_the_sender() {
        let mut w = world();
        w.push(online(4, 10));
        // 2 sees the sender; 4 is bound in the instance but out of range; 3 plays in another
        // instance; 9 is not bound; "x" is not an id; 2 is listed twice.
        let in_range = [2, 3];
        let r = route(
            &w[0],
            &line(1, &["2", "3", "4", "9", "x", "2"], None),
            &w,
            Some(&in_range),
        );
        assert_eq!(r, Route::Deliver(vec![1, 2]));
        // Without the in-range set only the sender gets the line.
        let r = route(&w[0], &line(1, &["2"], None), &w, None);
        assert_eq!(r, Route::Deliver(vec![1]));
        let too_many: Vec<String> = (0..=MAX_IRP_ENTRIES).map(|i| i.to_string()).collect();
        let refs: Vec<&str> = too_many.iter().map(String::as_str).collect();
        assert!(matches!(
            route(&w[0], &line(1, &refs, None), &w, Some(&in_range)),
            Route::Malformed(_)
        ));
    }

    #[test]
    fn yell_reaches_the_instance_and_global_everyone() {
        let w = world();
        assert_eq!(
            route(&w[0], &line(2, &["1"], None), &w, None),
            Route::Deliver(vec![1, 2])
        );
        assert_eq!(
            route(&w[0], &line(8, &[], None), &w, None),
            Route::Deliver(vec![1, 2, 3])
        );
    }

    #[test]
    fn whisper_goes_to_the_target_player_id_only() {
        let w = world();
        assert_eq!(
            route(&w[0], &line(6, &[], Some("3")), &w, None),
            Route::Deliver(vec![3])
        );
        // To oneself: nothing (the client shows its own whisper locally).
        assert_eq!(
            route(&w[0], &line(6, &[], Some("1")), &w, None),
            Route::Undelivered("whisper to oneself")
        );
        assert_eq!(
            route(&w[0], &line(6, &[], Some("9")), &w, None),
            Route::NotOnline
        );
        // The largest id is a player id (not bound here, so the sender is told that it is not
        // online); one more overflows.
        assert_eq!(
            route(&w[0], &line(6, &[], Some("9223372036854775807")), &w, None),
            Route::NotOnline
        );
        // A name, a signed or spaced number, a leading zero (not as the server writes an id), 30
        // digits and one past the largest id: not a player id.
        for rmp in [
            "Ayse",
            "+3",
            "-3",
            " 3",
            "3x",
            "03",
            "00",
            "123456789012345678901234567890",
            "9223372036854775808",
        ] {
            assert_eq!(
                route(&w[0], &line(6, &[], Some(rmp)), &w, None),
                Route::Malformed("RMP is not a player id"),
                "{rmp}"
            );
        }
        assert!(matches!(
            route(&w[0], &line(6, &[], None), &w, None),
            Route::Malformed(_)
        ));
    }

    #[test]
    fn a_group_line_reaches_the_members_and_other_types_are_unexpected() {
        let w = world();
        for t in [4, 5, 12] {
            // 3 plays in another instance, 9 has no chat socket (the delivery finds none for it). The
            // client's own list of recipients is not read.
            let members = [3, 1, 9];
            assert_eq!(
                route(&w[0], &line(t, &["2"], None), &w, Some(&members)),
                Route::Deliver(vec![3, 1, 9]),
                "{t}"
            );
            let refused = Route::Undelivered("the sender is in no such group");
            for members in [None, Some(&[2, 3][..]), Some(&[][..])] {
                assert_eq!(
                    route(&w[0], &line(t, &[], None), &w, members),
                    refused,
                    "{t}"
                );
            }
        }
        for t in [0, 3, 7, 9, 10, 11, 13, -1] {
            assert_eq!(
                route(&w[0], &line(t, &[], None), &w, None),
                Route::Unexpected,
                "{t}"
            );
        }
    }
}
