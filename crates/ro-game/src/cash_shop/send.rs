//! The answer to a web shop send ([`ShopSend`]): `ClinetSendWebShop(ID, WebShop, code)`, which the client
//! hands to the open shop page as `"{ID}|{WebShop}|{code}"`. The success was recorded on the official server
//! (2026-12-22); the codes of the refusals are the ones the official page reads
//! (`docs/phase-4/web-shop.md` section 8).

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::{FString, facts};

use super::PurchaseRefusal;
use crate::zone::channel_info::fact_i32;

/// What the page is told about a send (`ClinetSendWebShop.code`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendResult {
    /// The order is in the inventory.
    Sent,
    /// The character is dead or busy ("make sure that you are in the game and your character is alive").
    NotInGame,
    /// The inventory is full.
    NoRoom,
    /// The inventory would be too heavy.
    TooHeavy,
}

impl SendResult {
    /// The result the official page has for `refusal`; `None` for a refusal of ours it has no code for.
    pub fn of_refusal(refusal: PurchaseRefusal) -> Option<Self> {
        match refusal {
            PurchaseRefusal::Busy => Some(Self::NotInGame),
            PurchaseRefusal::NoRoom => Some(Self::NoRoom),
            PurchaseRefusal::Overweight => Some(Self::TooHeavy),
            _ => None,
        }
    }

    /// The `code`.
    pub const fn code(self) -> i32 {
        const SENT: i32 = fact_i32(facts::UDP_WEB_SHOP_SEND_RESULT_SENT);
        const NOT_IN_GAME: i32 = fact_i32(facts::UDP_WEB_SHOP_SEND_RESULT_NOT_IN_GAME);
        const NO_ROOM: i32 = fact_i32(facts::UDP_WEB_SHOP_SEND_RESULT_NO_ROOM);
        const TOO_HEAVY: i32 = fact_i32(facts::UDP_WEB_SHOP_SEND_RESULT_TOO_HEAVY);
        match self {
            Self::Sent => SENT,
            Self::NotInGame => NOT_IN_GAME,
            Self::NoRoom => NO_ROOM,
            Self::TooHeavy => TOO_HEAVY,
        }
    }
}

/// The send an answer belongs to: `ID` and `WebShop` of its `ServerSendWebShop`, as they came. The secret is
/// not kept (R-SEC-1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopSend {
    id: Option<i32>,
    web_shop: Option<FString>,
}

impl ShopSend {
    /// The send `request`.
    pub fn of(request: &pc::ServerSendWebShopParams) -> Self {
        Self {
            id: request.id,
            web_shop: request.web_shop.clone(),
        }
    }

    /// `ClinetSendWebShop` with `result` (the writer leaves a code 0 out, as every default).
    pub fn answer(&self, result: SendResult) -> pc::ClinetSendWebShopParams {
        pc::ClinetSendWebShopParams {
            id: self.id,
            web_shop: self.web_shop.clone(),
            code: Some(result.code()),
        }
    }
}
