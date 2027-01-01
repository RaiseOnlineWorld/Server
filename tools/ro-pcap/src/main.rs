//! `ro-pcap convert`, `convert-http`, `convert-teleport`, `convert-sio-chat`, `convert-gate-text`,
//! `convert-combat` and the other `convert-*` commands: build the sanitized golden fixtures; `walk-zone`: the zone UDP report;
//! `walk-tcp`: the zone TCP report (see the crate documentation).
#![allow(
    clippy::print_stdout,
    reason = "command line tool: the summary line is its output"
)]

use anyhow::Context;
use clap::{Parser, Subcommand};
use ro_pcap::{
    CombatConvertOptions, ConvertOptions, DeathConvertOptions, GateTextConvertOptions,
    HttpConvertOptions, LootConvertOptions, MIN_SAMPLES_COMBAT, MIN_SAMPLES_DEATH,
    MIN_SAMPLES_GATE_TEXT, MIN_SAMPLES_HTTP, MIN_SAMPLES_LOOT, MIN_SAMPLES_OPENS,
    MIN_SAMPLES_SIO_CHAT, MIN_SAMPLES_TELEPORT, OpensConvertOptions, SioChatConvertOptions,
    TeleportConvertOptions, WalkOptions, convert, convert_combat, convert_death, convert_gate_text,
    convert_http, convert_loot, convert_opens, convert_sio_chat, convert_teleport, walk_tcp,
    walk_zone_with,
};
use ro_pcap::{MIN_SAMPLES_NPC_UPDATES, NpcUpdatesConvertOptions, convert_npc_updates};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "ro-pcap", about = "Golden fixture tools")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Convert the prototype's pcap corpora into sanitized golden fixtures.
    Convert {
        /// `frames.jsonl` (TCP and UDP frames).
        #[arg(long)]
        frames: PathBuf,
        /// `nmt-corpus.jsonl`.
        #[arg(long)]
        nmt: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long)]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04`.
        #[arg(long)]
        out: PathBuf,
        /// A pcapng capture with zone sessions (repeat for each); builds the UDP fixtures.
        #[arg(long = "udp")]
        udp: Vec<PathBuf>,
        /// The prototype's `data/` directory (needed with `--udp`).
        #[arg(long = "udp-data")]
        udp_data: Option<PathBuf>,
    },
    /// Convert the official login HTTP API bodies into `http.jsonl` and the `[http]` tables of
    /// `fixtures.toml`.
    ConvertHttp {
        /// Login cache directory or file of the prototype (`login-cache`); repeatable.
        #[arg(long)]
        input: Vec<PathBuf>,
        /// Server log of the prototype (`logs/<name>.log`); repeatable.
        #[arg(long)]
        log: Vec<PathBuf>,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest records to write.
        #[arg(long, default_value_t = MIN_SAMPLES_HTTP)]
        min_samples: usize,
    },
    /// Walk the zone UDP sessions of one capture and print what its zone and channel changes
    /// carry (Phase 2 Task 16b): `TeleportUserSucces`, `SetZoneName`, `ReloadZoneClinet`, the
    /// sessions' ends, `SocialGameState_C`'s property updates, the level actors' closes and
    /// reopens, and the client's RPC calls; and what combat needs (Phase 3 Task 15a): the frames
    /// and parameters of the loot, gold, shop, experience, level and death RPCs (a text only as
    /// its length) and the archetype of every actor channel open and close. A session is walked
    /// with the datagrams of every capture interface. Writes no file; the output names the
    /// official servers' addresses, so keep it local.
    WalkZone {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Also list every property tape of the spawned NPCs' channels (`BP_NPC_Base_C`): its
        /// frame, open or update, its fields and the values of `hp`, `MaxHp`, `bHidden`,
        /// `IsNpcSleep`, `RemoteViewPitch16` and `ReplicatedMovementMode` (Phase 3 Task 20).
        #[arg(long)]
        npc_props: bool,
        /// Also list every property tape of the pets' channels (`Pet_C`): its frame, open or update,
        /// whether it is the connection's own pet or another player's, its fields and the values of
        /// `SpawnSSid`, `hp` and `MaxHp` (Phase 4 Task 13)
        #[arg(long)]
        pets: bool,
        /// Also list the placed town NPCs: every `InitNpcClinet` with its values and every open of a
        /// placed `NPC_C` with its `SpawnSSid`, `hp` and `MaxHp` (Phase 4 Task 24).
        #[arg(long)]
        town_npcs: bool,
        /// Also list every property tape of the player pawns' channels
        /// (`ModularPlayerCharacter_C`): its frame, open or update, the connection's own pawn or
        /// another player's, its fields and the values of `m_bResHpType`, `m_bInvisibilityType`,
        /// `SlectTargetIdle` and `ReplicatedMovementMode` (Phase 4 Task 23).
        #[arg(long)]
        pawn_props: bool,
        /// Print only how fast each session's client sent: the most datagrams, bytes and calls in
        /// any window of 0.1, 1, 2 and 10 seconds, and the same per RPC (Phase 4 Task 20).
        #[arg(long)]
        rates: bool,
    },
    /// Walk the zone TCP streams of one capture (decrypted in memory with the nonce of each
    /// stream's own nonce frame): per stream the counts and frame ranges per opcode and
    /// sub-opcode, and with `--from` and `--to` per frame the catalog record with its decoded
    /// fields. A text is printed as its character count only (but a monster's name); a record no
    /// catalog layout decodes is printed as `open`, with its bytes only when no record of its
    /// opcode can hold a text. A connection that begins with a nonce frame but does not log in
    /// as a zone connection is counted by first byte only. Ids of players (actor, character,
    /// clan and player ids) are printed as numbers: writes no file, keep the output local and
    /// never quote such an id in a committed file.
    WalkTcp {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// First frame to list (with `--to`).
        #[arg(long, requires = "to")]
        from: Option<u64>,
        /// Last frame to list.
        #[arg(long, requires = "from")]
        to: Option<u64>,
    },
    /// Cut the zone TCP records a frame manifest names (monster kills) out of a capture into
    /// `combat-<tag>.jsonl` and the `[combat-<tag>]` tables of `fixtures.toml`: the attacker's
    /// actor id, character id and name replaced in place, monster names and ids kept; a record
    /// that still holds an identity of the capture is refused.
    ConvertCombat {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// The frame manifest (TOML).
        #[arg(long)]
        manifest: PathBuf,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/existing`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest records to write.
        #[arg(long, default_value_t = MIN_SAMPLES_COMBAT)]
        min_samples: usize,
    },
    /// Convert the `TeleportUserSucces` fields of a zone capture into `udp-teleport.jsonl` and the
    /// `[udp-teleport]` tables of `fixtures.toml`, the secret and identity members replaced in
    /// place by placeholders of the same length.
    ConvertTeleport {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest fields to write.
        #[arg(long, default_value_t = MIN_SAMPLES_TELEPORT)]
        min_samples: usize,
    },
    /// Convert the s2c `DeathNotify` fields (a spawned monster's and a player's pawn), the
    /// `RespawnClient` fields and the `ClinetNativeDeatNotice` fields of zone captures into
    /// `udp-death.jsonl` and the `[udp-death]` tables of `fixtures.toml` (Phase 3 Task 26; a death
    /// notice's two names replaced in place by synthetic names of the same length).
    ConvertDeath {
        /// The pcapng captures, in this order (`--capture` once per capture).
        #[arg(long, required = true)]
        capture: Vec<PathBuf>,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest fields to write.
        #[arg(long, default_value_t = MIN_SAMPLES_DEATH)]
        min_samples: usize,
    },
    /// Convert the s2c loot answers (`OpenLootContainer`, `DropItemSucces`, `ClientReceiveLoot`,
    /// the gold picked up) of zone captures into `udp-loot.jsonl` and the `[udp-loot]` tables of
    /// `fixtures.toml` (Phase 3 Task 30; nothing to replace, a loot notification is refused).
    ConvertLoot {
        /// The pcapng captures, in this order (`--capture` once per capture).
        #[arg(long, required = true)]
        capture: Vec<PathBuf>,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest fields to write.
        #[arg(long, default_value_t = MIN_SAMPLES_LOOT)]
        min_samples: usize,
    },
    /// Convert the property updates of the spawned NPCs' channels (`BP_NPC_Base_C`) of a zone capture into
    /// `udp-npc-updates.jsonl` and the `[udp-npc-updates]` tables of `fixtures.toml` (P11-103): the first tapes of
    /// `hp` alone, of `bHidden` true alone (the corpse's end) and of `bHidden` false with `hp` (the respawn), bit for
    /// bit.
    ConvertNpcUpdates {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest updates to write.
        #[arg(long, default_value_t = MIN_SAMPLES_NPC_UPDATES)]
        min_samples: usize,
        /// Most updates of one kind to write (the first ones in capture order).
        #[arg(long)]
        per_kind: usize,
    },
    /// Convert the dynamic opens of the spawned NPCs (`BP_NPC_Base_C`) and the loot boxes
    /// (`DropBox_C`) of a zone capture into `udp-opens.jsonl` and the `[udp-opens]` tables of
    /// `fixtures.toml`: each actor's initial property tape bit for bit, a box owner's name replaced
    /// in place by a synthetic name of the same length.
    ConvertOpens {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest opens to write.
        #[arg(long, default_value_t = MIN_SAMPLES_OPENS)]
        min_samples: usize,
        /// Most opens of one class to write (the first ones in capture order).
        #[arg(long)]
        per_class: usize,
    },
    /// Convert the official answers to gate requests outside the destination's level range (s2c
    /// 0x27/0x15 `write_log_from_server` of the template `tcp.write_log.gate_level_text`) of a zone
    /// capture into `tcp-gate-text.jsonl` and the `[tcp-gate-text]` tables of `fixtures.toml`. The
    /// zone TCP is decrypted in memory with the nonce the capture's own nonce frames name.
    ConvertGateText {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest records to write.
        #[arg(long, default_value_t = MIN_SAMPLES_GATE_TEXT)]
        min_samples: usize,
    },
    /// Convert the chat Socket.IO payloads of the prototype's proxy records and of the development
    /// wire log into `sio-chat.jsonl` and the `[sio-chat]` tables of `fixtures.toml`.
    ConvertSioChat {
        /// Proxy record file of the prototype (`logs/pcap/chat-*.jsonl`); repeatable.
        #[arg(long)]
        records: Vec<PathBuf>,
        /// Development wire log (`logs/wire.log.<date>`); repeatable.
        #[arg(long = "wire-log")]
        wire_log: Vec<PathBuf>,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest payloads to write.
        #[arg(long, default_value_t = MIN_SAMPLES_SIO_CHAT)]
        min_samples: usize,
    },
    /// Convert the s2c experience and level RPC fields of a player's pawn (`UpdateExpClinet`,
    /// `ChangeExpClinet`, `ChangePlayerLvlClinet`, `ChangePlayerLvlMultiCast`,
    /// `ChangePlayerLevelMulticast`) of a zone capture into `udp-progression.jsonl` and the
    /// `[udp-progression]` tables of `fixtures.toml` (Phase 3 Task 27; the fields hold no identity).
    ConvertProgression {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest fields to write.
        #[arg(long, default_value_t = ro_pcap::MIN_SAMPLES_PROGRESSION)]
        min_samples: usize,
    },
    /// Convert the s2c `UpdateInventoryNativeRobItemClinet` RPC fields of a player's pawn (a stack
    /// that lost pieces) of a zone capture into `udp-rob-item.jsonl` and the `[udp-rob-item]` tables
    /// of `fixtures.toml` (Phase 4 Task 22; the fields hold no identity).
    ConvertRobItem {
        /// The pcapng capture.
        #[arg(long)]
        capture: PathBuf,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest fields to write.
        #[arg(long, default_value_t = ro_pcap::MIN_SAMPLES_ROB_ITEM)]
        min_samples: usize,
    },
    /// Convert the player helper's s2c records (`ClinetGetStatus` fields and 0x83 records) of zone
    /// captures into `player-helper.jsonl` and the `[player-helper]` tables of `fixtures.toml`
    /// (Phase 4 Task 33; the records hold no identity).
    ConvertPlayerHelper {
        /// A pcapng capture; repeat for more, in order.
        #[arg(long = "capture", required = true)]
        captures: Vec<PathBuf>,
        /// Build label, e.g. `2026-12-04`.
        #[arg(long, default_value = "2026-12-04")]
        build: String,
        /// Output directory, e.g. `tests/golden/2026-12-04/phase3/official`.
        #[arg(long)]
        out: PathBuf,
        /// Fewest records to write.
        #[arg(long, default_value_t = ro_pcap::MIN_SAMPLES_PLAYER_HELPER)]
        min_samples: usize,
    },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Convert {
            frames,
            nmt,
            build,
            out,
            udp,
            udp_data,
        } => {
            let mut options = ConvertOptions::brief(frames, nmt, build, out);
            if !udp.is_empty() {
                let data = udp_data.context("--udp needs --udp-data")?;
                options = options.with_udp(udp, data);
            }
            let summary = convert(&options).context("conversion failed")?;
            println!("tcp {}, nmt {}", summary.tcp_written, summary.nmt_written);
            println!("zlib frames re-encoded byte-exact: {}", summary.zlib_frames);
            for (key, count) in &summary.excluded {
                println!("excluded {key}: {count}");
            }
            if let Some(u) = &summary.udp {
                println!(
                    "udp sessions {}, packets {}, bunches {}, duplicate flows {}",
                    u.sessions, u.packets, u.bunches, u.duplicate_flows
                );
                for (role, count) in &u.roles {
                    println!("udp bunches {role}: {count}");
                }
            }
            for (kind, count) in &summary.counts {
                println!("sanitized {kind}: {count}");
            }
        }
        Command::ConvertHttp {
            input,
            log,
            build,
            out,
            min_samples,
        } => {
            let options = HttpConvertOptions {
                cache: input,
                logs: log,
                build,
                out,
                min_samples,
            };
            let summary = convert_http(&options).context("conversion failed")?;
            println!(
                "http {} of {} bodies",
                summary.written, summary.input_records
            );
            for (reason, count) in &summary.excluded {
                println!("excluded {reason}: {count}");
            }
            for (kind, count) in &summary.counts {
                println!("sanitized {kind}: {count}");
            }
        }
        Command::WalkZone {
            capture,
            npc_props,
            pets,
            town_npcs,
            pawn_props,
            rates,
        } => {
            let options = WalkOptions {
                npc_props,
                pets,
                town_npcs,
                pawn_props,
                rates,
            };
            print!(
                "{}",
                walk_zone_with(&capture, options).context("walk failed")?
            );
        }
        Command::WalkTcp { capture, from, to } => {
            let range = from.zip(to).map(|(from, to)| from..=to);
            print!("{}", walk_tcp(&capture, range).context("walk failed")?);
        }
        Command::ConvertCombat {
            capture,
            manifest,
            out,
            min_samples,
        } => {
            let summary = convert_combat(&CombatConvertOptions {
                capture,
                manifest,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!(
                "combat-{}: {} kills, {} records",
                summary.tag,
                summary.kills.len(),
                summary.records
            );
            for (id, count) in &summary.kills {
                println!("{id}: {count} records");
            }
            println!(
                "replaced: attacker actor ids {}, character ids {}, names {}, item serials {}, \
                 answers with alignment holes zeroed {}",
                summary.actor_ids,
                summary.character_ids,
                summary.names,
                summary.serials,
                summary.holes
            );
        }
        Command::ConvertTeleport {
            capture,
            build,
            out,
            min_samples,
        } => {
            let summary = convert_teleport(&TeleportConvertOptions {
                capture,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!("udp-teleport {} fields", summary.written);
            for (kind, count) in &summary.counts {
                println!("sanitized {kind}: {count}");
            }
        }
        Command::ConvertDeath {
            capture,
            build,
            out,
            min_samples,
        } => {
            let summary = convert_death(&DeathConvertOptions {
                captures: capture,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!(
                "udp-death {} fields, {} player names replaced",
                summary.written, summary.player_names
            );
            for (rpc, count) in &summary.per_rpc {
                println!("{rpc}: {count}");
            }
        }
        Command::ConvertLoot {
            capture,
            build,
            out,
            min_samples,
        } => {
            let summary = convert_loot(&LootConvertOptions {
                captures: capture,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!("udp-loot {} fields", summary.written);
            for (rpc, count) in &summary.per_rpc {
                println!("{rpc}: {count}");
            }
        }
        Command::ConvertNpcUpdates {
            capture,
            build,
            out,
            min_samples,
            per_kind,
        } => {
            let summary = convert_npc_updates(&NpcUpdatesConvertOptions {
                capture,
                build,
                out,
                min_samples,
                per_kind,
            })
            .context("conversion failed")?;
            for (kind, count) in &summary.written {
                println!("udp-npc-updates {kind}: {count} updates");
            }
            println!("player names scanned: {}", summary.player_names);
        }
        Command::ConvertOpens {
            capture,
            build,
            out,
            min_samples,
            per_class,
        } => {
            let summary = convert_opens(&OpensConvertOptions {
                capture,
                build,
                out,
                min_samples,
                per_class,
            })
            .context("conversion failed")?;
            for (class, count) in &summary.written {
                println!("udp-opens {class}: {count} opens");
            }
            println!(
                "owner names replaced: {}, player names scanned: {}",
                summary.owner_names, summary.player_names
            );
        }
        Command::ConvertGateText {
            capture,
            build,
            out,
            min_samples,
        } => {
            let summary = convert_gate_text(&GateTextConvertOptions {
                capture,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!(
                "tcp-gate-text {} records from {} server streams",
                summary.written, summary.streams
            );
        }
        Command::ConvertSioChat {
            records,
            wire_log,
            build,
            out,
            min_samples,
        } => {
            let summary = convert_sio_chat(&SioChatConvertOptions {
                records,
                wire_logs: wire_log,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!(
                "sio-chat {} of {} payloads",
                summary.written, summary.input_records
            );
            for (reason, count) in &summary.excluded {
                println!("excluded {reason}: {count}");
            }
            for (kind, count) in &summary.counts {
                println!("sanitized {kind}: {count}");
            }
        }
        Command::ConvertProgression {
            capture,
            build,
            out,
            min_samples,
        } => {
            let summary = ro_pcap::convert_progression(&ro_pcap::ProgressionConvertOptions {
                capture,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!("udp-progression {} fields", summary.written);
            for (rpc, count) in &summary.per_rpc {
                println!("{rpc}: {count}");
            }
        }
        Command::ConvertRobItem {
            capture,
            build,
            out,
            min_samples,
        } => {
            let summary = ro_pcap::convert_rob_item(&ro_pcap::RobItemConvertOptions {
                capture,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!("udp-rob-item {} fields", summary.written);
        }
        Command::ConvertPlayerHelper {
            captures,
            build,
            out,
            min_samples,
        } => {
            let summary = ro_pcap::convert_player_helper(&ro_pcap::PlayerHelperConvertOptions {
                captures,
                build,
                out,
                min_samples,
            })
            .context("conversion failed")?;
            println!(
                "player-helper {} records ({} status, {} start results)",
                summary.written, summary.status, summary.start_results
            );
        }
    }
    Ok(())
}
