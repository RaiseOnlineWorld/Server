//! The option string of a zone login (c2s 0x01, catalog `tcp/opcodes/login.toml#0x01`). Two forms
//! are served:
//! - the first login after the character selection, format string 0x149F1B1B0:
//!   `?LoginType=1?MyUserId=%d?MyCharacterId=%d?MyAccountName=%s?SessionKey=%s?...`;
//! - the login after a zone transfer (Phase 2 Task 27), format string 0x149F1B2A0:
//!   `?LoginType=2?MyUserId=%d?MyCharacterId=%d?SessionKey=%s?TeleportHash=%s?...`, without the
//!   account name (prototype `docs/client-login-response-shape.md` lines 10-12).
//!
//! Every option name comes from the catalog facts `tcp.login.*` and `tcp.teleport_token.*`.

use crate::zone::options::UrlOptions;
use ro_protocol::facts;
use ro_protocol::tcp::LoginRequest;
use ro_util::{AccountId, CharacterId};

/// Which login a c2s 0x01 is.
pub(super) enum LoginKind<'a> {
    /// `LoginType=1`: after the character selection; the account name is checked too (K94 P6).
    First {
        /// `MyAccountName`.
        account_name: &'a str,
    },
    /// `LoginType=2`: after a zone transfer, with the transfer's credential.
    Teleport {
        /// `TeleportHash`. A secret: never logged.
        teleport_hash: &'a str,
    },
}

/// The values of a served c2s 0x01. Borrowed from the request; never logged.
pub(super) struct LoginOptions<'a> {
    pub session_key: &'a str,
    pub character: CharacterId,
    pub user_id: AccountId,
    pub kind: LoginKind<'a>,
}

/// Why a c2s 0x01 is not served.
pub(super) enum LoginParseError {
    /// Not an option string with the options a client writes: a violation.
    Malformed(&'static str),
    /// A well-formed login of a type this server does not serve (`LoginType=3`, ...).
    UnsupportedType,
}

/// The options of a zone login.
pub(super) fn parse_login(request: &LoginRequest) -> Result<LoginOptions<'_>, LoginParseError> {
    use LoginParseError::{Malformed, UnsupportedType};
    // Client 17.0.0 ends some logins with a tail of `tcp.login.tail_len` bytes (absent in the
    // older build). It is never read or logged; a tail of any other length is not a client's.
    if !tail_length_is_a_clients(request.login_tail.len()) {
        return Err(Malformed("login tail of a length no client sends"));
    }
    let options = UrlOptions::parse_bytes(&request.login_request_kv)
        .map_err(|_| Malformed("login string is not an option string"))?;
    let number = |name: &str| options.value(name).and_then(|v| v.parse::<i64>().ok());
    let login_type = number(facts::TCP_LOGIN_LOGIN_TYPE_OPTION)
        .ok_or(Malformed("login type missing or not a number"))?;
    let teleport = match login_type {
        facts::TCP_LOGIN_FIRST_LOGIN_TYPE => false,
        facts::TCP_TELEPORT_TOKEN_LOGIN_TYPE => true,
        _ => return Err(UnsupportedType),
    };
    let session_key = options
        .value(facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION)
        .filter(|v| !v.is_empty())
        .ok_or(Malformed("session key missing"))?;
    let character = number(facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION)
        .ok_or(Malformed("character id missing or not a number"))?;
    let user_id = number(facts::TCP_LOGIN_USER_ID_OPTION)
        .ok_or(Malformed("user id missing or not a number"))?;
    let kind = if teleport {
        let teleport_hash = options
            .value(facts::TCP_TELEPORT_TOKEN_LOGIN_OPTION)
            .filter(|v| !v.is_empty())
            .ok_or(Malformed("teleport hash missing"))?;
        LoginKind::Teleport { teleport_hash }
    } else {
        let account_name = options
            .value(facts::TCP_LOGIN_ACCOUNT_NAME_OPTION)
            .ok_or(Malformed("account name missing"))?;
        LoginKind::First { account_name }
    };
    // K85 (G-P1-09): the other options are parsed and ignored; only their names are logged.
    for name in options.names().filter(|name| {
        ![
            facts::TCP_LOGIN_LOGIN_TYPE_OPTION,
            facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION,
            facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
            facts::TCP_LOGIN_USER_ID_OPTION,
            facts::TCP_LOGIN_ACCOUNT_NAME_OPTION,
            facts::TCP_TELEPORT_TOKEN_LOGIN_OPTION,
        ]
        .contains(name)
    }) {
        tracing::debug!(option = name, "login option ignored");
    }
    Ok(LoginOptions {
        session_key,
        character: CharacterId(character),
        user_id: AccountId(user_id),
        kind,
    })
}

/// Whether a login tail of `len` bytes is one the client writes: none, or `tcp.login.tail_len`.
fn tail_length_is_a_clients(len: usize) -> bool {
    len == 0 || i64::try_from(len).is_ok_and(|len| len == facts::TCP_LOGIN_TAIL_LEN)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;

    /// A first login with `tail` after its options.
    fn login(tail: Vec<u8>) -> LoginRequest {
        let kv = format!(
            "?{}={}?{}=7?{}=11?{}=name?{}=key",
            facts::TCP_LOGIN_LOGIN_TYPE_OPTION,
            facts::TCP_LOGIN_FIRST_LOGIN_TYPE,
            facts::TCP_LOGIN_USER_ID_OPTION,
            facts::TCP_LOGIN_FIRST_LOGIN_CHARACTER_OPTION,
            facts::TCP_LOGIN_ACCOUNT_NAME_OPTION,
            facts::TCP_LOGIN_FIRST_LOGIN_CREDENTIAL_OPTION,
        );
        LoginRequest {
            login_request_kv: kv.into_bytes(),
            cipher_trailer: [0; 4],
            login_tail: tail,
        }
    }

    fn tail_len() -> usize {
        usize::try_from(facts::TCP_LOGIN_TAIL_LEN).unwrap()
    }

    #[test]
    fn a_login_without_a_tail_or_with_the_clients_tail_is_served() {
        assert_eq!(tail_len(), 4, "vacuum guard: the recorded tail length");
        for tail in [Vec::new(), vec![0x5a; tail_len()]] {
            let request = login(tail);
            let parsed = parse_login(&request).ok().unwrap();
            assert_eq!(parsed.character, CharacterId(11));
            assert_eq!(parsed.user_id, AccountId(7));
        }
    }

    #[test]
    fn a_login_whose_tail_has_another_length_is_malformed() {
        for len in [1, tail_len() - 1, tail_len() + 1, 2 * tail_len(), 64] {
            let request = login(vec![0; len]);
            match parse_login(&request) {
                Err(LoginParseError::Malformed(_)) => {}
                _ => panic!("a tail of {len} bytes was served"),
            }
        }
    }
}
