//! Admissions and their leave reports: the [`AdmissionId`] of a zone TCP login, the
//! [`TcpAdmission`] with its drop guard, the [`LeaveReporter`] an instance reports the leave with,
//! the final save's outcome ([`SaveCommitted`]) and the [`UdpAdmission`].

use crate::instance::InstanceHandle;
use crate::moderation::punishment::Punishments;
use crate::violation_policy::Ledger;
use ro_db::{CharacterItem, CharacterRow, CharacterShortcut, PasswordHash, SavedSkill};
use ro_protocol::enums::ECaptchaType;
use ro_util::credential::GuidHash;
use ro_util::{AccountId, CharacterId, Gold};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::mpsc;

/// Identity of one zone TCP admission. A character admitted again gets a new id, so a late leave
/// report of the older admission cannot end the newer one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AdmissionId(pub(super) u64);

impl AdmissionId {
    /// An admission id with the number `value`. Only World mints the ids of real admissions;
    /// this exists for instance tests and fakes and is hidden from the documentation, so no
    /// production code reaches for it.
    #[doc(hidden)]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The number, for logs.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// How a leaving player's final save ended, delivered by the instance's persist phase (Task 29)
/// through [`LeaveReporter::report`] or [`WorldHandle::player_left`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveCommitted {
    /// The final save is committed; or the stay was detached from the stored character and wrote nothing
    /// ([`crate::player::Player::is_detached`]), so the last committed row is the right one.
    Saved,
    /// The player was never fully loaded, so there was nothing to save; the barrier opens all the
    /// same (K94 P10).
    NotLoaded,
    /// The final save could not be committed (refused for good by the database, not committed by
    /// the shutdown drain deadline, or the persistence writer is gone). The barrier opens on the
    /// last committed row; World logs it at `error` and counts it.
    Failed,
}

impl SaveCommitted {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::NotLoaded => "not_loaded",
            Self::Failed => "failed",
        }
    }
}

/// What World hears of one admission's player after its hand-over, in the order it happened: one queue
/// carries both, so a kick is applied before the leave it causes.
#[derive(Debug)]
pub(crate) enum LeaveNote {
    /// The instance kicked the player (`LeaveReason::Kicked`: a GM, the admin API, the violation policy or
    /// a fault the server cannot repair in memory). World ends the login session the stay was admitted with,
    /// and with it the session's side-service sockets (Phase 8 Task 19). Sent in the apply phase that removes
    /// the player, before its [`LeaveNote::Left`], which waits for the final save.
    Kicked {
        character: CharacterId,
        admission: AdmissionId,
    },
    /// The player left and its final save ended.
    Left(LeaveReport),
}

/// The leave of one admission, reported to World.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LeaveReport {
    pub(super) character: CharacterId,
    pub(super) admission: AdmissionId,
    pub(super) final_save: SaveCommitted,
    /// When the player last switched its premium in the stay, if it did (Phase 4 Task 14).
    pub(super) premium_switch: Option<Instant>,
    /// When the character last changed its job in the stay, if it did (Phase 4 Task 34).
    pub(super) job_change: Option<Instant>,
    /// The upgrade attempts since the last solved upgrade captcha, if the stay counted one or solved
    /// it (K324, [`crate::upgrade::tally`]).
    pub(super) upgrades: Option<u32>,
    /// The materials gathered since the last gathering captcha when the stay ended (official guide F 17072);
    /// `None` = not known. Carried past the stay like the upgrades (review r2-client-input-2).
    pub(super) gathered: Option<u32>,
    /// The captcha the player still owes at the end of the stay: one that was open when it left, or one owed
    /// from before and not yet asked again (G-P8-60). `None`: none.
    pub(super) captcha: Option<ECaptchaType>,
    /// What counts against the account (Phase 8 Task 19), back from the stay.
    pub(super) ledger: Option<Box<Ledger>>,
}

/// Reports [`SaveCommitted::NotLoaded`] for its admission when dropped, unless the admission was
/// handed over to an instance.
#[derive(Debug)]
pub(super) struct LeaveGuard {
    pub(super) leaves: mpsc::UnboundedSender<LeaveNote>,
    pub(super) character: CharacterId,
    pub(super) admission: AdmissionId,
    pub(super) armed: bool,
    /// The captcha the character owes (G-P8-60); it stays owed when the player never arrives.
    pub(super) captcha: Option<ECaptchaType>,
    /// What counts against the account, on its way to the instance; it goes back when the player never
    /// arrives.
    pub(super) ledger: Option<Box<Ledger>>,
}

impl Drop for LeaveGuard {
    fn drop(&mut self) {
        if self.armed {
            // An unbounded send never waits and fails only when World is gone (shutdown).
            let _ = self.leaves.send(LeaveNote::Left(LeaveReport {
                character: self.character,
                admission: self.admission,
                final_save: SaveCommitted::NotLoaded,
                premium_switch: None,
                job_change: None,
                upgrades: None,
                gathered: None,
                captcha: self.captcha,
                ledger: self.ledger.take(),
            }));
        }
    }
}

/// A zone TCP login World admitted: what the endpoint checks and what the player is built from.
///
/// Its leave is reported exactly once: by the instance after [`TcpAdmission::hand_over`], or by the
/// admission itself (`NotLoaded`) when it is dropped (whole or in part) before that.
#[derive(Debug)]
pub struct TcpAdmission {
    /// The account (the zone login's `MyUserId` must equal it, K94 P6).
    pub account: AccountId,
    /// The account's login name (the zone login's `MyAccountName` must equal it, K94 P6).
    pub account_name: String,
    /// `game.account.authority`, carried on to the player (K94 P4).
    pub authority: i32,
    /// The admitted character.
    pub character: CharacterId,
    /// This admission; the leave report names it.
    pub admission: AdmissionId,
    /// The instance the connection is handed to.
    pub instance: InstanceHandle,
    /// The credential of the UDP login, sent to the client in s2c 0x01. Single-use.
    pub guid_hash: GuidHash,
    /// The character as stored, loaded after the handover barrier.
    pub row: CharacterRow,
    /// The room the character enters (Phase 7 Task 4a): `row` then names the room's zone and start
    /// place, and this keeps the stored ones. `None` = a channel.
    pub room: Option<super::RoomSeat>,
    /// The account's bank money (`game.account.bank_money`), loaded with the character (not taken
    /// from `/login`: the bank may change between the login and the entry).
    pub bank_money: Gold,
    /// The account's item protection password, loaded with the character (Phase 4 Task 11c).
    pub seal_password: Option<PasswordHash>,
    /// The account's premiums as stored, loaded with the character (Phase 4 Task 14).
    pub premiums: Vec<ro_db::AccountPremium>,
    /// The punishments of the account and the character (Phase 6 Task 19).
    pub punishments: Arc<Punishments>,
    /// The character's inventory, equipment and bag items, loaded with the row (K101 start items).
    pub items: Vec<CharacterItem>,
    /// The character's skill bar rows, loaded with the row.
    pub shortcuts: Vec<CharacterShortcut>,
    /// The character's saved buffs, loaded with the row (Phase 3 Task 28).
    pub saved_skills: Vec<SavedSkill>,
    /// The character's professions, loaded with the row (Phase 4 Task 32).
    pub professions: Vec<ro_db::CharacterProfession>,
    /// The character's registered mounts and pets, loaded with the row (Phase 4 Task 13).
    pub animals: Vec<ro_db::CharacterAnimal>,
    /// The player helper's stored time (Phase 4 Task 33).
    pub helper: ro_db::CharacterHelper,
    /// The character's auto-loot filter, loaded with the row (Phase 4 Task 35).
    pub auto_loot: Option<ro_db::CharacterAutoLoot>,
    /// The character's quest rows, loaded with the row (Phase 5 Task 8).
    pub quests: Vec<ro_db::QuestRow>,
    /// The last daily quest resets, loaded with the row (Phase 5 Task 13).
    pub quest_resets: ro_db::QuestResets,
    /// The quest skills the character has unlocked, loaded with the row (Phase 5 Task 16).
    pub unlocked_skills: Vec<ro_db::SkillUnlock>,
    /// The account's places in the daily sign-in lists, loaded with the row (Phase 7 Task 27, K250).
    pub sign_ins: Vec<ro_db::AccountSignIn>,
    /// The account's bingo cards, loaded with the row (Phase 7 Task 29, K309 (1)).
    pub bingo: Vec<ro_db::StoredBingoCard>,
    /// The character comes from the character list, not from another zone or channel (Phase 7 Task 27).
    pub is_fresh_entry: bool,
    /// The earliest next spin of the quest wheel, loaded with the row (Phase 5 Task 14).
    pub next_wheel_spin: Option<jiff::Timestamp>,
    /// When the account last switched its premium in its login session (Phase 4 Task 14).
    pub last_premium_switch: Option<Instant>,
    /// When the character last changed its job, if this server knows it (Phase 4 Task 34).
    pub last_job_change: Option<Instant>,
    /// The character's upgrade attempts since its last solved upgrade captcha, as this server keeps
    /// them (K324, [`crate::upgrade::tally`]).
    pub upgrades_counted: u32,
    /// The materials the character gathered since its last gathering captcha, as this server keeps them
    /// (official guide F 17072; review r2-client-input-2).
    pub gathered_counted: u32,
    /// When the character last changed the channel in its login session (Phase 5 Task 15b).
    pub last_channel_change: Option<Instant>,
    /// The captcha the character owes from an earlier stay: open when it left (G-P8-60). The instance asks it
    /// again once the client has joined.
    pub captcha_owed: Option<ECaptchaType>,
    pub(super) guard: LeaveGuard,
}

impl TcpAdmission {
    /// The instance has taken the player (its apply phase, Task 32): from now on the instance
    /// reports the leave with [`HandedOver::leave`] ([`LeaveReporter::report`]). Consumes the
    /// admission, so disarming the guard and taking the parts are one step: a partial move can
    /// never fire the guard early.
    pub fn hand_over(self) -> HandedOver {
        let Self {
            account,
            account_name,
            authority,
            character,
            admission,
            instance,
            guid_hash,
            row,
            room,
            bank_money,
            seal_password,
            premiums,
            punishments,
            items,
            shortcuts,
            saved_skills,
            professions,
            animals,
            helper,
            auto_loot,
            quests,
            quest_resets,
            unlocked_skills,
            sign_ins,
            bingo,
            is_fresh_entry,
            next_wheel_spin,
            last_premium_switch,
            last_job_change,
            upgrades_counted,
            gathered_counted,
            last_channel_change,
            captcha_owed,
            mut guard,
        } = self;
        guard.armed = false;
        let leave = LeaveReporter {
            leaves: guard.leaves.clone(),
            character,
            admission,
            armed: true,
            fence: None,
            premium_switch: None,
            job_change: None,
            upgrades: None,
            gathered: None,
            captcha: captcha_owed,
            ledger: guard.ledger.take().unwrap_or_default(),
        };
        HandedOver {
            account,
            account_name,
            authority,
            character,
            admission,
            instance,
            guid_hash,
            row,
            room,
            bank_money,
            seal_password,
            premiums,
            punishments,
            items,
            shortcuts,
            saved_skills,
            professions,
            animals,
            helper,
            auto_loot,
            quests,
            quest_resets,
            unlocked_skills,
            sign_ins,
            bingo,
            is_fresh_entry,
            next_wheel_spin,
            last_premium_switch,
            last_job_change,
            upgrades_counted,
            gathered_counted,
            last_channel_change,
            captcha_owed,
            leave,
        }
    }
}

/// An admission the instance has taken over: the parts of [`TcpAdmission`] without its drop
/// guard. The instance owns the leave report ([`WorldHandle::player_left`] with `admission`).
#[derive(Debug)]
pub struct HandedOver {
    /// The account.
    pub account: AccountId,
    /// The account's login name.
    pub account_name: String,
    /// `game.account.authority` (K94 P4).
    pub authority: i32,
    /// The admitted character.
    pub character: CharacterId,
    /// The admission the leave report names.
    pub admission: AdmissionId,
    /// The instance that took the player.
    pub instance: InstanceHandle,
    /// The credential of the UDP login.
    pub guid_hash: GuidHash,
    /// The character as stored, loaded after the handover barrier.
    pub row: CharacterRow,
    /// The room the character enters ([`TcpAdmission::room`]).
    pub room: Option<super::RoomSeat>,
    /// The account's bank money, loaded with the character.
    pub bank_money: Gold,
    /// The account's item protection password, loaded with the character (Phase 4 Task 11c).
    pub seal_password: Option<PasswordHash>,
    /// The account's premiums as stored, loaded with the character (Phase 4 Task 14).
    pub premiums: Vec<ro_db::AccountPremium>,
    /// The punishments of the account and the character (Phase 6 Task 19).
    pub punishments: Arc<Punishments>,
    /// The character's items, loaded with the row.
    pub items: Vec<CharacterItem>,
    /// The character's skill bar rows, loaded with the row.
    pub shortcuts: Vec<CharacterShortcut>,
    /// The character's saved buffs, loaded with the row (Phase 3 Task 28).
    pub saved_skills: Vec<SavedSkill>,
    /// The character's professions, loaded with the row (Phase 4 Task 32).
    pub professions: Vec<ro_db::CharacterProfession>,
    /// The character's registered mounts and pets, loaded with the row (Phase 4 Task 13).
    pub animals: Vec<ro_db::CharacterAnimal>,
    /// The player helper's stored time (Phase 4 Task 33).
    pub helper: ro_db::CharacterHelper,
    /// The character's auto-loot filter, loaded with the row (Phase 4 Task 35).
    pub auto_loot: Option<ro_db::CharacterAutoLoot>,
    /// The character's quest rows, loaded with the row (Phase 5 Task 8).
    pub quests: Vec<ro_db::QuestRow>,
    /// The last daily quest resets, loaded with the row (Phase 5 Task 13).
    pub quest_resets: ro_db::QuestResets,
    /// The quest skills the character has unlocked, loaded with the row (Phase 5 Task 16).
    pub unlocked_skills: Vec<ro_db::SkillUnlock>,
    /// The account's places in the daily sign-in lists, loaded with the row (Phase 7 Task 27, K250).
    pub sign_ins: Vec<ro_db::AccountSignIn>,
    /// The account's bingo cards, loaded with the row (Phase 7 Task 29, K309 (1)).
    pub bingo: Vec<ro_db::StoredBingoCard>,
    /// The character comes from the character list, not from another zone or channel (Phase 7 Task 27).
    pub is_fresh_entry: bool,
    /// The earliest next spin of the quest wheel, loaded with the row (Phase 5 Task 14).
    pub next_wheel_spin: Option<jiff::Timestamp>,
    /// When the account last switched its premium in its login session (Phase 4 Task 14).
    pub last_premium_switch: Option<Instant>,
    /// When the character last changed its job, if this server knows it (Phase 4 Task 34).
    pub last_job_change: Option<Instant>,
    /// The character's upgrade attempts since its last solved upgrade captcha, as this server keeps
    /// them (K324, [`crate::upgrade::tally`]).
    pub upgrades_counted: u32,
    /// The materials the character gathered since its last gathering captcha, as this server keeps them
    /// (official guide F 17072; review r2-client-input-2).
    pub gathered_counted: u32,
    /// When the character last changed the channel in its login session (Phase 5 Task 15b).
    pub last_channel_change: Option<Instant>,
    /// The captcha the character owes from an earlier stay: open when it left (G-P8-60). The instance asks it
    /// again once the client has joined.
    pub captcha_owed: Option<ECaptchaType>,
    /// Where the instance reports this admission's leave, once.
    pub leave: LeaveReporter,
}

/// Reports the leave of one handed-over admission to World: the instance that took the player
/// calls [`LeaveReporter::report`] once, when the player has left and its final save has ended
/// (spec 11.4). Consuming `self` makes a second report of the same admission impossible. Never
/// waits, so it is callable from a tick.
///
/// A reporter dropped without a report (the player was lost: a bug, or the instance task ended
/// with the player inside) reports [`SaveCommitted::Failed`] itself, so every handed-over
/// admission still ends in exactly one report and its account's handover barrier opens on the last
/// committed row. With a fence ([`LeaveReporter::fenced_by`], set by the instance that takes the
/// player) that report waits, in a task of its own, for a [`crate::persist::PersistJob::Barrier`]
/// queued behind every job the instance queued for the character (final review B I-1).
#[derive(Debug)]
pub struct LeaveReporter {
    pub(super) leaves: mpsc::UnboundedSender<LeaveNote>,
    pub(super) character: CharacterId,
    pub(super) admission: AdmissionId,
    pub(super) armed: bool,
    /// The persistence queue the player's jobs went to: a drop's report waits for its fence.
    pub(super) fence: Option<crate::persist::PersistHandle>,
    /// When the player last switched its premium in the stay.
    pub(super) premium_switch: Option<Instant>,
    /// When the character last changed its job in the stay, if it did (Phase 4 Task 34).
    pub(super) job_change: Option<Instant>,
    /// The upgrade attempts since the last solved upgrade captcha, if the stay counted one or solved it
    /// (K324).
    pub(super) upgrades: Option<u32>,
    /// The materials gathered since the last gathering captcha when the stay ended (official guide F 17072);
    /// `None` = not known. Carried past the stay like the upgrades (review r2-client-input-2).
    pub(super) gathered: Option<u32>,
    /// The captcha the player owes when the stay ends (G-P8-60): set by the instance at the leave.
    pub(super) captcha: Option<ECaptchaType>,
    /// What counts against the account (Phase 8 Task 19): it lies here so that it goes back to World
    /// whatever ends the stay.
    pub(super) ledger: Box<Ledger>,
}

impl LeaveReporter {
    /// What counts against the player's account.
    pub fn ledger_mut(&mut self) -> &mut Ledger {
        &mut self.ledger
    }

    /// [`Self::ledger_mut`], to read (tests, a GM's view).
    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    /// The character whose leave this reports.
    pub fn character(&self) -> CharacterId {
        self.character
    }

    /// The admission whose leave this reports.
    pub fn admission(&self) -> AdmissionId {
        self.admission
    }

    /// This reporter, whose report after a drop waits for every job queued on `persist` for the
    /// character before the drop (the instance's persistence queue).
    pub fn fenced_by(mut self, persist: crate::persist::PersistHandle) -> Self {
        self.fence = Some(persist);
        self
    }

    /// The player switched its premium at `at`: the report carries it to World, which keeps the
    /// cooldown with the login session (Phase 4 Task 14).
    pub(crate) fn premium_switched(&mut self, at: Instant) {
        self.premium_switch = Some(at);
    }

    /// The character changed its job at `at`, carried to World like a premium switch (Phase 4 Task 34).
    pub(crate) fn job_changed(&mut self, at: Instant) {
        self.job_change = Some(at);
    }

    /// The character's upgrade attempts since its last solved upgrade captcha are `count` now, carried
    /// to World, which keeps them past the stay (K324, [`crate::upgrade::tally`]).
    pub(crate) fn upgrades_counted(&mut self, count: u32) {
        self.upgrades = Some(count);
    }

    /// The character's materials gathered since its last gathering captcha are `count` as the stay ends, carried to
    /// World, which keeps them past the stay (official guide F 17072; review r2-client-input-2).
    pub(crate) fn gathered_counted(&mut self, count: u32) {
        self.gathered = Some(count);
    }

    /// The captcha the player owes as it leaves (G-P8-60), carried to World, which asks it again at the next entry
    /// of the character: after a channel change, a zone change or a new login. `None`: none is owed.
    pub(crate) fn captcha_owed(&mut self, kind: Option<ECaptchaType>) {
        self.captcha = kind;
    }

    /// The player is kicked (`LeaveReason::Kicked`, Phase 8 Task 19): World ends the login session the stay
    /// was admitted with, unless a newer login of the account replaced it, and the side services close the
    /// session's sockets. The instance calls it in the apply phase that removes the player, before the
    /// leave's [`Self::report`]. Never waits; a closed World (shutdown) drops it.
    pub fn kicked(&self) {
        // An unbounded send never waits and fails only when World is gone.
        let _ = self.leaves.send(LeaveNote::Kicked {
            character: self.character,
            admission: self.admission,
        });
    }

    /// Reports the leave with how the final save ended. A closed World (shutdown) drops the
    /// report.
    pub fn report(mut self, final_save: SaveCommitted) {
        self.armed = false;
        self.send(final_save);
    }

    pub(super) fn send(&mut self, final_save: SaveCommitted) {
        // An unbounded send never waits and fails only when World is gone.
        let _ = self.leaves.send(LeaveNote::Left(LeaveReport {
            character: self.character,
            admission: self.admission,
            final_save,
            premium_switch: self.premium_switch,
            job_change: self.job_change,
            upgrades: self.upgrades,
            gathered: self.gathered,
            captcha: self.captcha,
            ledger: Some(std::mem::take(&mut self.ledger)),
        }));
    }
}

impl Drop for LeaveReporter {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        tracing::error!(
            character_id = self.character.0,
            admission = self.admission.get(),
            "leave reporter dropped without a report; reporting the final save as failed"
        );
        let runtime = tokio::runtime::Handle::try_current();
        let (Some(persist), Ok(runtime)) = (self.fence.take(), runtime) else {
            self.send(SaveCommitted::Failed);
            return;
        };
        let leaves = self.leaves.clone();
        let report = LeaveReport {
            character: self.character,
            admission: self.admission,
            final_save: SaveCommitted::Failed,
            premium_switch: self.premium_switch,
            job_change: self.job_change,
            upgrades: self.upgrades,
            gathered: self.gathered,
            captcha: self.captcha,
            ledger: Some(std::mem::take(&mut self.ledger)),
        };
        // The fence is queued behind every job the lost instance queued for the character (the
        // channel keeps their order) and answered after them; a stopped or gone writer writes
        // nothing more, so the report goes at once then.
        runtime.spawn(async move {
            let (done, written) = tokio::sync::oneshot::channel();
            let fence = crate::persist::PersistJob::Barrier {
                character: report.character,
                done,
            };
            if persist.enqueue(fence).await.is_ok() {
                let _ = written.await;
            }
            let _ = leaves.send(LeaveNote::Left(report));
        });
    }
}

/// A zone UDP login World admitted.
#[derive(Debug, Clone)]
pub struct UdpAdmission {
    /// The account.
    pub account: AccountId,
    /// The character whose TCP login issued the GuidHash.
    pub character: CharacterId,
    /// The TCP admission the GuidHash was issued with.
    pub admission: AdmissionId,
    /// The instance the TCP connection of the same session was admitted to.
    pub instance: InstanceHandle,
}
