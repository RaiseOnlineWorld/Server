//! The developer test shop opens or closes in the running server (Phase 8 Task 21, G-P3-57): World tells
//! every instance, and each channel that opens later. The rows and the configuration that decide it are
//! read by `ro-server`.

use ro_db::CharacterRepo;
use tokio::sync::mpsc;

use super::handle::Request;
use super::{World, WorldError, WorldHandle};
use crate::instance::InstanceInput;

impl WorldHandle {
    /// Opens or closes the developer test shop in every instance. Returns to how many it was sent; each
    /// takes it with its next tick.
    ///
    /// # Errors
    /// [`WorldError::Closed`].
    pub async fn set_test_shop(&self, is_open: bool) -> Result<usize, WorldError> {
        self.ask(|reply| Request::TestShop { is_open, reply }).await
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    pub(super) fn set_test_shop(&mut self, is_open: bool) -> usize {
        self.test_shop = Some(is_open);
        let mut told = 0;
        for registered in self.registry.iter() {
            tell(&registered.handle.tx, is_open);
            told += 1;
        }
        told
    }

    /// Tells a channel that opened what was changed since the start of the server.
    pub(super) fn send_test_shop(&self, tx: &mpsc::Sender<InstanceInput>) {
        if let Some(is_open) = self.test_shop {
            tell(tx, is_open);
        }
    }
}

fn tell(tx: &mpsc::Sender<InstanceInput>, is_open: bool) {
    let tx = tx.clone();
    tokio::spawn(async move {
        // A closed queue means the instance has ended.
        let _ = tx.send(InstanceInput::TestShop { is_open }).await;
    });
}
