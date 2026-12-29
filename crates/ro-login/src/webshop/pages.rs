//! The page tokens of the shop (server memory only): what a page of ours carries in place of the
//! session key. An account has one at most, since World keeps one session per account.
//!
//! **A token and its address** (K407 (3)): a token keeps the address of the request that opened its page,
//! which World had checked against the session's login. Every call still asks World with its own address, so
//! a call from elsewhere is refused there; but a refusal at another address than the token's does not end the
//! token ([`Pages::forget_after_refusal`]): the request from elsewhere does not use it, and the page at home
//! goes on. A GM's session ends at such a refusal (K309 (6)), so its token goes at its next use from home.

use std::collections::HashMap;
use std::net::IpAddr;

use ro_util::credential::SessionKey;

/// Page tokens kept at most: the half that was not used for the longest time is dropped beyond it.
pub const MAX_PAGE_TOKENS: usize = 4096;

/// What a page token stands for.
#[derive(Debug, Clone)]
struct PageEntry {
    session: SessionKey,
    user_id: i64,
    /// The address of the request that opened the page, as one address (IPv4 written as IPv6 is IPv4);
    /// `None` when the listener did not give it.
    from: Option<IpAddr>,
    /// The order of its last use, for the bound.
    used: u64,
}

/// Every page token.
#[derive(Debug, Default)]
pub(super) struct Pages {
    entries: HashMap<String, PageEntry>,
    uses: u64,
}

impl Pages {
    fn next_use(&mut self) -> u64 {
        self.uses = self.uses.saturating_add(1);
        self.uses
    }

    /// The token of `session` of `user_id` (both checked by World, at `from`): the one it has, else `drawn`,
    /// which then replaces the token of the account's session before it. A token keeps the address it was
    /// first issued to: the session's address does not change.
    pub(super) fn token_for(
        &mut self,
        session: SessionKey,
        user_id: i64,
        from: Option<IpAddr>,
        drawn: String,
    ) -> String {
        let known = self
            .entries
            .iter()
            .find(|(_, entry)| entry.session == session && entry.user_id == user_id);
        if let Some((token, _)) = known {
            return token.clone();
        }
        self.entries.retain(|_, entry| entry.user_id != user_id);
        if self.entries.len() >= MAX_PAGE_TOKENS {
            let mut uses: Vec<u64> = self.entries.values().map(|entry| entry.used).collect();
            uses.sort_unstable();
            let cut = uses.get(uses.len() / 2).copied().unwrap_or(u64::MAX);
            self.entries.retain(|_, entry| entry.used >= cut);
        }
        let used = self.next_use();
        self.entries.insert(
            drawn.clone(),
            PageEntry {
                session,
                user_id,
                from: from.map(|from| from.to_canonical()),
                used,
            },
        );
        drawn
    }

    /// The session and account `token` stands for; it counts as a use.
    pub(super) fn session_of(&mut self, token: &str) -> Option<(SessionKey, i64)> {
        let used = self.next_use();
        let entry = self.entries.get_mut(token)?;
        entry.used = used;
        Some((entry.session.clone(), entry.user_id))
    }

    /// Forgets `token` after World refused its session to a request from `from` (area review M-7): the
    /// session is over. A refusal at another address than the token's keeps it (K407 (3)): that request did
    /// not use it. Returns whether the token was forgotten.
    pub(super) fn forget_after_refusal(&mut self, token: &str, from: Option<IpAddr>) -> bool {
        let from = from.map(|from| from.to_canonical());
        let is_elsewhere = self
            .entries
            .get(token)
            .is_some_and(|entry| entry.from.is_some() && from.is_some() && entry.from != from);
        if is_elsewhere {
            return false;
        }
        self.entries.remove(token).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> SessionKey {
        SessionKey::new(text.to_owned())
    }

    #[test]
    fn a_new_session_replaces_its_accounts_old_page() {
        let mut pages = Pages::default();
        pages.token_for(key("a"), 7, None, "old".to_owned());
        pages.token_for(key("b"), 8, None, "other".to_owned());
        pages.token_for(key("c"), 7, None, "new".to_owned());
        assert!(pages.session_of("old").is_none());
        assert_eq!(pages.session_of("other"), Some((key("b"), 8)));
        // Re-review N-5: a second open of the session gets the token the first one got.
        assert_eq!(
            pages.token_for(key("c"), 7, None, "again".to_owned()),
            "new"
        );
        assert!(pages.session_of("again").is_none());
        assert_eq!(pages.session_of("new"), Some((key("c"), 7)));
    }

    /// M-7: beyond the bound the pages in use stay.
    #[test]
    fn beyond_the_bound_the_pages_used_last_stay() {
        let mut pages = Pages::default();
        let count = i64::try_from(MAX_PAGE_TOKENS).unwrap();
        for account in 0..count {
            pages.token_for(key("s"), account, None, format!("t{account}"));
        }
        assert!(
            pages.session_of("t0").is_some(),
            "vacuum guard: none is dropped yet"
        );
        pages.token_for(key("s"), count, None, "one more".to_owned());
        assert!(pages.session_of("t0").is_some(), "used a moment ago");
        assert!(pages.session_of("one more").is_some());
        assert!(pages.session_of("t1").is_none(), "not used since the start");
        assert_eq!(pages.entries.len(), MAX_PAGE_TOKENS / 2 + 1);
    }

    /// K407 (3): a refusal of the session to a request from another address than the token's keeps the token;
    /// one at its own address (the address written as IPv6 too), or of a token without an address, forgets it.
    #[test]
    fn a_refusal_elsewhere_keeps_the_token_and_one_at_home_forgets_it() {
        let home = IpAddr::from([198, 51, 100, 7]);
        let mapped = IpAddr::V6(std::net::Ipv4Addr::new(198, 51, 100, 7).to_ipv6_mapped());
        let elsewhere = IpAddr::from([203, 0, 113, 9]);
        let mut pages = Pages::default();
        pages.token_for(key("a"), 7, Some(home), "bound".to_owned());
        pages.token_for(key("b"), 8, None, "open".to_owned());
        assert!(!pages.forget_after_refusal("bound", Some(elsewhere)));
        assert_eq!(pages.session_of("bound"), Some((key("a"), 7)), "kept");
        assert!(pages.forget_after_refusal("bound", Some(mapped)));
        assert!(
            pages.session_of("bound").is_none(),
            "vacuum guard: forgotten at home"
        );
        assert!(pages.forget_after_refusal("open", Some(elsewhere)));
        assert!(pages.session_of("open").is_none());
        assert!(!pages.forget_after_refusal("gone", Some(home)));
    }
}
