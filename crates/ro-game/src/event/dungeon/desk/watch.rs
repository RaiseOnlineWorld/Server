//! What happens to an open dungeon from outside: players come and go, parties change, its time is up
//! ([`crate::event::dungeon::group`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use ro_db::EndReason;

use super::{Desk, Done};
use crate::event::dungeon::group::{GroupChange, HOME_NOTICE, WatchAction};
use crate::event::dungeon::wire::DungeonLine;
use crate::world::{Presence, PresenceUpdate, RoomKey};

impl Desk {
    pub(super) async fn presence(&mut self, update: PresenceUpdate) {
        let who = update.character;
        // A logout, and every change of the zone or the channel, begins with this.
        if matches!(update.presence, Presence::Offline) {
            self.leave_pool(who).await;
            return;
        }
        let Presence::Online { zone_number, .. } = update.presence else {
            return;
        };
        let now = self.now();
        let mut asked = Vec::new();
        for (key, open) in &mut self.rooms {
            if key.zone == zone_number && !open.is_over {
                let action = open.watch.came_back(who, now);
                asked.extend(action.map(|action| (*key, action)));
            }
        }
        for (key, action) in asked {
            self.act(key, vec![action]).await;
        }
    }

    pub(super) async fn group_changed(&mut self, change: &GroupChange) {
        // A party that changes is not the one its leader registered.
        if let GroupChange::Left { who, .. } | GroupChange::Lost { who, .. } = change {
            self.leave_pool(*who).await;
        }
        let now = self.now();
        let group = change.group();
        let mut due = Vec::new();
        for (key, open) in &mut self.rooms {
            if open.group == Some(group) && !open.is_over {
                due.push((*key, open.watch.changed(change, now)));
            }
        }
        for (key, actions) in due {
            self.act(key, actions).await;
        }
    }

    pub(super) async fn act(&mut self, key: RoomKey, actions: Vec<WatchAction>) {
        let Some((run, group)) = self.rooms.get(&key).map(|open| (open.room.run, open.group))
        else {
            return;
        };
        for action in actions {
            match action {
                WatchAction::Warn(who) => {
                    self.line(who, DungeonLine::GoesHome(HOME_NOTICE.as_secs()))
                        .await;
                }
                WatchAction::SendHome(who) => {
                    // Only out of this room: it may be somewhere else by now.
                    if let Err(refusal) = self.door.world.leave_this_room(run, who).await {
                        tracing::info!(character_id = who.0, %refusal, "nobody to send home from the dungeon");
                    }
                }
                WatchAction::Invite(who) => {
                    let door = Arc::clone(&self.door);
                    let done = self.done.clone();
                    tokio::spawn(async move {
                        let is_asked = match group {
                            Some(group) => door.groups.invite(group, who).await,
                            None => false,
                        };
                        if !is_asked {
                            let _ = done.send(Done::NotAsked { room: key, who }).await;
                        }
                    });
                }
            }
        }
    }

    pub(super) async fn tick(&mut self) {
        if self.rooms.is_empty() {
            return;
        }
        let now = self.now();
        let ended: Vec<RoomKey> = self
            .rooms
            .iter()
            .filter(|(_, open)| !open.is_over && open.ends_at.is_some_and(|at| at <= now))
            .map(|(key, _)| *key)
            .collect();
        for key in ended {
            // Its time is up: nobody won (`guessed`: the official answer to a run that is not finished).
            self.close(key, EndReason::Completed);
        }
        let mut due = Vec::new();
        for (key, open) in &mut self.rooms {
            if !open.is_over {
                due.push((*key, open.watch.due(now)));
            }
        }
        for (key, actions) in due {
            self.act(key, actions).await;
        }
        // A room that nobody is in, or that broke down, ends without the desk.
        if let Ok(views) = self.door.world.rooms().await {
            let open: BTreeSet<RoomKey> = views.iter().map(|view| view.key).collect();
            self.rooms
                .retain(|key, room| room.is_over || open.contains(key));
        }
    }
}
