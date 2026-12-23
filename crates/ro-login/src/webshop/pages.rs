//! The page tokens of the shop (server memory only): what a page of ours carries in place of the
//! session key. An account has one at most, since World keeps one session per account.

use std::collections::HashMap;

use ro_util::credential::SessionKey;

/// Page tokens kept at most: the half that was not used for the longest time is dropped beyond it.
pub const MAX_PAGE_TOKENS: usize = 4096;

/// What a page token stands for.
#[derive(Debug, Clone)]
struct PageEntry {
    session: SessionKey,
    user_id: i64,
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

    /// The token of `session` of `user_id` (both checked by World): the one it has, else `drawn`, which
    /// then replaces the token of the account's session before it.
    pub(super) fn token_for(&mut self, session: SessionKey, user_id: i64, drawn: String) -> String {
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

    /// Forgets `token`: its session is over (area review M-7).
    pub(super) fn remove(&mut self, token: &str) {
        self.entries.remove(token);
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
        pages.token_for(key("a"), 7, "old".to_owned());
        pages.token_for(key("b"), 8, "other".to_owned());
        pages.token_for(key("c"), 7, "new".to_owned());
        assert!(pages.session_of("old").is_none());
        assert_eq!(pages.session_of("other"), Some((key("b"), 8)));
        // Re-review N-5: a second open of the session gets the token the first one got.
        assert_eq!(pages.token_for(key("c"), 7, "again".to_owned()), "new");
        assert!(pages.session_of("again").is_none());
        assert_eq!(pages.session_of("new"), Some((key("c"), 7)));
    }

    /// M-7: beyond the bound the pages in use stay.
    #[test]
    fn beyond_the_bound_the_pages_used_last_stay() {
        let mut pages = Pages::default();
        let count = i64::try_from(MAX_PAGE_TOKENS).unwrap();
        for account in 0..count {
            pages.token_for(key("s"), account, format!("t{account}"));
        }
        assert!(
            pages.session_of("t0").is_some(),
            "vacuum guard: none is dropped yet"
        );
        pages.token_for(key("s"), count, "one more".to_owned());
        assert!(pages.session_of("t0").is_some(), "used a moment ago");
        assert!(pages.session_of("one more").is_some());
        assert!(pages.session_of("t1").is_none(), "not used since the start");
        assert_eq!(pages.entries.len(), MAX_PAGE_TOKENS / 2 + 1);
    }
}
