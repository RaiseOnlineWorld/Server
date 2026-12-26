//! The number of this game server (G-P4-55, data review N-4, G-P8-63, P9-252): the
//! `game.game_server.game_server_id` the process runs (K116, the config key `server_id`), which the
//! client gets as the `ID` of `/servers`. Two things follow it, and nothing else names a server:
//!
//! - **The recipe list** a crafting window shows: `MMOInstance_C.ServerId` is that `ID`, and
//!   `Set_DBInfo` picks the list by it (`docs/data/tables/crafting_recipe_list.md` 1c, `verified`).
//!   Each server offers its own list, so a second server on the same database refuses nothing its
//!   window shows. One server may offer another number's list instead: its row's
//!   `game.game_server.crafting_recipe_list` (K374, question P8-N4-1; NULL = its own number), which
//!   replaces the setting `CraftingRecipeListServer` all servers of one database shared.
//! - **The premiums that work here:** `ActiveServer` 0 works everywhere, any other number only on
//!   the server of that number (`HasActivePremium` `0x14568C440`). The client compares it with its
//!   setting `0x14BEEB514`, compiled 1; that the setting follows the chosen server as `ServerId`
//!   does is `guessed` (question P8-N4-2).
//!
//! The boot hands the number, with its row's recipe list, to every instance
//! ([`crate::zone::tcp_session::TcpSessionDeps`]); no constant stands for it.

/// The number of a game server: a `game.game_server_id`, above 0, with the recipe list its row names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerNumber {
    id: i32,
    /// `game.game_server.crafting_recipe_list` (K374): `None` offers the list of `id`.
    recipe_list: Option<i16>,
}

impl ServerNumber {
    /// The development row's number (`ro_db::DEVELOPMENT_SERVER_ID`), which the tests run as; its
    /// own recipe list.
    pub const DEVELOPMENT: Self = Self {
        id: ro_db::DEVELOPMENT_SERVER_ID,
        recipe_list: None,
    };

    /// The server `id`, offering its own recipe list; `None` for a number no `game.game_server` row
    /// can have (0 and below).
    pub const fn new(id: i32) -> Option<Self> {
        if id > 0 {
            Some(Self {
                id,
                recipe_list: None,
            })
        } else {
            None
        }
    }

    /// This server offering the recipe list of `list`, its row's `crafting_recipe_list` (K374);
    /// `None`: its own.
    pub const fn with_recipe_list(self, list: Option<i16>) -> Self {
        Self {
            id: self.id,
            recipe_list: list,
        }
    }

    /// The number.
    pub const fn get(self) -> i32 {
        self.id
    }

    /// The number whose recipe list this server offers (`Set_DBInfo`: 0 Default, 1 AArvad,
    /// 2 Tournament, 3 test server, 4 to 7 Galantis; any other number shows none): the row's
    /// `crafting_recipe_list` when set, else the server's own number, which its clients' windows show.
    pub fn recipe_list(self) -> i64 {
        self.recipe_list.map_or(i64::from(self.id), i64::from)
    }

    /// The `ActiveServer` of a premium bound to this server; `None` when the number does not fit the
    /// wire's byte: then only the premiums of every server work here.
    pub fn premium_server(self) -> Option<u8> {
        u8::try_from(self.id).ok()
    }
}

impl std::fmt::Display for ServerNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.id.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_above_zero_and_a_premium_names_it_in_one_byte() {
        assert_eq!(ServerNumber::new(0), None);
        assert_eq!(ServerNumber::new(-1), None);
        let two = ServerNumber::new(2).map(ServerNumber::get);
        assert_eq!(two, Some(2));
        assert_eq!(ServerNumber::DEVELOPMENT.get(), 1);
        let big = ServerNumber::new(256).map(ServerNumber::premium_server);
        assert_eq!(big, Some(None), "256 does not fit ActiveServer");
        let last = ServerNumber::new(255).map(ServerNumber::premium_server);
        assert_eq!(last, Some(Some(255)), "vacuum guard");
        let list = ServerNumber::new(4).map(ServerNumber::recipe_list);
        assert_eq!(list, Some(4));
    }

    /// K374 (4), P8-N4-1: a server whose row sets `crafting_recipe_list` offers that list; with NULL it
    /// offers the list of its own number. The override names no other server: the premiums still follow
    /// the server's own number.
    #[test]
    fn the_row_s_recipe_list_overrides_the_server_s_own() {
        let four = ServerNumber::new(4);
        assert_eq!(four.map(ServerNumber::recipe_list), Some(4), "vacuum guard");
        let null = four.map(|n| n.with_recipe_list(None));
        assert_eq!(null.map(ServerNumber::recipe_list), Some(4));
        let aarvad = four.map(|n| n.with_recipe_list(Some(1)));
        assert_eq!(aarvad.map(ServerNumber::recipe_list), Some(1));
        assert_eq!(aarvad.map(ServerNumber::get), Some(4));
        assert_eq!(aarvad.map(ServerNumber::premium_server), Some(Some(4)));
        let default = ServerNumber::DEVELOPMENT.with_recipe_list(Some(0));
        assert_eq!(default.recipe_list(), 0, "0, the Default list, is a list");
        assert_eq!(default.get(), 1);
    }
}
