//! What the clan socket asks of the game ([`ClanService`]), in plain types: this crate knows no game state
//! (R-ARCH-5). The server ties it to the clans' owner.
//!
//! The character is always the one the session of the socket selected. Every id a client names in an event
//! is part of its request; whether it may do that is the owner's answer.

use futures::future::BoxFuture;

/// The rank of a member as the clan socket counts it (`docs/phase-6/re-clan.md`, P6-R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanRole {
    /// 50.
    Leader,
    /// 5.
    Assistant,
    /// 0.
    Member,
}

impl ClanRole {
    /// The number on the wire.
    pub const fn code(self) -> i64 {
        match self {
            Self::Leader => 50,
            Self::Assistant => 5,
            Self::Member => 0,
        }
    }

    /// The rank with this number.
    pub fn from_code(code: i64) -> Option<Self> {
        [Self::Leader, Self::Assistant, Self::Member]
            .into_iter()
            .find(|role| role.code() == code)
    }
}

/// An amount of everything a clan holds or a member gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClanAmounts {
    /// Gold.
    pub gold: i64,
    /// Battle points.
    pub battle_points: i64,
    /// Rise Cash.
    pub cash: i64,
    /// Action points.
    pub action_points: i64,
}

/// A clan as the socket shows it to a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanView {
    /// Its number.
    pub id: i64,
    /// Its name.
    pub name: String,
    /// `Nation`.
    pub nation: i32,
    /// `EClanTypeFlag`.
    pub flag: i32,
    /// The number of its emblem.
    pub symbol: i32,
    /// What it says about itself.
    pub description: String,
    /// When it was founded, ISO 8601.
    pub created_at: String,
    /// The clan that leads its alliance, if it is not itself.
    pub parent: Option<i64>,
    /// 0 to 6.
    pub grade: i32,
    /// Its cape.
    pub cape: Option<i32>,
    /// The join rule.
    pub application_type: i32,
    /// Lowest level that may ask to join.
    pub minimum_level: i32,
    /// Fewest battle points that may ask to join.
    pub minimum_points: i64,
    /// The members it may have without a Main Hall.
    pub base_member_limit: i64,
    /// The members it may have now.
    pub member_limit: i64,
    /// Its balances.
    pub balances: ClanAmounts,
    /// Its members.
    pub members: Vec<ClanMemberView>,
}

/// A member of a clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanMemberView {
    /// The character.
    pub character: i64,
    /// Its name.
    pub name: String,
    /// `PlayerClass`.
    pub class: i32,
    /// Its level.
    pub level: i32,
    /// Its awake level.
    pub awake_level: i32,
    /// Its rank.
    pub role: ClanRole,
    /// Whether it plays now.
    pub is_online: bool,
    /// When it joined, ISO 8601.
    pub joined_at: String,
    /// When it left the game last, ISO 8601.
    pub last_login: Option<String>,
    /// What it gave.
    pub donated: ClanAmounts,
}

/// What a level of a building gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingEffect {
    /// A bonus of the members, or the places of the Warehouse.
    Bonus {
        /// `EExternalBonusTypes`.
        kind: i32,
        /// How much.
        amount: i32,
        /// Whether it is a percent: the client reads that under another key.
        is_percent: bool,
    },
    /// The Main Hall.
    Hall {
        /// Members it adds.
        members: i32,
        /// The grade of the clan.
        grade: i32,
    },
}

/// What a level or a repair asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Gold.
    Gold,
    /// Battle points.
    BattlePoints,
    /// Pieces of this item.
    Item(i32),
}

/// One thing a level or a repair asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Need {
    /// What.
    pub what: Asked,
    /// Its name.
    pub name: String,
    /// How much.
    pub amount: i64,
}

/// A construction under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Construction {
    /// Seconds until it is finished.
    pub remaining_s: i32,
    /// Seconds the level takes.
    pub total_s: i32,
    /// Percent of that which speed-ups took off so far.
    pub sped_percent: i32,
}

/// The bonus of a building, activated by the leader or an assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingBonus {
    /// Seconds one activation lasts.
    pub lasts_s: i64,
    /// Seconds from an activation to the next.
    pub wait_s: i64,
    /// Activations before a repair.
    pub maximum_uses: i32,
    /// Activations since the last one.
    pub uses: i32,
    /// Whether it runs now.
    pub is_running: bool,
}

/// A building of a clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildingView {
    /// Its number.
    pub id: i32,
    /// Its name in the clan's nation.
    pub name: String,
    /// The finished level.
    pub level: i32,
    /// The highest one.
    pub maximum_level: i32,
    /// Whether the buildings before the next level stand.
    pub is_upgradable: bool,
    /// Whether its bonus waits for a repair.
    pub needs_repair: bool,
    /// Percent of the time of a level that speed-ups may take off.
    pub speed_up_percent: i32,
    /// The construction under way.
    pub construction: Option<Construction>,
    /// Seconds the next level takes; 0 at the highest.
    pub next_s: i32,
    /// What the next level asks for.
    pub needs: Vec<Need>,
    /// What a repair asks for.
    pub repair: Vec<Need>,
    /// What each level gives, from level 1 on.
    pub levels: Vec<Vec<BuildingEffect>>,
    /// Its bonus; `None` for a building that is always on.
    pub bonus: Option<BuildingBonus>,
}

impl BuildingView {
    /// What `level` gives; nothing at 0 and above the highest.
    pub fn effects(&self, level: i32) -> &[BuildingEffect] {
        usize::try_from(level)
            .ok()
            .and_then(|level| self.levels.get(level.checked_sub(1)?))
            .map_or(&[], Vec::as_slice)
    }
}

/// The buildings and the Warehouse of a clan.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClanYard {
    /// `Nation` of the clan.
    pub nation: i32,
    /// Every building, begun or not.
    pub buildings: Vec<BuildingView>,
    /// How many kinds of material the Warehouse holds.
    pub material_places: i32,
    /// The speed-ups in the Warehouse: item number and pieces.
    pub speed_ups: Vec<(i32, i64)>,
    /// The materials: item number and pieces.
    pub materials: Vec<(i32, i64)>,
    /// The blueprints among them.
    pub blueprints: i64,
    /// The clan's balances.
    pub balances: ClanAmounts,
    /// What the clan shop sells.
    pub goods: Vec<ClanGood>,
}

/// Something the clan shop sells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanGood {
    /// Its number. The client buys by it, and chooses the picture by it.
    pub id: i32,
    /// Its name, with what it is paid in: the window shows a bare number.
    pub name: String,
    /// Its price.
    pub price: i64,
}

/// What a member gives to a balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClanMoney {
    /// `GOLD`.
    Gold,
    /// `BP`.
    BattlePoints,
    /// `CASH`.
    Cash,
    /// `ACP`.
    ActionPoints,
}

/// The form of a new clan as the client filled it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanForm {
    /// Its name.
    pub name: String,
    /// The number of its emblem.
    pub symbol: i32,
    /// What it says about itself.
    pub description: String,
    /// The join rule.
    pub application_type: i16,
    /// Lowest level that may ask to join.
    pub minimum_level: i32,
    /// Fewest battle points that may ask to join.
    pub minimum_points: i64,
}

/// What a clan says about itself and asks for, as the client filled it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClanTerms {
    /// What it says about itself.
    pub description: String,
    /// The join rule.
    pub application_type: i16,
    /// Lowest level that may ask to join.
    pub minimum_level: i32,
    /// Fewest battle points that may ask to join.
    pub minimum_points: i64,
}

/// Which clans a window asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanSearch {
    /// Those with this text in the name.
    Named(String),
    /// Those a player with these values may ask.
    Open {
        /// The lowest grade.
        grade: i64,
        /// The player's level; 0 for every clan.
        level: i64,
        /// The player's battle points; 0 for every clan.
        points: i64,
    },
    /// The ranking.
    Ranking,
    /// The ally of the own clan.
    Ally,
}

/// The moves of the Clan Bank a log window asks for (`clan-bank` `filter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankMove {
    /// Something was put in (`put`).
    Put,
    /// Something was taken out (`take`).
    Take,
}

/// One move of the Clan Bank, as its log window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankLogRow {
    /// Put in or taken out.
    pub kind: BankMove,
    /// Who moved it.
    pub character_name: String,
    /// The item's name; empty for coins.
    pub item_name: String,
    /// The pieces of an item; 0 for coins.
    pub pieces: i64,
    /// The coins; 0 for an item.
    pub coins: i64,
    /// When, ISO 8601.
    pub at: String,
}

/// The Clan Bank log window's moves of the own clan (`logs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankLog {
    /// The moves `filter` asked for, the newest first.
    pub rows: Vec<BankLogRow>,
}

/// The Clan Bank log window's header of the own clan (`get`): what the clan's state in memory holds, so no diary is
/// read for it (social-desks-2, K171).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankHeader {
    /// The coins in the bank.
    pub coins: i64,
    /// Whether the clan's Clan Premium runs.
    pub is_premium: bool,
}

/// An open application to the own clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplicationView {
    /// Who asks.
    pub character: i64,
    /// Its name.
    pub name: String,
    /// `PlayerClass`.
    pub class: i32,
    /// Its level.
    pub level: i32,
    /// Its battle points.
    pub battle_points: i64,
    /// Those of this month.
    pub battle_points_monthly: i64,
    /// Whether it plays now.
    pub is_online: bool,
    /// When it asked, ISO 8601.
    pub at: String,
}

/// In what a cape is paid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapePay {
    /// `gold`.
    Gold,
    /// `bp`.
    BattlePoints,
    /// `cash`.
    Cash,
}

/// A cape a clan can buy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapeView {
    /// Its number.
    pub id: i32,
    /// Its price.
    pub price: i64,
    /// In what.
    pub pay: CapePay,
}

/// The capes for a clan of this grade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapeShelf {
    /// The grade.
    pub grade: i32,
    /// The capes.
    pub capes: Vec<CapeView>,
}

/// Something a player does about a clan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClanAct {
    /// Found one.
    Create(ClanForm),
    /// Ask to join this one.
    Join(i64),
    /// Take the application to this one back.
    CancelApplication(i64),
    /// Answer the application of a player to the own clan.
    AnswerApplication {
        /// The player.
        character: i64,
        /// Yes or no.
        accept: bool,
    },
    /// Invite a player.
    Invite(i64),
    /// Accept the invitation of a player.
    AcceptInvite(i64),
    /// Say something else about the own clan.
    Describe(ClanTerms),
    /// Buy a cape.
    BuyCape(i64),
    /// Give the own clan this name for its donated Rise Cash (2,750, official forum guide; K392).
    Rename(String),
    /// Give the own clan this name with the Clan Name Change Scroll (K384 (5)).
    RenameWithItem(String),
    /// Move the whole clan to the other nation (K391 (2)).
    ChangeNation,
    /// Ask the clan this player leads to become an ally.
    AskAlly(i64),
    /// Answer the clan that asked.
    AnswerAlly {
        /// That clan.
        parent: i64,
        /// Yes or no.
        accept: bool,
    },
    /// End the alliance, with this clan when the client names one.
    EndAlly(Option<i64>),
    /// Leave the own one.
    Leave,
    /// Remove a member.
    Kick(i64),
    /// Give a member another rank.
    SetRole {
        /// The member.
        character: i64,
        /// Its new rank.
        role: ClanRole,
    },
    /// Give to a balance of the own clan.
    Donate {
        /// What.
        money: ClanMoney,
        /// How much.
        amount: i64,
    },
    /// Give building material to the Warehouse.
    DonateMaterial {
        /// `item_id`.
        item: i64,
        /// Pieces.
        count: i64,
    },
    /// Destroy an entry of the Warehouse (`get-warehouse {action: "delete", id}`): the material with all its pieces;
    /// nothing comes back (official, F 17974; WP-2.9). The `id` of an entry is its `item_id`.
    DestroyMaterial(i64),
    /// Start the next level of this building.
    Upgrade(i64),
    /// Repair this building.
    Repair(i64),
    /// Use one speed-up on the construction of a building.
    SpeedUp {
        /// The building.
        building: i64,
        /// `item_id`.
        item: i64,
    },
    /// Activate the bonus of this `EExternalBonusTypes`.
    Activate(i64),
    /// Buy in the clan shop.
    Buy {
        /// The number of the good.
        good: i64,
        /// How many.
        count: i64,
    },
    /// Something the server cannot do yet, as nobody knows what it does (question R9): stop a construction. The
    /// player reads so.
    NotYet,
}

/// The game behind the clan socket.
pub trait ClanService: Send + Sync + 'static {
    /// The clan of `character`; `None` without one, or when nobody answers.
    fn clan(&self, character: i64) -> BoxFuture<'static, Option<ClanView>>;

    /// The buildings and the Warehouse of the clan of `character`; `None` without a clan, or when nobody
    /// answers.
    fn yard(&self, character: i64) -> BoxFuture<'static, Option<ClanYard>>;

    /// Any clan by its number.
    fn look(&self, clan: i64) -> BoxFuture<'static, Option<ClanView>>;

    /// The clans `search` of `character` finds, in their order.
    fn list(&self, character: i64, search: ClanSearch) -> BoxFuture<'static, Vec<ClanView>>;

    /// The clans `character` has asked and waits for: number and name.
    fn asked(&self, character: i64) -> BoxFuture<'static, Vec<(i64, String)>>;

    /// The open applications to the clan of `character`; none when its rank may not see them.
    fn applications(&self, character: i64) -> BoxFuture<'static, Vec<ApplicationView>>;

    /// The capes for the clan of `character`; `None` without one.
    fn capes(&self, character: i64) -> BoxFuture<'static, Option<CapeShelf>>;

    /// The diary of the clan of `character`, the newest first: text and moment, ISO 8601.
    fn diary(&self, character: i64) -> BoxFuture<'static, Vec<(String, String)>>;

    /// The Clan Bank log of the clan of `character` with the moves of `filter` (every move when `None`); `None`
    /// without a clan, when nobody answers, or when the moves cannot be read (never a log that looks empty or cut
    /// short).
    fn bank_log(
        &self,
        character: i64,
        filter: Option<BankMove>,
    ) -> BoxFuture<'static, Option<BankLog>>;

    /// The Clan Bank log window's header of the clan of `character`: its coins and its Clan Premium, from the clan's
    /// state alone (no diary, no character is read); `None` without a clan, or when nobody answers.
    fn bank_header(&self, character: i64) -> BoxFuture<'static, Option<BankHeader>>;

    /// Carries out `act` of `character`; whether it was done. The player reads a refusal in the game's own
    /// chat window: no recorded message of the socket carries one.
    fn act(&self, character: i64, act: ClanAct) -> BoxFuture<'static, bool>;
}
