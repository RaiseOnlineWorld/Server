//! An item shown to a party, a clan or an alliance (Phase 6 Task 5, G-P4-172). The instance writes the
//! record from the item the player holds ([`crate::item::link`]) and hands it over without waiting; this
//! task asks who is in the group and sends the record to the instance of each member through World.

use std::fmt::Debug;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use ro_protocol::tcp::ChatItemLink;
use ro_util::CharacterId;
use tokio::sync::{Semaphore, mpsc};
use tokio::task::JoinHandle;

use super::{GroupScope, GroupSource, Route, SocialInput};

/// How long a group may take to be known. Ours.
const GROUP_TIMEOUT: Duration = Duration::from_secs(5);
/// How many groups are asked for at once (P9-414; ours): a slow answer holds back no other show, and a burst
/// asks the owners no more than this at a time.
const ASKED_AT_ONCE: usize = 16;

/// An item shown to a group.
#[derive(Debug, Clone)]
pub struct ShownItem {
    /// Who shows it.
    pub by: CharacterId,
    /// To whom.
    pub scope: GroupScope,
    /// The record every member gets.
    pub record: Arc<ChatItemLink>,
}

/// The way of a tick to the groups: it never waits. `false`: the queue is full or closed.
pub trait ShowPort: Send + Sync + Debug {
    /// Shows `shown` to the group.
    #[must_use]
    fn show(&self, shown: ShownItem) -> bool;
}

/// The address of the task.
#[derive(Debug, Clone)]
pub struct ItemShows(mpsc::Sender<ShownItem>);

impl ShowPort for ItemShows {
    fn show(&self, shown: ShownItem) -> bool {
        self.0.try_send(shown).is_ok()
    }
}

/// Starts the task; it ends when every [`ItemShows`] is gone. Each show asks for its group on its own, at most
/// [`ASKED_AT_ONCE`] at a time, so one slow owner holds back no other show (P9-414). The order between the
/// shows of two players does not matter.
pub fn spawn_item_shows(
    groups: Arc<dyn GroupSource>,
    route: Arc<dyn Route>,
    queue: NonZeroUsize,
) -> (ItemShows, JoinHandle<()>) {
    let (tx, mut asked) = mpsc::channel::<ShownItem>(queue.get());
    let task = tokio::spawn(async move {
        let room = Arc::new(Semaphore::new(ASKED_AT_ONCE));
        while let Some(ShownItem { by, scope, record }) = asked.recv().await {
            // Closed only with the task itself.
            let Ok(permit) = Arc::clone(&room).acquire_owned().await else {
                return;
            };
            let groups = Arc::clone(&groups);
            let route = Arc::clone(&route);
            tokio::spawn(async move {
                let _permit = permit;
                let group = tokio::time::timeout(GROUP_TIMEOUT, groups.group(by, scope)).await;
                let Some(group) = group.ok().flatten() else {
                    tracing::debug!(character_id = by.0, ?scope, "item shown to no group");
                    return;
                };
                for member in group.members {
                    route.deliver(member, None, SocialInput::Item(Arc::clone(&record)));
                }
            });
        }
    });
    (ItemShows(tx), task)
}
