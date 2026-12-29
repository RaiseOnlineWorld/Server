//! The Socket.IO events of a client that the server refuses on purpose (K219 (7); K376 (3) refused the clan
//! socket's `nation-change` until K384 (5) built it, so the table has no row now), from the generated table of decided refusals ([`refused_socketio`], catalog key
//! `refusal` of a `socketio_event`). A socket asks it before any handler:
//!
//! - every refused event is counted in `ro_refused_calls_total{level}`, the counter of the zone's refused calls
//!   (`ro-game` `refusal_log.rs`); one above `expected` is also a [`SocialViolation::RefusedEvent`], counted and
//!   logged only, never reported to the rules (the zone's refused calls do not reach them either);
//! - the socket logs the first refusal of a record, then at most one line per [`REPEATED_LINE_INTERVAL`] with the
//!   repeats since: `debug` for an event the unmodified client sends by itself, else `warn`;
//! - a refusal without an answer ends there: its payload is not read, no handler sees it and nothing is sent. A
//!   refusal with an answer goes on to its handler, which tells the client (the subevent socket's four draw
//!   requests, P9-499).

use std::fmt::Display;
use std::time::Instant;

use ro_protocol::refusal::{Answer, Refusal, RefusalLevel, refused_socketio};
use ro_protocol::socketio::Service;
use ro_util::source_places::{REPEATED_LINE_INTERVAL, RepeatedLines};

use crate::violation::SocialViolation;

/// The counter of the requests refused on purpose, by level: the same counter as the zone's.
pub const REFUSED_CALLS_TOTAL: &str = "ro_refused_calls_total";

/// The refused events of one socket. Its log gates are keyed by the record ids of the generated table, so a
/// client cannot make them grow past that table.
#[derive(Debug)]
pub(crate) struct RefusedEvents {
    service: Service,
    lines: RepeatedLines,
}

impl RefusedEvents {
    /// The refused events of a socket of `service`.
    pub(crate) fn new(service: Service) -> Self {
        Self {
            service,
            lines: RepeatedLines::new(REPEATED_LINE_INTERVAL),
        }
    }

    /// Whether `event` of the socket `sid` ends here: a decided refusal without an answer. A refusal is
    /// counted and logged when its line is due (module documentation).
    pub(crate) fn ends_here(&self, sid: &impl Display, event: &str) -> bool {
        let Some(refusal) = refused_socketio(self.service, event) else {
            return false;
        };
        self.record(sid, refusal, Instant::now());
        refusal.is_silent()
    }

    fn record(&self, sid: &impl Display, refusal: &'static Refusal, now: Instant) {
        let service = self.service.name();
        let level = refusal.level.as_str();
        metrics::counter!(REFUSED_CALLS_TOTAL, "level" => level).increment(1);
        let is_violation = refusal.level != RefusalLevel::Expected;
        if is_violation {
            SocialViolation::RefusedEvent.record(service, sid, refusal.record);
        }
        let Some(repeats) = self.lines.due(refusal.record, now) else {
            return;
        };
        let answer = match refusal.answer {
            Answer::None => "none",
            Answer::Record(id) => id,
        };
        if is_violation {
            tracing::warn!(
                service,
                %sid,
                record = refusal.record,
                level,
                answer,
                decision = refusal.decision,
                repeats,
                "client request refused"
            );
        } else {
            tracing::debug!(
                service,
                %sid,
                record = refusal.record,
                level,
                answer,
                decision = refusal.decision,
                repeats,
                "client request refused"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K384 (5): the clan socket's `nation-change`, refused by K376 (3) until then, goes on to its window; a served
    /// event and an unknown one go on as well.
    #[test]
    fn the_clan_socket_ends_no_event_here() {
        let clan = RefusedEvents::new(Service::Clan);
        assert!(!clan.ends_here(&"sid", "nation-change"));
        assert!(!clan.ends_here(&"sid", "get-server"));
        assert!(!clan.ends_here(&"sid", "no-such-event"));
        assert!(!RefusedEvents::new(Service::Subevent).ends_here(&"sid", "nation-change"));
    }

    /// One line at the first refusal of a record, then none within the interval: the repeats are held back.
    #[test]
    fn a_repeated_refusal_logs_once_per_interval() {
        let clan = RefusedEvents::new(Service::Clan);
        let start = Instant::now();
        let record = "socketio:clan.c2s.nation_change";
        assert_eq!(clan.lines.due(record, start), Some(0));
        assert_eq!(clan.lines.due(record, start), None);
        assert_eq!(
            clan.lines.due(record, start + REPEATED_LINE_INTERVAL),
            Some(1)
        );
    }
}
