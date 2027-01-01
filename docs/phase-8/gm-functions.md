# Who is a GM

Rule of the user (K240 (5)): whoever uses a GM function is verified as a GM **by the server, from the account's own authority, at every call**. What the client says about itself never counts. Nobody but a full GM (authority 0) may use one; a limited GM (250) may not.

## Where it is looked at

| Way in | Checks, in this order |
|---|---|
| A button of the game's GM window, a typed command, the pawn's GM calls (`GmCall`) | The instance: `on_gm_calls`, before anything else. A call that goes on to World: `ro-server/gm_panel.rs` asks World again. |
| The item, set, drop, skill and trigger pages of that window | The two above (`gm_window.rs`), then the edit reads and locks the rank of the account's row in its own transaction |
| Exile Island (`/zc 5500 <player> <minutes>`) | The two of a typed command, then the rank of the account's row, locked in the transaction of the sentence ([jail.md](jail.md)) |
| The typed punishments (`/Mute`, `/DisableAttack`, `/Banned` and their `Un…`, G-P8-56) | The two of a typed command, then Phase 6's one way in (`ro_db::moderation::verify_in`): the rank and the status of the account's row, locked in the transaction of the punishment ([gm-chat-commands.md](gm-chat-commands.md)) |
| `/PartyTeleport <name>` (G-P8-56) | The two of a typed command; each member comes by the GM's summon (`GmCommand::Summon`) |
| The admin commands `punish` and `pardon` | No account on the admin API (below), and still Phase 6's one way in: the GM login named in the command must be a full GM with an active account |
| The admin command `event_ban <gm login> <character id> <events> <reason...>` (K413 (3)) | The same: the repository verifies the named GM (a full GM with an active account, the target no GM) in the transaction of the ban (`ro_db::EventBanRepo::ban_by_count`) |
| `Server_ClearMyInventoryRequest`, `Server_CraftingXPManupulation`, `Server_RecoverItem`, `Server_ReloadPremiumFromDB` | Their own handlers in the instance |
| The content editor in the browser | Password at the login; the database is asked on every page; the rank is locked while an edit is written |
| A login with a GM's account | Only from the networks of `RO_GM_NETWORKS` |
| The admin API | No account: it listens on the machine itself only. Whoever is on the machine is trusted |
| The admin command `cheat_move <character> <fly\|ghost\|walk>` | The admin API as above, then the instance: the character must be a full GM by the authority it holds at the call (`gm_character.rs`, `gm_cheat_move`); only its own pawn gets `ClientCheatFly`, `ClientCheatGhost` or `ClientCheatWalk` |

A changed authority reaches the player's record in the instance at once, and the session ends a moment later. The client's own flags (`E106F975E`, the GM mode, "free" in a point reset) are compared or ignored, never used.

## The test that watches it

`crates/ro-game/tests/gm_phase3/gate.rs` walks the client's own list of requests, not a list of ours:

- `every_request_that_sounds_like_a_gms_is_one_or_says_why_not`: a request whose name sounds like a GM's stands behind the check, or in a list with its reason.
- `nobody_but_a_full_gm_is_served`: every GM request is sent by a player and by a limited GM. Each is counted against the sender; nothing goes on, nothing is answered, nothing changed.
- `a_full_gm_is_not_refused`: the same from a full GM.

A GM function of a later phase is in the test as soon as it is merged, because its request is in the catalog already. **A handler of its own instead of a `GmCall` must be added to `OTHERS` there.**

## Read through on 2026-12-22

- *This branch (Phases 1 to 4 and 8):* every GM function has the check. None was found without it.
- *Branches of Phases 5 to 7:* `Server_GmQuestOperation` and the two bonus events are `GmCall`s, so the checks above hold for them. `Server_RankReset` (Phase 7) asks in its own handler and is in `OTHERS`. The dungeon entry only reads the authority. `Server_GmSummonParty` is the typed `/PartyTeleport` (K383): a `GmCall` forwarded to World, so the checks above hold for it.

## Read through on 2026-12-26 (after the join of Phase 6)

- The six typed punishment commands and `/PartyTeleport` are served (G-P8-56); the five event commands of Phase 7 stay refused by name. The sentences of Exile Island and the typed punishments are written through Phase 6's single entry point (`moderation::change_in`, `change_with`, `verify_in`; G-P8-70), which reads the GM's rank **and** the account's status (`active`) from its row, locked in the transaction of the change.
- Tests: `ro-server` `content_editor::jail` `a_full_gm_punishes_by_name_until_the_un_command`, `nobody_but_a_full_gm_punishes`; `admin_commands::gm_panel` `a_party_comes_to_the_gm_by_the_name_of_one_member`; `ro-db` `moderation_repo` `only_a_full_gm_punishes_and_never_a_gm`.
