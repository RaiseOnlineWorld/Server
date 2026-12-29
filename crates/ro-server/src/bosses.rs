//! The clan boss between the clan sockets of `ro-social`, the owner of the clans and the dungeon desk (Phase 7 Task
//! 11c). Who may open and who belongs to the clan is read here, from the clans' owner, at every request.

use std::collections::BTreeSet;
use std::sync::Arc;

use futures::future::BoxFuture;
use ro_db::clan::ClanState;
use ro_game::event::dungeon::desk::boss_difficulty;
use ro_game::event::dungeon::port::{
    ClanRoomState, ClanRooms, ClanStep, DungeonDesk, DungeonInput, DungeonNotice, DungeonRequest,
};
use ro_game::event::dungeon::wire::DungeonLine;
use ro_game::instance::InstanceInput;
use ro_game::social::clan::{ClanNews, NewsKind};
use ro_game::social::{ClanAnswer, ClanCommand, ClanHandle};
use ro_game::world::WorldHandle;
use ro_social::{BossAsk, BossDesk, BossRoom, ClanSockets};
use ro_util::{CharacterId, ClanId};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, watch};

use crate::logging::subsystem;

/// The desk.
#[derive(Debug, Clone)]
pub struct ClanBosses {
    /// The clans' owner.
    pub clans: ClanHandle,
    /// World.
    pub world: WorldHandle,
    /// The dungeon desk.
    pub desk: DungeonDesk,
    /// The rooms it has open for clans.
    pub rooms: watch::Receiver<ClanRooms>,
    /// The action points a clan needs for the boss of the highest level: the mechanic setting
    /// `ClanBossTopLevelActionPoints` (`guessed`, K386).
    pub top_level_points: i64,
}

const fn shown(state: Option<ClanRoomState>) -> BossRoom {
    match state {
        None => BossRoom::None,
        Some(ClanRoomState::Starting) => BossRoom::Starting,
        Some(ClanRoomState::Open) => BossRoom::Open,
    }
}

impl ClanBosses {
    async fn clan(&self, by: CharacterId, command: ClanCommand) -> Option<Arc<ClanState>> {
        match self.clans.ask(by, command).await {
            Ok(ClanAnswer::Clan(clan)) => clan,
            _ => None,
        }
    }

    async fn line(&self, character: CharacterId, line: DungeonLine) {
        if let Ok(Some(instance)) = self.world.instance_of(character).await {
            let notice = DungeonNotice::Line(line);
            let _ = instance.try_submit(InstanceInput::Dungeon(Box::new(DungeonInput::Tell {
                character,
                notice,
            })));
        }
    }

    async fn carry_out(&self, by: CharacterId, ask: BossAsk) {
        let Some(clan) = self.clan(by, ClanCommand::Own).await else {
            self.line(by, DungeonLine::NoClanRoom).await;
            return;
        };
        let step = match ask {
            BossAsk::Join => ClanStep::Join,
            BossAsk::Open if clan.clan.leader != by => {
                self.line(by, DungeonLine::NotClanLeader).await;
                return;
            }
            BossAsk::Open => {
                let players = self.world.players().await.unwrap_or_default();
                let plays = |who: CharacterId| players.iter().any(|p| p.character == who);
                let online = clan.members.iter().filter(|m| plays(m.character)).count();
                ClanStep::Open {
                    difficulty: boss_difficulty(
                        clan.clan.grade,
                        clan.clan.balances.action_points,
                        self.top_level_points,
                    ),
                    online: u32::try_from(online).unwrap_or(u32::MAX),
                }
            }
        };
        let clan = clan.clan.id.0;
        if self
            .desk
            .send(DungeonRequest::Clan { by, clan, step })
            .await
            .is_err()
        {
            tracing::debug!(target: subsystem::SOCIAL, "no dungeon desk: clan request dropped");
        }
        // Whoever was removed between the look and the request has had its news already: the desk knew nothing then.
        let now = self.clans.ask(by, ClanCommand::Own).await;
        if let Ok(ClanAnswer::Clan(own)) = now
            && own.is_none_or(|own| own.clan.id.0 != clan)
        {
            let step = ClanStep::Left;
            let _ = self
                .desk
                .send(DungeonRequest::Clan { by, clan, step })
                .await;
        }
    }

    /// Shows the members of a clan its room whenever that changes, and tells the desk who is no member any more. Ends
    /// with the desk.
    pub async fn follow(self, sockets: ClanSockets, mut news: broadcast::Receiver<ClanNews>) {
        let mut rooms = self.rooms.clone();
        let mut known = ClanRooms::new();
        loop {
            tokio::select! {
                changed = rooms.changed() => {
                    if changed.is_err() {
                        break;
                    }
                    let now = rooms.borrow_and_update().clone();
                    let clans: BTreeSet<&i32> = known.keys().chain(now.keys()).collect();
                    for clan in clans {
                        if known.get(clan) != now.get(clan) {
                            self.show(&sockets, *clan, shown(now.get(clan).copied())).await;
                        }
                    }
                    known = now;
                }
                heard = news.recv() => match heard {
                    Ok(ClanNews { to, kind: NewsKind::Kicked(clan) | NewsKind::Left(clan) }) => {
                        let (clan, step) = (clan.clan.id.0, ClanStep::Left);
                        let _ = self.desk.send(DungeonRequest::Clan { by: to, clan, step }).await;
                    }
                    Ok(_) => {}
                    Err(RecvError::Lagged(lost)) => {
                        tracing::warn!(target: subsystem::SOCIAL, lost, "clan news lost; the members of the open rooms are compared");
                        self.compare().await;
                    }
                    Err(RecvError::Closed) => break,
                },
            }
        }
    }

    /// The desk hears again who belongs to each clan with a room.
    async fn compare(&self) {
        let open: Vec<i32> = self.rooms.borrow().keys().copied().collect();
        for clan in open {
            let look = ClanCommand::Look(ClanId(clan));
            // No answer is no word about the members; a clan that is gone has none.
            let Ok(ClanAnswer::Clan(state)) = self.clans.ask(CharacterId(0), look).await else {
                continue;
            };
            let members = state.map_or_else(Vec::new, |state| {
                state
                    .members
                    .iter()
                    .map(|member| member.character)
                    .collect()
            });
            let (by, step) = (CharacterId(0), ClanStep::Members(members));
            let _ = self
                .desk
                .send(DungeonRequest::Clan { by, clan, step })
                .await;
        }
    }

    async fn show(&self, sockets: &ClanSockets, clan: i32, room: BossRoom) {
        // The owner does not look at who asks.
        let look = ClanCommand::Look(ClanId(clan));
        let Some(clan) = self.clan(CharacterId(0), look).await else {
            return;
        };
        for member in &clan.members {
            sockets.boss_room(member.character.0, room);
        }
    }
}

impl BossDesk for ClanBosses {
    fn room(&self, character: i64) -> BoxFuture<'static, BossRoom> {
        let desk = self.clone();
        Box::pin(async move {
            let clan = desk.clan(CharacterId(character), ClanCommand::Own).await;
            let state = clan.and_then(|clan| desk.rooms.borrow().get(&clan.clan.id.0).copied());
            shown(state)
        })
    }

    fn ask(&self, by: i64, ask: BossAsk) -> BoxFuture<'static, ()> {
        let desk = self.clone();
        Box::pin(async move { desk.carry_out(CharacterId(by), ask).await })
    }
}
