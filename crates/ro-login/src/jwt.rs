//! The tokens of the login API: JSON Web Tokens signed with HMAC-SHA256, signed and checked here by
//! hand so their lifetime is measured with the injected clock (R-ARCH-8).
//!
//! Each token carries exactly the official claims in the official order (decision K123; the claim
//! records are catalog `http_object`s, generated into `ro_protocol::http`):
//!
//! - **Pre-login ticket** (`ticket` of `/pre-login`, sent back with `/login`):
//!   [`PreLoginTicketClaims`], 4 claims (Task 42).
//! - **Session token** (`token` of `/login`, the `Authorization` header of every later request):
//!   [`SessionTokenClaims`], 13 claims.
//! - **Character ticket** (`token` of a `/characters` entry, `ticket` of `/select-character`):
//!   [`CharacterTicketClaims`], the 13 session claims and 6 more.
//!
//! No token has a `kind` claim (the official ones have none; a `kind` claim broke the LAN login,
//! Task 42). The kinds are kept apart by their keys instead: [`TokenKeys`] derives one HMAC key per
//! kind from one secret the server draws at start (HKDF-SHA256 with the kind's label), so a token of
//! one kind never verifies as another, and only this process can issue any of them. The tokens die
//! at a restart, like World's sessions; the client does not verify signatures
//! (`http.jwt.byte_exact_required = false`). Reading claims back refuses unknown keys (the generated
//! s2c objects), so a token of another kind would not parse either.
//!
//! A token is never logged (R-SEC-1); errors carry no part of it, and the generated `Debug` of the
//! claims redacts the secret and personal claims (session key, address, hardware id, e-mail, subject).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit as _, Mac as _};
use ro_protocol::facts;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub use ro_protocol::http::{CharacterTicketClaims, PreLoginTicketClaims, SessionTokenClaims};

type HmacSha256 = Hmac<Sha256>;

/// The JOSE header of every token: `{"typ":"JWT","alg":"HS256"}`, the official header in its key
/// order (prototype `logs/server_fullproxy2.log:128,147`).
#[derive(Debug, Serialize, Deserialize)]
struct Header {
    typ: String,
    alg: String,
}

/// `typ` of the header.
const TYP: &str = "JWT";

/// Why a token was refused. Carries nothing of the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum JwtError {
    /// Not three base64url parts, or a part is not the expected JSON.
    #[error("the token is malformed")]
    Malformed,
    /// The header names another algorithm.
    #[error("the token is not HS256")]
    Algorithm,
    /// The signature does not match: forged, or a token of another kind (another key).
    #[error("the token signature does not match")]
    Signature,
    /// `exp` is not after the current time.
    #[error("the token has expired")]
    Expired,
    /// The key cannot key an HMAC, or cannot be derived.
    #[error("the signing key is unusable")]
    Key,
    /// Serializing the claims failed.
    #[error("the claims cannot be serialized")]
    Encode,
}

/// The kinds of token; each has its own signing key ([`TokenKeys`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// The `/pre-login` ticket.
    PreLogin,
    /// The `/login` session token.
    Session,
    /// The character ticket of `/characters`.
    Character,
}

impl TokenKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::PreLogin, Self::Session, Self::Character];

    /// The HKDF `info` of the kind's key (ours; any distinct labels keep the keys apart).
    const fn label(self) -> &'static [u8] {
        match self {
            Self::PreLogin => b"rizeonline login token key: pre-login ticket",
            Self::Session => b"rizeonline login token key: session token",
            Self::Character => b"rizeonline login token key: character ticket",
        }
    }
}

/// Bytes of the secret the server draws at start, and of each derived key (the HMAC-SHA256 output
/// size, RFC 2104 / RFC 5869 recommendation).
pub const TOKEN_SECRET_BYTES: usize = 32;

/// The signing keys of the three token kinds, derived from one secret. `Debug` prints nothing of
/// them (R-SEC-1).
#[derive(Clone)]
pub struct TokenKeys {
    pre_login: [u8; TOKEN_SECRET_BYTES],
    session: [u8; TOKEN_SECRET_BYTES],
    character: [u8; TOKEN_SECRET_BYTES],
}

impl std::fmt::Debug for TokenKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TokenKeys(<redacted>)")
    }
}

impl TokenKeys {
    /// The keys of `secret`: HKDF-SHA256 (RFC 5869, no salt) with each kind's label as `info`.
    pub fn derive(secret: &[u8; TOKEN_SECRET_BYTES]) -> Result<Self, JwtError> {
        let hkdf = Hkdf::<Sha256>::new(None, secret);
        let key = |kind: TokenKind| {
            let mut key = [0u8; TOKEN_SECRET_BYTES];
            // 32 bytes is far below the HKDF limit (255 x 32); the error keeps it total.
            hkdf.expand(kind.label(), &mut key)
                .map(|()| key)
                .map_err(|_| JwtError::Key)
        };
        Ok(Self {
            pre_login: key(TokenKind::PreLogin)?,
            session: key(TokenKind::Session)?,
            character: key(TokenKind::Character)?,
        })
    }

    /// The key of `kind`.
    pub fn key(&self, kind: TokenKind) -> &[u8] {
        match kind {
            TokenKind::PreLogin => &self.pre_login,
            TokenKind::Session => &self.session,
            TokenKind::Character => &self.character,
        }
    }

    /// Signs `claims` with the key of their kind.
    pub fn sign<C: Claims>(&self, claims: &C) -> Result<String, JwtError> {
        sign(claims, self.key(C::KIND))
    }

    /// Verifies `token` as a token of `C`'s kind ([`verify`] with that kind's key).
    pub fn verify<C: Claims>(&self, token: &str, now_s: i64) -> Result<C, JwtError> {
        verify(token, self.key(C::KIND), now_s)
    }
}

/// The claims of one kind of token.
pub trait Claims: Serialize + DeserializeOwned {
    /// The kind, which selects the key.
    const KIND: TokenKind;
    /// `exp`, Unix seconds.
    fn exp(&self) -> i64;
}

impl Claims for PreLoginTicketClaims {
    const KIND: TokenKind = TokenKind::PreLogin;
    fn exp(&self) -> i64 {
        self.exp
    }
}

impl Claims for SessionTokenClaims {
    const KIND: TokenKind = TokenKind::Session;
    fn exp(&self) -> i64 {
        self.exp
    }
}

impl Claims for CharacterTicketClaims {
    const KIND: TokenKind = TokenKind::Character;
    fn exp(&self) -> i64 {
        self.exp
    }
}

/// An HMAC-SHA256 keyed with `key`. HMAC takes a key of any length, so this does not fail in
/// practice; the error keeps it total without a panic.
fn mac(key: &[u8]) -> Result<HmacSha256, JwtError> {
    HmacSha256::new_from_slice(key).map_err(|_| JwtError::Key)
}

/// Signs `claims` with `key`: `base64url(header).base64url(claims).base64url(HMAC-SHA256)`.
pub fn sign<C: Serialize>(claims: &C, key: &[u8]) -> Result<String, JwtError> {
    let header = Header {
        typ: TYP.to_owned(),
        alg: facts::HTTP_JWT_ALG.to_owned(),
    };
    let header = serde_json::to_vec(&header).map_err(|_| JwtError::Encode)?;
    let claims = serde_json::to_vec(claims).map_err(|_| JwtError::Encode)?;
    let mut token = URL_SAFE_NO_PAD.encode(header);
    token.push('.');
    token.push_str(&URL_SAFE_NO_PAD.encode(claims));
    let mut mac = mac(key)?;
    mac.update(token.as_bytes());
    let signature = mac.finalize().into_bytes();
    token.push('.');
    token.push_str(&URL_SAFE_NO_PAD.encode(signature));
    Ok(token)
}

/// Checks the header, the signature (constant time) and `exp > now_s`, then returns the claims.
pub fn verify<C: Claims>(token: &str, key: &[u8], now_s: i64) -> Result<C, JwtError> {
    let mut parts = token.split('.');
    let (Some(header), Some(claims), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(JwtError::Malformed);
    };
    let header_json = URL_SAFE_NO_PAD
        .decode(header)
        .map_err(|_| JwtError::Malformed)?;
    let header_value: Header =
        serde_json::from_slice(&header_json).map_err(|_| JwtError::Malformed)?;
    if header_value.alg != facts::HTTP_JWT_ALG {
        return Err(JwtError::Algorithm);
    }
    let signature = URL_SAFE_NO_PAD
        .decode(signature)
        .map_err(|_| JwtError::Malformed)?;
    let mut mac = mac(key)?;
    mac.update(header.as_bytes());
    mac.update(b".");
    mac.update(claims.as_bytes());
    mac.verify_slice(&signature)
        .map_err(|_| JwtError::Signature)?;
    let claims_json = URL_SAFE_NO_PAD
        .decode(claims)
        .map_err(|_| JwtError::Malformed)?;
    let claims: C = serde_json::from_slice(&claims_json).map_err(|_| JwtError::Malformed)?;
    if claims.exp() <= now_s {
        return Err(JwtError::Expired);
    }
    Ok(claims)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn keys() -> TokenKeys {
        TokenKeys::derive(&[7u8; TOKEN_SECRET_BYTES]).unwrap()
    }

    fn session(exp: i64) -> SessionTokenClaims {
        SessionTokenClaims {
            user_id: 7,
            username: "Ali".to_owned(),
            email: "ali@example.com".to_owned(),
            ip: "198.51.100.20:50123".to_owned(),
            security: String::new(),
            motherboard: "00000000-0000-4000-8000-000000000001".to_owned(),
            is_login: true,
            mobile_login: 0,
            session_key: "00112233445566778899".to_owned(),
            sub: "00000000-0000-4000-8000-000000000007".to_owned(),
            preferred_username: "Ali".to_owned(),
            exp,
            iat: 100,
        }
    }

    fn character(exp: i64) -> CharacterTicketClaims {
        let s = session(exp);
        CharacterTicketClaims {
            user_id: s.user_id,
            username: s.username,
            email: s.email,
            ip: s.ip,
            security: s.security,
            motherboard: s.motherboard,
            is_login: s.is_login,
            mobile_login: s.mobile_login,
            session_key: s.session_key,
            sub: s.sub,
            preferred_username: s.preferred_username,
            exp: s.exp,
            iat: s.iat,
            clan_id: -1,
            character_id: 5,
            level: 1,
            zone_id: 7000,
            server_id: 1,
            world_route: "ab".repeat(32),
        }
    }

    fn pre_login(exp: i64) -> PreLoginTicketClaims {
        PreLoginTicketClaims {
            username: "Ali".to_owned(),
            ip: "198.51.100.20:50123".to_owned(),
            exp,
            iat: 100,
        }
    }

    /// The claim names of a token, in order.
    fn claim_names(token: &str) -> Vec<String> {
        let payload = URL_SAFE_NO_PAD
            .decode(token.split('.').nth(1).unwrap())
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        // serde_json keeps the order with `preserve_order`; read the keys from the text instead so
        // the test does not depend on that feature.
        let text = String::from_utf8(payload).unwrap();
        let names: Vec<String> = value
            .as_object()
            .unwrap()
            .keys()
            .map(|k| (text.find(&format!("\"{k}\":")).unwrap(), k.clone()))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into_values()
            .collect();
        names
    }

    #[test]
    fn round_trip_and_expiry() {
        let keys = keys();
        let token = keys.sign(&session(200)).unwrap();
        assert_eq!(
            keys.verify::<SessionTokenClaims>(&token, 199).unwrap(),
            session(200)
        );
        assert_eq!(
            keys.verify::<SessionTokenClaims>(&token, 200),
            Err(JwtError::Expired)
        );
    }

    #[test]
    fn another_key_or_a_changed_payload_is_refused() {
        let token = sign(&session(200), b"k").unwrap();
        assert_eq!(
            verify::<SessionTokenClaims>(&token, b"other", 0),
            Err(JwtError::Signature)
        );
        let forged = sign(&session(9_999), b"other").unwrap();
        let mut parts: Vec<&str> = token.split('.').collect();
        let forged_parts: Vec<&str> = forged.split('.').collect();
        parts[1] = forged_parts[1];
        assert_eq!(
            verify::<SessionTokenClaims>(&parts.join("."), b"k", 0),
            Err(JwtError::Signature)
        );
    }

    #[test]
    fn garbage_is_malformed_not_a_panic() {
        for token in ["", ".", "..", "a.b.c", "a.b.c.d", "ü.ö.ä", "e30.e30."] {
            assert!(
                verify::<SessionTokenClaims>(token, b"k", 0).is_err(),
                "{token}"
            );
        }
    }

    #[test]
    fn the_keys_differ_per_kind_and_per_secret() {
        let keys = keys();
        let other = TokenKeys::derive(&[8u8; TOKEN_SECRET_BYTES]).unwrap();
        for (i, a) in TokenKind::ALL.into_iter().enumerate() {
            assert_ne!(keys.key(a), other.key(a), "{a:?}: another secret");
            assert_eq!(keys.key(a).len(), TOKEN_SECRET_BYTES);
            for b in TokenKind::ALL.into_iter().skip(i + 1) {
                assert_ne!(keys.key(a), keys.key(b), "{a:?} / {b:?}");
            }
        }
        assert_eq!(format!("{keys:?}"), "TokenKeys(<redacted>)");
    }

    #[test]
    fn a_ticket_of_one_kind_is_refused_as_another() {
        let keys = keys();
        let tokens = [
            (TokenKind::PreLogin, keys.sign(&pre_login(200)).unwrap()),
            (TokenKind::Session, keys.sign(&session(200)).unwrap()),
            (TokenKind::Character, keys.sign(&character(200)).unwrap()),
        ];
        let accepted = |kind: TokenKind, token: &str| match kind {
            TokenKind::PreLogin => keys.verify::<PreLoginTicketClaims>(token, 0).map(|_| ()),
            TokenKind::Session => keys.verify::<SessionTokenClaims>(token, 0).map(|_| ()),
            TokenKind::Character => keys.verify::<CharacterTicketClaims>(token, 0).map(|_| ()),
        };
        let mut pairs = 0;
        for (made, token) in &tokens {
            for asked in TokenKind::ALL {
                if asked == *made {
                    assert_eq!(accepted(asked, token), Ok(()), "{made:?} as itself");
                } else {
                    // the key of another kind: refused at the signature
                    assert_eq!(
                        accepted(asked, token),
                        Err(JwtError::Signature),
                        "{made:?} as {asked:?}"
                    );
                    pairs += 1;
                }
            }
        }
        assert_eq!(pairs, 6, "vacuum guard: every ordered pair of kinds");
        // Even signed with one key the claim sets cannot be read as each other (unknown or
        // missing claims).
        let one = keys.key(TokenKind::Session);
        let session_token = sign(&session(200), one).unwrap();
        assert_eq!(
            verify::<CharacterTicketClaims>(&session_token, one, 0),
            Err(JwtError::Malformed)
        );
        let ticket = sign(&character(200), one).unwrap();
        assert_eq!(
            verify::<SessionTokenClaims>(&ticket, one, 0),
            Err(JwtError::Malformed)
        );
        assert_eq!(
            verify::<PreLoginTicketClaims>(&session_token, one, 0),
            Err(JwtError::Malformed)
        );
    }

    #[test]
    fn no_token_carries_a_kind_claim() {
        let keys = keys();
        for token in [
            keys.sign(&pre_login(200)).unwrap(),
            keys.sign(&session(200)).unwrap(),
            keys.sign(&character(200)).unwrap(),
        ] {
            assert!(!claim_names(&token).iter().any(|n| n == "kind"));
        }
    }

    #[test]
    fn a_pre_login_ticket_has_exactly_the_official_claims_in_order() {
        // Official pre-login ticket: prototype logs/server_fullproxy2.log:128.
        let token = keys().sign(&pre_login(150)).unwrap();
        let payload = token.split('.').nth(1).unwrap();
        assert_eq!(
            URL_SAFE_NO_PAD.decode(payload).unwrap(),
            br#"{"username":"Ali","ip":"198.51.100.20:50123","exp":150,"iat":100}"#
        );
    }

    #[test]
    fn debug_of_the_claims_redacts_secret_and_personal_claims() {
        for text in [
            format!("{:?}", session(200)),
            format!("{:?}", character(200)),
        ] {
            for hidden in [
                "00112233445566778899",
                "ali@example.com",
                "198.51.100.20",
                "00000000-0000-4000-8000-000000000001",
                "00000000-0000-4000-8000-000000000007",
            ] {
                assert!(!text.contains(hidden), "{hidden} in {text}");
            }
            assert!(text.contains("Ali"), "vacuum guard: {text}");
        }
    }

    #[test]
    fn the_header_is_the_official_one() {
        // Header of the official tokens: prototype logs/server_fullproxy2.log:128,147.
        let token = keys().sign(&session(200)).unwrap();
        let header = token.split('.').next().unwrap();
        assert_eq!(
            URL_SAFE_NO_PAD.decode(header).unwrap(),
            br#"{"typ":"JWT","alg":"HS256"}"#
        );
    }

    #[test]
    fn another_algorithm_is_refused() {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT"}"#);
        let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&session(200)).unwrap());
        let token = format!("{header}.{body}.");
        assert_eq!(
            verify::<SessionTokenClaims>(&token, b"k", 0),
            Err(JwtError::Algorithm)
        );
    }
}
