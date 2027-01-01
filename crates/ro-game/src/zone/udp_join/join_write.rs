//! The outbound join of the UDP session (the player's own actors and the level actors), the
//! replies to the client's requests, and the flush of the outgoing packets.

use super::{
    ActorKey, GS_CLASS, Open, PAWN_CLASS, PC_CLASS, PS_CLASS, Reply, SessionError, UdpSession,
    WS_CLASS, rpc_block,
};
use crate::player::{Player, rpc_out};
use crate::zone::OutboundDatagram;
use crate::zone::world_actors::ZoneNet;
use ro_net_ue::NetGuid;
use ro_net_ue::replication::{ContentObject, PlayerControllerInit, SpawnInfo};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use std::time::Instant;

impl UdpSession {
    pub(super) fn write_join(
        &mut self,
        player: &Player,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let Some(actors) = &self.actors else {
            return Ok(());
        };
        let ids = actors.ids;
        let hud = actors.hud;
        let [pc_archetype, ps_archetype, pawn_archetype, gs_archetype] = actors.archetypes;
        let yaw = f64::from(player.unit.yaw_deg);
        let spawn = |archetype: NetGuid, location: [f64; 3], rotation: [f64; 3]| {
            SpawnInfo::from_transform(
                archetype, zone.level, location, rotation, [1.0; 3], [0.0; 3],
            )
        };
        let at = |v: glam::Vec3| [f64::from(v.x), f64::from(v.y), f64::from(v.z)];
        let pc_class = PC_CLASS;
        let pawn_class = PAWN_CLASS;
        let wire = self.wire.clone();

        // PlayerController (its Pawn follows once the pawn is open).
        let pc_spawn = spawn(pc_archetype, at(player.spawn_location), [0.0, yaw, 0.0]);
        self.write_open(
            ActorKey::Controller,
            PC_CLASS,
            Open {
                init: Some(PlayerControllerInit::default()),
                ..Open::actor(ids.controller, Some(pc_spawn))
            },
            Some(udp::MmoPlayerControllerCRep::PAWN_INDEX),
            zone,
        )?;
        let login = player.login_player_controller(zone.wire_zone);
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            rpc_block(&wire, &login, &ContentObject::Actor, pc_class, ctx, w)
        })?;
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            rpc_block(
                &wire,
                &rpc_out::set_hud(hud),
                &ContentObject::Actor,
                pc_class,
                ctx,
                w,
            )
        })?;
        let net_speed = self.net_speed;
        let nfts = player.nft_list();
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            let target = ContentObject::Actor;
            rpc_block(
                &wire,
                &rpc_out::voice_handshake_complete(),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            rpc_block(
                &wire,
                &rpc_out::enable_network_voice(),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            // `ReplicateStreamingStatus` follows the voice (K385 section F, P9-345).
            rpc_block(
                &wire,
                &rpc_out::levels_streaming_status(),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            rpc_block(
                &wire,
                &rpc_out::flush_level_streaming(),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            rpc_block(
                &wire,
                &rpc_out::cap_bandwidth(net_speed),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            rpc_block(&wire, &nfts, &target, pc_class, ctx, w)
        })?;

        // PlayerState.
        let ps_spawn = spawn(ps_archetype, [0.0; 3], [0.0; 3]);
        self.write_open(
            ActorKey::State,
            PS_CLASS,
            Open::actor(ids.state, Some(ps_spawn)),
            None,
            zone,
        )?;

        // Possession.
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            rpc_block(
                &wire,
                &rpc_out::restart(ids.pawn),
                &ContentObject::Actor,
                pc_class,
                ctx,
                w,
            )
        })?;
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            let target = ContentObject::Actor;
            rpc_block(
                &wire,
                &rpc_out::set_view_target(ids.pawn),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            rpc_block(
                &wire,
                &rpc_out::reset_camera_mode(),
                &target,
                pc_class,
                ctx,
                w,
            )?;
            rpc_block(
                &wire,
                &rpc_out::restart_rotation(),
                &target,
                pc_class,
                ctx,
                w,
            )
        })?;

        // Pawn.
        let pawn_spawn = spawn(pawn_archetype, at(player.unit.position), [0.0, yaw, 0.0]);
        self.write_open(
            ActorKey::Pawn,
            PAWN_CLASS,
            Open::actor(ids.pawn, Some(pawn_spawn)),
            None,
            zone,
        )?;
        let ability = player.change_ability();
        self.write_calls(ActorKey::Pawn, false, zone, |ctx, w| {
            rpc_block(&wire, &ability, &ContentObject::Actor, pawn_class, ctx, w)
        })?;
        let loot = player.auto_loot.filter().result();
        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
            let target = ContentObject::Actor;
            rpc_block(&wire, &rpc_out::post_begin(), &target, pc_class, ctx, w)?;
            rpc_block(&wire, &loot, &target, pc_class, ctx, w)
        })?;
        self.write_update(ActorKey::Controller, zone)?;
        self.write_update(ActorKey::Pawn, zone)?;

        // The world.
        let gs_spawn = spawn(gs_archetype, [0.0; 3], [0.0; 3]);
        self.write_open(
            ActorKey::GameState,
            GS_CLASS,
            Open::actor(zone.game_state.guid, Some(gs_spawn)),
            None,
            zone,
        )?;
        // The level's placed actors interest management does not open: chat areas, WorldSettings,
        // NPCs (each in actor-name order).
        let level = zone.level_actors.actors();
        let (npcs, others): (Vec<usize>, Vec<usize>) = (0..level.len())
            .filter(|i| level.get(*i).is_some_and(|a| !a.interest_managed))
            .partition(|i| level.get(*i).is_some_and(|a| a.npc.is_some()));
        for index in others {
            self.write_level_open(index, zone)?;
        }
        if let Some(ws) = &zone.world_settings {
            self.write_open(
                ActorKey::WorldSettings,
                WS_CLASS,
                Open::actor(ws.guid, None),
                None,
                zone,
            )?;
        }
        for index in npcs {
            self.write_level_open(index, zone)?;
        }
        tracing::info!(
            character_id = self.character.0,
            link = self.link.0,
            "udp join written"
        );
        Ok(())
    }

    /// Opens the channel of the level actor at `index`, its default sub-objects after its
    /// properties: stably named and without spawn information, or, for an NPC the client takes as a
    /// spawned actor (an event NPC, or every NPC with client build 2026-12-17), with its archetype, the
    /// level, its place and its facing.
    pub(super) fn write_level_open(
        &mut self,
        index: usize,
        zone: &ZoneNet,
    ) -> Result<(), SessionError> {
        let Some(actor) = zone.level_actors.get(index) else {
            return Ok(());
        };
        let spawn = actor.spawn.as_ref().map(|spawn| {
            // An event NPC or a gathering node may have been moved since.
            let at = actor.position.unwrap_or(spawn.location);
            SpawnInfo::from_transform(
                spawn.archetype,
                zone.level,
                [f64::from(at.x), f64::from(at.y), f64::from(at.z)],
                [0.0, f64::from(spawn.yaw_deg), 0.0],
                [1.0; 3],
                [0.0; 3],
            )
        });
        let open = Open {
            sub_objects: actor.sub_objects.clone(),
            ..Open::actor(actor.guid, spawn)
        };
        self.write_open(ActorKey::Level(index), actor.class, open, None, zone)
    }

    pub(super) fn write_reply(
        &mut self,
        reply: Reply,
        player: &Player,
        zone: &ZoneNet,
        now: Instant,
        unix_millis: i64,
    ) -> Result<(), SessionError> {
        let Some((ids, social)) = self.actors.as_ref().map(|a| (a.ids, a.social)) else {
            return Ok(());
        };
        let pc_class = PC_CLASS;
        let ps_class = PS_CLASS;
        let pawn_class = PAWN_CLASS;
        let target = ContentObject::Actor;
        let wire = self.wire.clone();
        match reply {
            Reply::RetryRestart => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                rpc_block(
                    &wire,
                    &rpc_out::retry_restart(ids.pawn),
                    &target,
                    pc_class,
                    ctx,
                    w,
                )
            }),
            Reply::ViewTarget => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                rpc_block(
                    &wire,
                    &rpc_out::set_view_target(ids.pawn),
                    &target,
                    pc_class,
                    ctx,
                    w,
                )
            }),
            Reply::ZoneEntryMessage => {
                let Some(social) = social else {
                    return Ok(());
                };
                let message =
                    player.zone_entry_message(&zone.zone_name, zone.wire_zone, zone.channel);
                let social = ContentObject::StablyNamed(social);
                self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                    rpc_block(
                        &wire,
                        &message,
                        &social,
                        &udp::SOCIAL_SYSTEM_COMPONENT_C,
                        ctx,
                        w,
                    )
                })
            }
            Reply::Captcha(kind) => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                use ro_protocol::enums::ECaptchaType as Kind;
                match kind {
                    // The window at the anvil and the one of the random check have records of their own.
                    Kind::UpgradeCount => rpc_block(
                        &wire,
                        &rpc_out::upgrade_captcha(),
                        &target,
                        pc_class,
                        ctx,
                        w,
                    ),
                    Kind::KeyPressDetection => {
                        rpc_block(&wire, &rpc_out::random_captcha(), &target, pc_class, ctx, w)
                    }
                    _ => rpc_block(
                        &wire,
                        &rpc_out::force_captcha(kind),
                        &target,
                        pc_class,
                        ctx,
                        w,
                    ),
                }
            }),
            Reply::Ping => self.write_social_call(&rpc_out::ping(), zone),
            Reply::ServerTimes => match rpc_out::server_times(unix_millis, player.server_zone) {
                Ok(times) => self.write_social_call(&times, zone),
                Err(error) => {
                    tracing::error!(%error, "server times not sent");
                    Ok(())
                }
            },
            Reply::NftMintRefused => self.write_social_call(&rpc_out::nft_mint_refused(), zone),
            Reply::DebugCall(call) => self.write_debug_call(call, zone),
            Reply::MacroReport { reporter, by_gm } => self.write_controller_call(
                &ro_protocol::rpcs::mmo_player_controller_c::ClientReceiveMacroReportingParams {
                    reporter_id: Some(reporter),
                    is_gm_reporter: by_gm,
                },
                zone,
            ),
            Reply::RandomCheck => self.write_pawn_call(
                &ro_protocol::rpcs::modular_player_character_c::ClientRandomMacroCaptchaParams {},
                zone,
            ),
            Reply::ZBlock => self.write_pawn_call(
                &ro_protocol::rpcs::modular_player_character_c::ClientZblockParams {},
                zone,
            ),
            Reply::ReloadMagic => self.write_social_call(
                &ro_protocol::rpcs::social_system_component_c::ReloadMagicClinetParams {},
                zone,
            ),
            Reply::Spy(gmid) => self.write_pawn_call(
                &ro_protocol::rpcs::modular_player_character_c::ClientSpyModParams {
                    gmid: Some(gmid),
                },
                zone,
            ),
            Reply::QuitGame => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                rpc_block(&wire, &rpc_out::quit_game(), &target, pc_class, ctx, w)
            }),
            Reply::LoadPlayer => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                rpc_block(&wire, &rpc_out::load_player(), &target, pc_class, ctx, w)
            }),
            Reply::ZoneName => {
                let name = player.zone_name(
                    zone.wire_zone,
                    &zone.zone_name,
                    zone.channel,
                    zone.is_event_zone,
                );
                self.write_calls(ActorKey::State, true, zone, |ctx, w| {
                    rpc_block(&wire, &name, &target, ps_class, ctx, w)
                })
            }
            Reply::Flush => {
                self.flush(now);
                Ok(())
            }
            Reply::ServerTime => match rpc_out::update_server_time(unix_millis) {
                Ok(time) => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                    rpc_block(&wire, &time, &target, pc_class, ctx, w)
                }),
                Err(error) => {
                    tracing::error!(%error, "server time not sent");
                    Ok(())
                }
            },
            Reply::EventStatusMap => {
                let map = crate::event::notice::status_map(&zone.event_status, zone.zone, now);
                self.write_calls(ActorKey::State, true, zone, |ctx, w| {
                    rpc_block(&wire, &map, &target, ps_class, ctx, w)
                })?;
                // With the events, the status of Sevenfold, which a player that entered late has not heard (K390 (3)).
                if let Some(view) = &zone.sevenfold {
                    let status = view
                        .status
                        .to_rpc(&view.owner_clan_name, player.server_zone);
                    self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                        rpc_block(&wire, &status, &target, pc_class, ctx, w)
                    })?;
                }
                // And the castle war's (K390 (3)).
                match &zone.castle_war {
                    Some(view) => {
                        let status = view
                            .status
                            .to_rpc(&view.owner_clan_name, player.server_zone);
                        self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                            rpc_block(&wire, &status, &target, pc_class, ctx, w)
                        })
                    }
                    None => Ok(()),
                }
            }
            Reply::QuestState => {
                let (quests, animals, craft, skills) = player.quest_state(&zone.quest_assets);
                self.write_calls(ActorKey::Pawn, true, zone, |ctx, w| {
                    rpc_block(&wire, &quests, &target, pawn_class, ctx, w)?;
                    rpc_block(&wire, &animals, &target, pawn_class, ctx, w)?;
                    rpc_block(&wire, &craft, &target, pawn_class, ctx, w)?;
                    rpc_block(&wire, &skills, &target, pawn_class, ctx, w)
                })
            }
            Reply::ExternalBonus => {
                let bonus = player.external_bonus_info();
                self.write_calls(ActorKey::Pawn, false, zone, |ctx, w| {
                    rpc_block(&wire, &bonus, &target, pawn_class, ctx, w)
                })
            }
            Reply::GmMode(subject, mode) => {
                let call = pawn::MulticatNewGmModeParams {
                    new_gm_mode: Some(mode),
                };
                let key = subject.map_or(ActorKey::Pawn, ActorKey::Remote);
                self.write_calls(key, false, zone, |ctx, w| {
                    rpc_block(&wire, &call, &target, pawn_class, ctx, w)
                })
            }
            Reply::InitNpc(index) => match zone.level_actors.init_npc(index) {
                Some(init) => self.write_calls(ActorKey::Controller, true, zone, |ctx, w| {
                    rpc_block(&wire, &init, &target, pc_class, ctx, w)
                }),
                None => Ok(()),
            },
        }
    }

    /// Polls the connection, hands its datagrams to the endpoint and books its reports.
    pub(super) fn flush(&mut self, now: Instant) {
        let datagrams = self.conn.poll_transmit(now);
        for bytes in datagrams {
            // A full queue drops the datagram: the client reports the packet lost and the
            // reliable bunches in it are resent (spec 10).
            let _ = self.out.try_push(OutboundDatagram::Send {
                link: self.link,
                bytes,
            });
        }
        let commits = self.conn.export_commits().to_vec();
        for commit in commits {
            if let Some(exported) = self
                .sent
                .get(&commit.bunch)
                .and_then(|r| r.exports.get(commit.section))
            {
                self.package_map.commit(commit.packet, exported);
            }
        }
        let sent = self.conn.bunches_sent().to_vec();
        for bunch in sent {
            let key = self.sent.get_mut(&bunch.bunch).and_then(|r| r.props.take());
            if let Some(channel) = key.and_then(|k| self.channels.get_mut(&k))
                && let Some(at) = channel
                    .queued
                    .iter()
                    .position(|(id, ..)| *id == bunch.bunch)
            {
                let (_, mask, snapshot) = channel.queued.remove(at);
                channel.shadow.sent(bunch.packets, &mask, &snapshot);
            }
        }
        let dropped = self.conn.bunches_dropped().to_vec();
        for id in dropped {
            if let Some(record) = self.sent.remove(&id)
                && let Some(channel) = record.props.and_then(|k| self.channels.get_mut(&k))
            {
                channel.queued.retain(|(queued, ..)| *queued != id);
            }
        }
    }
}
