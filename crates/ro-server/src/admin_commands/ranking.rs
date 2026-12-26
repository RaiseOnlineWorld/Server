//! The ranking commands of the admin API (Phase 7 Tasks 25 and 26): on the same loopback listener and with the
//! same audit line as the GM commands. They speak to the ranking service ([`RankingHandle`]).
//!
//! | Route | Arguments | What it does |
//! |---|---|---|
//! | `POST /cmd/ranking_show` | | the open season with its end, and who holds the titles of the kings |
//! | `POST /cmd/ranking_end_season` | `yes` | ends the season for the whole server: its places are kept, every player's points of the month start at 0. It cannot be undone |
//! | `POST /cmd/king_title_give` | `<title 1-16> <character id>` | gives a title in the king's place; 1 is the king's own |
//! | `POST /cmd/king_title_take` | `<title 1-16> <nation 1 or 2>` | takes a title (1 Lunaskar, 2 Protean) |
//! | `POST /cmd/king_election_start` | `<nation 1 or 2>` | opens the first election of a nation (Task 36): its nominations begin now; every later one follows by itself |

use std::sync::Arc;

use futures::future::BoxFuture;
use ro_admin::{AdminError, CommandRegistry};
use ro_content::{KingTitleId, Nation};
use ro_game::world::ranking::service::{RankingError, RankingHandle, RankingOverview};
use ro_util::CharacterId;
use serde_json::{Value, json};

use super::AuditLine;

/// The routes.
pub const RANKING_ROUTES: [&str; 5] = [
    "ranking_show",
    "ranking_end_season",
    "king_title_give",
    "king_title_take",
    "king_election_start",
];

/// Registers [`RANKING_ROUTES`]. Called only where the GM commands are registered: a loopback admin API.
///
/// # Errors
/// A name that is already registered.
pub fn register_ranking_commands(
    registry: &mut CommandRegistry,
    rankings: &RankingHandle,
) -> Result<(), AdminError> {
    for name in RANKING_ROUTES {
        let rankings = rankings.clone();
        registry.register(
            name,
            Arc::new(move |args| {
                let rankings = rankings.clone();
                Box::pin(async move {
                    let audit = AuditLine::new(name, &args);
                    let outcome = carry_out(name, &args, &rankings).await;
                    audit.write(&outcome);
                    outcome
                })
            }),
        )?;
    }
    Ok(())
}

fn title_of(text: &str) -> Result<KingTitleId, String> {
    text.parse()
        .ok()
        .and_then(KingTitleId::new)
        .ok_or_else(|| format!("`{text}` is no title: 1 to {}", KingTitleId::COUNT))
}

fn nation_of(text: &str) -> Result<Nation, String> {
    match text {
        "1" => Ok(Nation::Karus),
        "2" => Ok(Nation::Elmorad),
        _ => Err(format!("`{text}` is no nation: 1 or 2")),
    }
}

fn carry_out<'a>(
    name: &'static str,
    args: &'a [String],
    rankings: &'a RankingHandle,
) -> BoxFuture<'a, Result<Value, String>> {
    let text = |error: RankingError| error.to_string();
    Box::pin(async move {
        match (name, args) {
            ("ranking_show", []) => rankings
                .overview()
                .await
                .map(|overview| overview_json(&overview))
                .map_err(text),
            ("ranking_show", _) => Err("usage: ranking_show".to_owned()),
            ("ranking_end_season", [sure]) if sure == "yes" => rankings
                .close_season()
                .await
                .map(|season| json!({ "season": season }))
                .map_err(text),
            ("ranking_end_season", _) => Err(
                "usage: ranking_end_season yes (the points of the month of every player start again)"
                    .to_owned(),
            ),
            ("king_title_give", [title, character]) => {
                let title = title_of(title)?;
                let character = character
                    .parse()
                    .map(CharacterId)
                    .map_err(|_| format!("`{character}` is no character id"))?;
                rankings
                    .give_title(title, character)
                    .await
                    .map(|()| json!({ "accepted": true }))
                    .map_err(text)
            }
            ("king_title_give", _) => {
                Err("usage: king_title_give <title 1-16> <character id>".to_owned())
            }
            ("king_title_take", [title, nation]) => {
                let (title, nation) = (title_of(title)?, nation_of(nation)?);
                rankings
                    .take_title(title, nation)
                    .await
                    .map(|holder| json!({ "character_id": holder.0 }))
                    .map_err(text)
            }
            ("king_election_start", [nation]) => rankings
                .start_election(nation_of(nation)?)
                .await
                .map(|started| json!({ "started": started }))
                .map_err(text),
            ("king_election_start", _) => {
                Err("usage: king_election_start <nation 1 or 2>".to_owned())
            }
            _ => Err("usage: king_title_take <title 1-16> <nation 1 or 2>".to_owned()),
        }
    })
}

fn overview_json(overview: &RankingOverview) -> Value {
    let titles: Vec<Value> = overview
        .titles
        .iter()
        .map(|(nation, title, holder)| {
            json!({
                "nation": u8::from(*nation),
                "title": title.get(),
                "character_id": holder.0,
            })
        })
        .collect();
    json!({
        "season": overview.season,
        "ends_at": overview.ends_at.map(|at| at.to_string()),
        "titles": titles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn refused(name: &'static str, args: &[&str]) -> String {
        // Nobody reads the commands: whatever passes the arguments is answered with `Gone`.
        let (rankings, inbox) = RankingHandle::channel();
        drop(inbox);
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        carry_out(name, &args, &rankings).await.unwrap_err()
    }

    #[tokio::test]
    async fn wrong_arguments_never_reach_the_service() {
        let gone = RankingError::Gone.to_string();
        for (name, args) in [
            ("ranking_show", vec!["x"]),
            ("ranking_end_season", vec![]),
            ("ranking_end_season", vec!["no"]),
            ("king_title_give", vec!["17", "5"]),
            ("king_title_give", vec!["2", "Hero"]),
            ("king_title_take", vec!["2", "3"]),
            ("king_title_take", vec!["0", "1"]),
            ("king_election_start", vec!["3"]),
            ("king_election_start", vec![]),
        ] {
            let text = refused(name, &args).await;
            assert_ne!(text, gone, "{name} {args:?}");
        }
        for (name, args) in [
            ("ranking_show", vec![]),
            ("ranking_end_season", vec!["yes"]),
            ("king_title_give", vec!["2", "5"]),
            ("king_title_take", vec!["16", "2"]),
            ("king_election_start", vec!["1"]),
        ] {
            assert_eq!(refused(name, &args).await, gone, "{name} {args:?}");
        }
    }
}
