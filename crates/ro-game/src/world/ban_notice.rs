//! A full GM's ban or its end reaches every player in the game (K377 (2): officially everybody on the server
//! reads it): World hands the notice to every open instance, the channels and the rooms, and each instance
//! writes `Client_CommandBan` or `Client_CommandUnBan` to each of its joined players in its next tick
//! ([`crate::instance::InstanceInput::BanNotice`]). A player between two instances at that moment (a transfer
//! under way) misses it.

use ro_db::CharacterRepo;
use tokio::sync::mpsc;

use super::handle::Request;
use super::{World, WorldError, WorldHandle};
use crate::gm::BanNotice;
use crate::instance::InstanceInput;

impl WorldHandle {
    /// Hands `notice` to every open instance. Returns to how many it was sent; each takes it with its next tick.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn announce_ban(&self, notice: BanNotice) -> Result<usize, WorldError> {
        self.ask(|reply| Request::BanNotice { notice, reply }).await
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    pub(super) fn announce_ban(&self, notice: &BanNotice) -> usize {
        let mut told = 0_usize;
        for registered in self.registry.iter() {
            tell(&registered.handle.tx, notice.clone());
            told = told.saturating_add(1);
        }
        told
    }
}

fn tell(tx: &mpsc::Sender<InstanceInput>, notice: BanNotice) {
    let tx = tx.clone();
    tokio::spawn(async move {
        // A closed queue means the instance has ended.
        let _ = tx.send(InstanceInput::BanNotice(notice)).await;
    });
}
