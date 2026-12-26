//! Layouts of the TCP messages that carry identities, read from `data/tcp-field-matrix.json`
//! of the prototype (Ghidra-resolved, verified against the pcap). A message is walked field by
//! field and must be consumed exactly: a frame that does not match its layout, or leaves bytes
//! over, is an error and never a silent skip.
//!
//! Walking only plans the replacement (which byte ranges are text, which are numeric ids);
//! `tcp` applies it.

use super::{Kind, LayoutError};

/// Bytes of an `InventorySlotInfo` record on the wire (0x68).
const SLOT_BYTES: usize = 104;
/// Bytes of a `SKILLSHOTCUT` record.
const SKILL_SHORTCUT_BYTES: usize = 8;
/// Bytes of a `PREMIUM_MAININFO` record.
const PREMIUM_INFO_BYTES: usize = 16;
/// `CharacterFullStruct` head: maxHp, hp, mana, maxMana (u32 each), nation, unitType.
const CHARACTER_HEAD_BYTES: usize = 16;
/// `CharacterFullBody` bytes before `skinMorphArrayLen` (class ... eyeLashRgb, mask, fade).
const BODY_BYTES_BEFORE_MORPH_LEN: usize = 46;
/// Bytes after the equipment array: maxWeight, itemWeight, mountItemNum, six flags.
const BODY_TAIL_BYTES: usize = 18;
/// `CharacterShortBody` bytes after `playerName`: level, boxDropType, aiHpTurn, maxHp, hp, clanId.
const SHORT_BODY_BYTES: usize = 15;
/// Unit type of an NPC (`UnitNPC`): its entry has no short body.
const UNIT_NPC: u8 = 1;
/// Character ids below this are not treated as ids (flags, counters, -1 as unsigned).
pub(super) const MIN_BINARY_ID: u32 = 10_000;

/// What to replace in one message.
#[derive(Debug, Default)]
pub(super) struct Plan {
    /// Text byte ranges and what they are.
    pub(super) texts: Vec<(usize, usize, Kind)>,
    /// Offsets of little-endian u32 character or account ids.
    pub(super) ids: Vec<usize>,
    /// The key-value credential blob, if any.
    pub(super) kv: Option<(usize, usize)>,
}

impl Plan {
    /// Every byte range the plan may change.
    pub(super) fn ranges(&self) -> Vec<(usize, usize)> {
        let mut r: Vec<(usize, usize)> = self.texts.iter().map(|t| (t.0, t.1)).collect();
        r.extend(self.ids.iter().map(|at| (*at, at + 4)));
        r.extend(self.kv);
        r
    }
}

fn err(reason: &'static str) -> LayoutError {
    LayoutError(reason)
}

struct Cursor<'a> {
    msg: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(msg: &'a [u8], pos: usize) -> Self {
        Self { msg, pos }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], LayoutError> {
        let end = self.pos.checked_add(n).ok_or(err("field overflows"))?;
        let bytes = self
            .msg
            .get(self.pos..end)
            .ok_or(err("message is cut off"))?;
        self.pos = end;
        Ok(bytes)
    }

    fn skip(&mut self, n: usize) -> Result<(), LayoutError> {
        self.take(n).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8, LayoutError> {
        Ok(self.take(1)?.first().copied().unwrap_or(0))
    }

    fn u16(&mut self) -> Result<usize, LayoutError> {
        let b = self.take(2)?;
        Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
    }

    fn u32(&mut self) -> Result<u32, LayoutError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A count that the rest of the message must be able to hold at `unit` bytes each.
    fn count(&mut self, unit: usize) -> Result<usize, LayoutError> {
        let n = usize::try_from(self.u32()?).map_err(|_| err("count too large"))?;
        let needed = n.checked_mul(unit).ok_or(err("count too large"))?;
        if needed > self.msg.len().saturating_sub(self.pos) {
            return Err(err("count exceeds the message"));
        }
        Ok(n)
    }

    /// `u16` byte length, then that many UTF-8 bytes (no NUL). Returns the byte range.
    fn short_string(&mut self) -> Result<(usize, usize), LayoutError> {
        let len = self.u16()?;
        let start = self.pos;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes).map_err(|_| err("text is not UTF-8"))?;
        Ok((start, self.pos))
    }

    fn finish(&self) -> Result<(), LayoutError> {
        if self.pos == self.msg.len() {
            Ok(())
        } else {
            Err(err("bytes left over after the layout"))
        }
    }
}

fn text(plan: &mut Plan, range: (usize, usize), kind: Kind) {
    if range.1 > range.0 {
        plan.texts.push((range.0, range.1, kind));
    }
}

/// c2s 0x01 LOGIN_REQUEST: opcode, u16 length, key-value blob, 4-byte cipher trailer.
pub(super) fn login_request(msg: &[u8]) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 1);
    let len = c.u16()?;
    let start = c.pos;
    c.skip(len)?;
    let end = c.pos;
    c.skip(4)?;
    c.finish()?;
    Ok(Plan {
        kv: Some((start, end)),
        ..Plan::default()
    })
}

/// s2c 0x01 LOGIN_RESULT: opcode, resultCode, session GUID short string.
pub(super) fn login_result(msg: &[u8]) -> Result<Plan, LayoutError> {
    either_form(msg, login_result_of)
}

fn login_result_of(msg: &[u8], added: usize) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 2);
    let mut plan = Plan::default();
    text(&mut plan, c.short_string()?, Kind::SessionGuid);
    // `trailing_null`, one zero byte, since client build 2026-12-17.
    c.skip(added)?;
    c.finish()?;
    Ok(plan)
}

/// s2c 0x78 LOGIN_SUB_TUNNEL: opcode, two header bytes, u16 nonceLen, ASCII nonce.
pub(super) fn tunnel(msg: &[u8]) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 3);
    let len = c.u16()?;
    let start = c.pos;
    let nonce = c.take(len)?;
    if !nonce.is_ascii() {
        return Err(err("nonce is not ASCII"));
    }
    c.finish()?;
    let mut plan = Plan::default();
    text(&mut plan, (start, start + len), Kind::CipherNonce);
    Ok(plan)
}

/// Skips the part of a character that every full form shares, from the equipment on.
fn skip_body(c: &mut Cursor<'_>) -> Result<(), LayoutError> {
    c.skip(BODY_BYTES_BEFORE_MORPH_LEN)?;
    let morph = usize::try_from(c.u32()?).map_err(|_| err("count too large"))?;
    c.skip(morph)?;
    let slots = c.count(SLOT_BYTES)?;
    c.skip(slots * SLOT_BYTES)?;
    c.skip(BODY_TAIL_BYTES)
}

/// s2c 0x03 sub 1: ACTOR_SPAWN_SELF_COMPACT (opKind != 1) or ACTOR_SPAWN_SELF_FULL (opKind 1).
/// The byte client build 2026-12-17 added at the end of the login result (`trailing_null`), of the own spawn and
/// of each remote-list entry (`is_clan_premium`): one since 2026-12-17, none before
/// (`catalog/builds/2026-12-04/tcp/messages.toml` removes or marks them absent). A recording may be of either
/// build, so each of these layouts reads the form without the byte and, failing that, the form with it; the two
/// differ in length, so at most one fits.
fn either_form(
    msg: &[u8],
    layout: fn(&[u8], usize) -> Result<Plan, LayoutError>,
) -> Result<Plan, LayoutError> {
    layout(msg, 0).or_else(|_| layout(msg, 1))
}

pub(super) fn self_spawn(msg: &[u8]) -> Result<Plan, LayoutError> {
    either_form(msg, self_spawn_of)
}

fn self_spawn_of(msg: &[u8], added: usize) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 2);
    let mut plan = Plan::default();
    if c.u8()? == 1 {
        // CharacterFullStruct has no text field.
        c.skip(CHARACTER_HEAD_BYTES + 2)?;
        skip_body(&mut c)?;
    } else {
        text(&mut plan, c.short_string()?, Kind::PlayerName);
        c.skip(4 + 1)?; // playerClanId, clanYetki
        text(&mut plan, c.short_string()?, Kind::ClanName);
        c.skip(1 + 1 + 4 + 1 + 4 + 1 + 1 + 1 + 1 + 4)?; // flags .. startTime
        plan.ids.push(c.pos);
        c.skip(4)?; // playerCharacterId
        c.skip(5 + 4)?; // five flags, clanAllianceId
        c.skip(added)?; // isClanPremium, since 2026-12-17
    }
    c.finish()?;
    Ok(plan)
}

/// s2c 0x03 sub 5 ACTOR_SPAWN_FULL_LIST: entries with a selector, an actor id, a character and
/// a tail selected by `innerSub`.
pub(super) fn full_list(msg: &[u8]) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 2);
    let mut plan = Plan::default();
    for _ in 0..c.count(1)? {
        let selector = c.u8()?;
        c.skip(8)?; // actorId
        c.skip(CHARACTER_HEAD_BYTES)?;
        c.skip(1)?; // nation
        let unit_type = c.u8()?;
        if selector == 0 {
            skip_body(&mut c)?;
        } else if selector == 1 && unit_type != UNIT_NPC {
            text(&mut plan, c.short_string()?, Kind::PlayerName);
            c.skip(SHORT_BODY_BYTES)?;
        }
        match c.u8()? {
            1 => c.skip(4 + 1)?,
            3 => {
                let len = usize::try_from(c.u32()?).map_err(|_| err("count too large"))?;
                let start = c.pos;
                let bytes = c.take(len)?;
                std::str::from_utf8(bytes).map_err(|_| err("text is not UTF-8"))?;
                text(&mut plan, (start, start + len), Kind::PlayerName);
            }
            _ => {}
        }
    }
    c.finish()?;
    Ok(plan)
}

/// s2c 0x03 sub 6 ACTOR_SPAWN_COMPACT_REMOTE_LIST.
pub(super) fn remote_list(msg: &[u8]) -> Result<Plan, LayoutError> {
    either_form(msg, remote_list_of)
}

fn remote_list_of(msg: &[u8], added: usize) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 2);
    let mut plan = Plan::default();
    for _ in 0..c.count(1)? {
        c.skip(1 + 8)?; // selector, actorId
        text(&mut plan, c.short_string()?, Kind::PlayerName);
        c.skip(4 + 1)?; // playerClanId, clanYetki
        text(&mut plan, c.short_string()?, Kind::ClanName);
        c.skip(1 + 1 + 4 + 1 + 4 + 1 + 1 + 1 + 1 + 4)?; // flags .. startTime
        plan.ids.push(c.pos);
        c.skip(4)?; // playerCharacterId
        c.skip(5 + 4)?; // five flags, clanAllianceId
        c.skip(added)?; // isClanPremium, since 2026-12-17
    }
    c.finish()?;
    Ok(plan)
}

/// Wire length of the s2c 0x08 party member updates by sub-op (layouts of sub 0 to 7).
pub(super) fn party_update_len(sub: u8) -> Option<usize> {
    match sub {
        0 | 7 => Some(14),
        1 => Some(16),
        3 => Some(8),
        4 => Some(10),
        5 => Some(15),
        6 => Some(22),
        _ => None,
    }
}

/// s2c 0x08 party member updates: opcode, sub-op, then the member's character id.
pub(super) fn party_update(msg: &[u8]) -> Result<Plan, LayoutError> {
    let sub = msg.get(1).copied().ok_or(err("message is cut off"))?;
    let len = party_update_len(sub).ok_or(err("unknown party update"))?;
    let mut c = Cursor::new(msg, 2);
    let at = c.pos;
    c.skip(len - 2)?;
    c.finish()?;
    Ok(Plan {
        ids: vec![at],
        ..Plan::default()
    })
}

/// s2c 0x31 sub 1 INVENTORY_FULL_SYNC. Identity fields: characterId, userId, sessionKey and
/// playerName; the decimal strings (experience, loyalty, gold, bank money) are game values.
pub(super) fn inventory_sync(msg: &[u8]) -> Result<Plan, LayoutError> {
    let mut c = Cursor::new(msg, 2);
    let mut plan = Plan::default();
    for unit in [SLOT_BYTES, SLOT_BYTES, SLOT_BYTES, SKILL_SHORTCUT_BYTES] {
        let n = c.count(unit)?;
        c.skip(n * unit)?;
    }
    plan.ids.push(c.pos);
    c.skip(4)?; // characterId
    plan.ids.push(c.pos);
    c.skip(4)?; // userId
    text(&mut plan, c.short_string()?, Kind::SessionKey);
    text(&mut plan, c.short_string()?, Kind::PlayerName);
    c.skip(5 * 4)?; // class, gender, health, mana, level
    c.short_string()?; // experience
    c.skip(7 * 4 + 11 * 4 + 7 * 4 + 4)?; // clan .. race, nation, skill points, stats, authority
    c.short_string()?; // loyalty
    c.short_string()?; // gold
    c.skip(3 * 4 + 1)?; // zone, roomId, eventId, roomType
    c.short_string()?; // bankMoney
    c.skip(1 + 4)?; // premiumType, premiumTime
    let n = c.count(PREMIUM_INFO_BYTES)?;
    c.skip(n * PREMIUM_INFO_BYTES)?;
    c.skip(4 + 4)?; // actionPoints, awakeLevel
    c.finish()?;
    Ok(plan)
}
