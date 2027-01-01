//! The bindings of the chat task (P9-411: moved from `chat/mod.rs`): a `ClientRegistration`, the asks of the
//! directory for a socket's candidates and their answers, binding and unbinding a socket.

use super::sockets::deliver;
use super::*;

impl ChatTask {
    /// A `ClientRegistration`: sent at every connect and zone or channel change (official session
    /// 3, S3.5), so every one is checked again. Over [`REGISTRATION_RATE`] it is a flood
    /// violation; a newer one replaces one not asked for yet and makes the answer of an older ask
    /// stale.
    pub(super) fn registration(&mut self, sid: Sid, registration: ClientRegistration) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        if !entry
            .registration_limiter
            .take(&REGISTRATION_RATE, Instant::now())
        {
            const DETAIL: &str = "registrations over the rate";
            match entry.identity.as_ref().map(|identity| identity.character) {
                Some(character) => SocialViolation::Flood.record_of(
                    SERVICE,
                    &sid,
                    DETAIL,
                    character,
                    &self.settings.reports,
                ),
                None => SocialViolation::Flood.record(SERVICE, &sid, DETAIL),
            }
            return;
        }
        entry.generation = entry.generation.wrapping_add(1);
        entry.last_registration = Some(registration.clone());
        entry.pending_registration = Some(registration);
        entry.pending_is_recheck = false;
        if entry.asking {
            tracing::debug!(service = SERVICE, %sid, generation = entry.generation, "chat registration waits for the running lookup");
        }
        self.pump(sid);
    }

    /// Starts the socket's next ask when none runs: the pending registration first, then the
    /// oldest waiting line. The answer comes back as a lifecycle command.
    pub(super) fn pump(&mut self, sid: Sid) {
        let Some(tx) = self.tx.upgrade() else {
            return;
        };
        let directory = Arc::clone(&self.settings.directory);
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        if entry.asking {
            return;
        }
        if let Some(registration) = entry.pending_registration.take() {
            entry.asking = true;
            let recheck = std::mem::take(&mut entry.pending_is_recheck);
            entry.lookup = Some(Lookup {
                since: self.news.now(),
            });
            let generation = entry.generation;
            // The candidates: the characters of the session-verified clan sockets from the same
            // address, then the players admitted from it (controller ruling, K128, guessed).
            let by_clan: Vec<_> = self
                .clan_peers
                .get(&entry.handshake.peer().ip())
                .into_iter()
                .flatten()
                .map(|&(_, character)| directory.character_identity(character))
                .collect();
            let by_admission = directory.candidates(&entry.handshake);
            tracing::debug!(service = SERVICE, %sid, generation, "chat binding lookup started");
            tokio::spawn(async move {
                // A lookup that times out, or that does not know every player of the address, decides
                // nothing: its partial candidates are dropped (review N-1), and a binding stays as it is
                // (P9-293).
                let candidates = lookup_candidates(by_clan, by_admission, DIRECTORY_TIMEOUT).await;
                if candidates.is_none() {
                    tracing::debug!(service = SERVICE, %sid, "chat binding lookup without a whole answer");
                }
                let answer = Command::Resolved {
                    sid,
                    generation,
                    registration,
                    candidates,
                    recheck,
                };
                deliver(&tx, answer).await;
            });
            return;
        }
        let Some(character) = entry.identity.as_ref().map(|i| i.character) else {
            // Unbound now: its waiting lines go nowhere.
            entry.pending_lines.clear();
            return;
        };
        if let Some(line) = entry.pending_lines.pop_front() {
            entry.asking = true;
            let ask = hearers::ask(directory.as_ref(), character, &line, DIRECTORY_TIMEOUT);
            tokio::spawn(async move {
                let hearers = ask.await;
                deliver(&tx, Command::LineReady { sid, line, hearers }).await;
            });
        }
    }

    pub(super) fn resolved(
        &mut self,
        sid: Sid,
        generation: u64,
        registration: &ClientRegistration,
        candidates: Option<&[(ChatIdentity, BindRule)]>,
        recheck: bool,
    ) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        entry.asking = false;
        let lookup = entry.lookup.take();
        let is_current = generation == entry.generation;
        let bound = entry.identity.as_ref().map(|i| i.character);
        let peer = entry.handshake.peer().ip();
        let is_concerned = |lookup: Lookup| {
            let named = candidates
                .into_iter()
                .flatten()
                .map(|(who, _)| who.character);
            let clan = self.clan_peers.get(&peer).into_iter().flatten();
            let clan = clan.map(|&(_, character)| character);
            let characters = bound.into_iter().chain(named).chain(clan);
            self.news.concerns(lookup.since, peer, characters)
        };
        if !is_current {
            // A newer registration came while this one was asked for, or the socket was superseded:
            // the newer lookup decides.
            tracing::debug!(service = SERVICE, %sid, "stale chat binding answer dropped");
        } else if lookup.is_some_and(is_concerned) {
            // A presence update that concerns the answer came while it was asked for (review I-1): the
            // registration is asked for again.
            tracing::debug!(service = SERVICE, %sid, "stale chat binding answer dropped");
            if let Some(entry) = self.sockets.get_mut(&sid) {
                entry.generation = entry.generation.wrapping_add(1);
                entry.pending_registration = Some(registration.clone());
                entry.pending_is_recheck = recheck;
            }
        } else if let Some(candidates) = candidates {
            self.bind(sid, registration, candidates, recheck);
        } else if let Some(character) = bound {
            // No whole answer decides nothing (P9-293): the binding stays until World says the player left
            // (a presence update) or an answer finds another character.
            tracing::debug!(service = SERVICE, %sid, character_id = character, "chat binding kept without a whole answer");
        } else {
            // Unbound, it stays so: the same as an answer that finds nobody.
            self.bind(sid, registration, &[], recheck);
        }
        self.pump(sid);
    }

    pub(super) fn bind(
        &mut self,
        sid: Sid,
        registration: &ClientRegistration,
        candidates: &[(ChatIdentity, BindRule)],
        recheck: bool,
    ) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        // Every judgement decides anew whether the socket still waits for another one (K418 (2)).
        entry.waits_for = None;
        let entry = &*entry;
        let choice = match self.settings.directory.identity_key() {
            Some(key) => identity::choose_by_token(key, &entry.handshake, candidates, registration),
            None => choose(candidates, registration),
        };
        let (identity, rule) = match choice {
            Choice::Bind(identity, rule) => (identity, rule),
            Choice::Nobody => {
                self.unbind(sid);
                tracing::debug!(service = SERVICE, %sid, "no character found for the chat socket");
                return;
            }
            Choice::Mismatch(_) if recheck => {
                // Review M-1: the client's registration was judged when it came; a server-side
                // re-check records nothing again.
                self.unbind(sid);
                tracing::debug!(service = SERVICE, %sid, "chat re-check found no confirming character");
                return;
            }
            Choice::Mismatch(mismatch) => {
                self.unbind(sid);
                SocialViolation::BindingMismatch.record(SERVICE, &sid, mismatch.as_str());
                return;
            }
            Choice::Transferring => {
                // Task 18 review M-2: a socket in transfer is no violation; the player's admission
                // (a presence update) checks the registration again.
                self.unbind(sid);
                tracing::debug!(service = SERVICE, %sid, "chat socket waits for its player's transfer");
                return;
            }
            Choice::Ambiguous(count) => {
                // K128: players behind one address in the same zone; not a violation. A later
                // registration tries again. One `info` line per socket per minute (review N-3).
                self.unbind(sid);
                let now = Instant::now();
                let first = self.sockets.get_mut(&sid).is_some_and(|entry| {
                    let due = entry.ambiguous_logged.is_none_or(|last| {
                        now.saturating_duration_since(last) >= FLOOD_WARN_INTERVAL
                    });
                    if due {
                        entry.ambiguous_logged = Some(now);
                    }
                    due
                });
                if first {
                    tracing::info!(
                        service = SERVICE,
                        %sid,
                        rule = "ambiguous",
                        candidates = count,
                        "chat socket not bound: more than one character behind the address confirms it"
                    );
                } else {
                    tracing::debug!(service = SERVICE, %sid, rule = "ambiguous", candidates = count, "chat socket still ambiguous");
                }
                return;
            }
        };
        // K418 (2) (RE 93b1b391c: the handshake proves nothing of its own): the character's chat socket that a
        // clan socket verified keeps the character while it is connected; this one binds after it closes.
        if let Some(holder) = self.verified_holder(identity.character, sid) {
            self.unbind(sid);
            let character = identity.character;
            if let Some(entry) = self.sockets.get_mut(&sid) {
                entry.waits_for = Some(character);
            }
            tracing::debug!(
                service = SERVICE,
                %sid,
                holder = %holder,
                character_id = character,
                rule = rule.as_str(),
                "chat socket waits: the verified chat socket of its character is still connected"
            );
            return;
        }
        // A socket that was bound to another character drops that binding first, with the lines that
        // still wait: they must not be spoken as the new one.
        if self.bound_character(sid) != Some(identity.character) {
            self.unbind(sid);
        }
        // A newer socket of the character takes over (reconnect: a fresh handshake, S3.5) when the older one
        // was bound by a zone admission alone (a clan-verified one is kept above, K418 (2)). The
        // superseded socket forgets its registrations and its lookup in flight, so no presence
        // re-check can bind it back (Task 30 review I-2); a registration of its own would.
        if let Some(older) = self.by_character.insert(identity.character, sid)
            && older != sid
            && let Some(entry) = self.sockets.get_mut(&older)
        {
            entry.identity = None;
            entry.bound_by = None;
            entry.last_registration = None;
            entry.pending_registration = None;
            entry.pending_is_recheck = false;
            entry.generation = entry.generation.wrapping_add(1);
            tracing::debug!(service = SERVICE, sid = %older, "chat socket superseded by a newer one");
        }
        tracing::debug!(
            service = SERVICE,
            %sid,
            character_id = identity.character,
            zone = identity.zone_number,
            rule = rule.as_str(),
            "chat socket bound"
        );
        let character = identity.character;
        let pending = self.sockets.get_mut(&sid).and_then(|entry| {
            entry.identity = Some(identity);
            entry.bound_by = Some(rule);
            entry.last_character = Some(character);
            entry.pending_pm_block.take()
        });
        if let Some(note) = pending {
            self.keep_pm_block(sid, character, note);
        }
    }

    /// The character the socket speaks for now.
    pub(super) fn bound_character(&self, sid: Sid) -> Option<i64> {
        Some(self.sockets.get(&sid)?.identity.as_ref()?.character)
    }

    /// K418 (2): the other chat socket bound to `character` that keeps it from `sid`: one a clan socket verified
    /// ([`BindRule::ClanSocket`], or the client's token) that is still connected. A socket bound by a zone admission
    /// alone keeps nothing: a newer socket takes over as before.
    fn verified_holder(&self, character: i64, sid: Sid) -> Option<Sid> {
        let holder = *self.by_character.get(&character)?;
        if holder == sid {
            return None;
        }
        let entry = self.sockets.get(&holder)?;
        let is_verified = matches!(entry.bound_by, Some(BindRule::ClanSocket | BindRule::Token));
        let holds = entry
            .identity
            .as_ref()
            .is_some_and(|identity| identity.character == character);
        (is_verified && holds && entry.socket.connected()).then_some(holder)
    }

    /// Drops the socket's binding (its character keeps no socket). The sockets that waited for this one to let the
    /// character go are checked again (K418 (2)).
    pub(super) fn unbind(&mut self, sid: Sid) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        entry.pending_lines.clear();
        entry.bound_by = None;
        let Some(identity) = entry.identity.take() else {
            return;
        };
        if self.by_character.get(&identity.character) != Some(&sid) {
            return;
        }
        self.by_character.remove(&identity.character);
        let waiting: Vec<Sid> = self
            .sockets
            .iter()
            .filter(|(other, entry)| **other != sid && entry.waits_for == Some(identity.character))
            .map(|(other, _)| *other)
            .collect();
        for other in waiting {
            if let Some(entry) = self.sockets.get_mut(&other) {
                entry.waits_for = None;
            }
            tracing::debug!(
                service = SERVICE,
                sid = %other,
                character_id = identity.character,
                "chat registration checked again: the verified chat socket of its character let it go"
            );
            self.recheck(other);
        }
    }

    pub(super) fn gone(&mut self, sid: Sid) {
        self.unbind(sid);
        if self.sockets.remove(&sid).is_some() {
            tracing::debug!(service = SERVICE, %sid, "chat socket gone");
        }
    }
}

/// Collects a socket's candidates: the clan-socket identities, then the admissions. `None` when the
/// directory does not know every admission, or `timeout` runs out first: the candidates collected so far are dropped, never decided on (an
/// incomplete list could bind the only answer of two players, review N-1).
pub(super) async fn lookup_candidates(
    by_clan: Vec<BoxFuture<'static, Option<ChatIdentity>>>,
    by_admission: BoxFuture<'static, Option<Vec<ChatIdentity>>>,
    timeout: Duration,
) -> Option<Vec<(ChatIdentity, BindRule)>> {
    let lookup = async move {
        let mut candidates = Vec::new();
        for ask in by_clan {
            if let Some(identity) = ask.await {
                candidates.push((identity, BindRule::ClanSocket));
            }
        }
        for identity in by_admission.await? {
            candidates.push((identity, BindRule::ZoneAdmission));
        }
        Some(candidates)
    };
    tokio::time::timeout(timeout, lookup).await.ok().flatten()
}
