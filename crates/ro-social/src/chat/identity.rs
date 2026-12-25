//! Whose chat socket it is, by the client's identity token (Phase 6 Task 5, G-P6-08).
//!
//! The client can compute a token for its character, the MD5 text of its user id, its character id and a
//! constant that every client holds (`docs/phase-6/re-clan.md`, "P6-R1 refinement"). The server knows both
//! ids of every player and computes the same one. The constant is a secret setting ([`IdentityKey`]); its
//! value stands in no code, log, document or test (R-SEC-1).
//!
//! **Without the setting** the rule by address decides ([`super::binding::choose`], K128). It must stay
//! unset until the field that carries the token is proven: [`presented`] is the one place that names it.
//!
//! **With the setting** a socket belongs to the character its token fits, among the characters that play
//! now and came from the socket's address ([`super::binding::ChatDirectory`]). Two players behind one
//! address are told apart, and the `ClientRegistration` is not asked: it is the socket's own claim. A
//! socket without a token, or with one that fits nobody, belongs to nobody. It does not fall back to the
//! address: whoever leaves the token out would then speak as somebody else in the house.
//!
//! The token alone proves little, because whoever knows the constant can compute it for a player whose ids
//! it knows; hence the address. What remains: a player with a changed client can speak as another one
//! **behind the same address**.

use std::fmt;
use std::fmt::Write as _;

use md5::{Digest, Md5};
use ro_protocol::socketio::ClientRegistration;

use super::binding::{BindRule, ChatHandshake, ChatIdentity, Choice, choose};

/// The client's constant in the identity token. `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct IdentityKey(String);

impl IdentityKey {
    /// The key `key`; `None` for an empty one, which is an unset setting.
    pub fn new(key: &str) -> Option<Self> {
        (!key.is_empty()).then(|| Self(key.to_owned()))
    }

    /// The token of a character: 32 lower-case hexadecimal digits.
    fn token(&self, who: &ChatIdentity) -> String {
        let input = format!("{}{}{}", who.account, who.character, self.0);
        let mut token = String::with_capacity(32);
        for byte in Md5::digest(input.as_bytes()) {
            // Writing into a String cannot fail.
            let _ = write!(token, "{byte:02x}");
        }
        token
    }
}

impl fmt::Debug for IdentityKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IdentityKey(<redacted>)")
    }
}

/// The token `handshake` presents. **The one place to change** when the field is proven: `TKN` is the
/// candidate of `re-clan.md` ("P6-R1 follow-up"), but it may as well be a value of the time, which fits
/// nobody.
fn presented(handshake: &ChatHandshake) -> Option<&str> {
    handshake.tkn()
}

/// The character whose token the socket of `handshake` presents, among `candidates`.
pub(super) fn choose_by_token(
    key: &IdentityKey,
    handshake: &ChatHandshake,
    candidates: &[(ChatIdentity, BindRule)],
    registration: &ClientRegistration,
) -> Choice {
    let Some(token) = presented(handshake) else {
        return Choice::Nobody;
    };
    let fitting: Vec<(ChatIdentity, BindRule)> = candidates
        .iter()
        .filter(|(who, _)| key.token(who).eq_ignore_ascii_case(token))
        .map(|(who, _)| (who.clone(), BindRule::Token))
        .collect();
    let Some((first, _)) = fitting.first() else {
        return Choice::Nobody;
    };
    if fitting
        .iter()
        .all(|(who, _)| who.character == first.character)
    {
        return Choice::Bind(first.clone(), BindRule::Token);
    }
    // The ids stand in the token without a separator, so 1 and 23 give the token of 12 and 3.
    choose(&fitting, registration)
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use ro_protocol::sio::StringOrNumber;

    use super::*;

    /// A made-up key, not the client's.
    const KEY: &str = "made-up-key";

    fn who(account: i64, character: i64) -> (ChatIdentity, BindRule) {
        let identity = ChatIdentity {
            account,
            character,
            name: format!("Hero{character}"),
            nation: 1,
            is_gm: false,
            zone_number: 7000,
            instance: 1,
            clan_id: -1,
            transfer_to: None,
        };
        (identity, BindRule::ZoneAdmission)
    }

    fn pick(token: Option<&str>, candidates: &[(ChatIdentity, BindRule)], zone: &str) -> Choice {
        let handshake = ChatHandshake::new(
            SocketAddr::from(([127, 0, 0, 1], 5000)),
            None,
            None,
            token.map(str::to_owned),
        );
        let registration = ClientRegistration {
            clan_id: StringOrNumber::String("-1".to_owned()),
            zone_id: StringOrNumber::String(zone.to_owned()),
        };
        let key = IdentityKey::new(KEY).unwrap();
        choose_by_token(&key, &handshake, candidates, &registration)
    }

    /// MD5 of "3" + "7" + the key, computed outside this program.
    const TOKEN_3_7: &str = "0ed6b2069f9057d4eee150ceca85f85a";
    /// MD5 of "1" + "23" + the key, which is that of "12" + "3" too.
    const TOKEN_1_23: &str = "c075ed662c3fb6edad023bd1f81ac9e0";

    #[test]
    fn a_token_picks_one_of_two_players_behind_one_address() {
        let house = [who(4, 8), who(3, 7)];
        let bound = Choice::Bind(who(3, 7).0, BindRule::Token);
        assert_eq!(pick(Some(TOKEN_3_7), &house, "7000"), bound);
        let upper = TOKEN_3_7.to_uppercase();
        assert_eq!(pick(Some(&upper), &house, "7000"), bound);
        // The registration is a claim: another zone in it changes nothing.
        assert_eq!(pick(Some(TOKEN_3_7), &house, "2000"), bound);
        // One player found by both rules is one player.
        let twice = [who(3, 7), who(3, 7)];
        assert_eq!(pick(Some(TOKEN_3_7), &twice, "7000"), bound);
    }

    #[test]
    fn a_wrong_token_binds_nothing() {
        let alone = [who(4, 8)];
        // The token of a character that is not among the players of this address, no token at all, an
        // empty one, and a beginning of the right one.
        for token in [Some(TOKEN_3_7), None, Some(""), Some("0")] {
            assert_eq!(pick(token, &alone, "7000"), Choice::Nobody, "{token:?}");
        }
        assert_eq!(
            pick(Some(&TOKEN_3_7[..31]), &[who(3, 7)], "7000"),
            Choice::Nobody
        );
        assert_eq!(pick(Some(TOKEN_3_7), &[], "7000"), Choice::Nobody);
    }

    #[test]
    fn two_characters_with_one_token_are_not_guessed_at() {
        let mut far = who(12, 3);
        far.0.zone_number = 2000;
        let near = who(1, 23);
        assert_eq!(
            pick(Some(TOKEN_1_23), &[near.clone(), who(12, 3)], "7000"),
            Choice::Ambiguous(2)
        );
        // The registration may tell them apart, as without a token.
        assert_eq!(
            pick(Some(TOKEN_1_23), &[near.clone(), far], "7000"),
            Choice::Bind(near.0, BindRule::Token)
        );
    }

    #[test]
    fn the_key_is_never_printed() {
        let key = IdentityKey::new(KEY).unwrap();
        assert!(!format!("{key:?}").contains(KEY));
        assert_eq!(IdentityKey::new(""), None);
    }
}
