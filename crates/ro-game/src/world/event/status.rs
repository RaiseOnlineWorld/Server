//! The running events as the client's status map lists them (`ClientRecvEventStatusMap`, Phase 7 Task 5),
//! and the number an event has on the wire.

use ro_util::EventId;

/// One running event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventStatus {
    /// The event.
    pub event: EventId,
    /// The seconds it still runs; `None` = it has no fixed length.
    pub seconds_left: Option<u64>,
}

/// The number that goes to the client. An event whose official number is not known has a negative one in
/// our tables, which is never sent; until it is known its positive counterpart stands in (guessed, G-P7-01).
/// `None` for a number that has no counterpart.
pub fn wire_event_id(event: EventId) -> Option<i32> {
    event.0.checked_abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_event_id_is_positive() {
        assert_eq!(wire_event_id(EventId(-6)), Some(6));
        assert_eq!(wire_event_id(EventId(6)), Some(6));
        assert_eq!(wire_event_id(EventId(i32::MIN)), None);
    }
}
