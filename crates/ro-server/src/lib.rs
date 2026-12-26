//! The RiseOnline server: configuration, logging, the boot flow, the wiring of the game crates
//! (R-ARCH-5: the only crate that depends on all of them) and the one shutdown path.

pub mod admin_commands;
pub mod boot;
pub mod bosses;
pub mod chat_directory;
pub mod clan_yard;
pub mod clans;
pub mod companions;
pub mod config;
pub mod dev_commands;
pub mod env;
pub mod event_scripts;
pub mod game_server_admin;
pub mod games;
pub mod kings;
pub mod logging;
pub mod marketplace;
pub mod moderation;
pub mod monitor;
pub mod network;
pub mod quest_scripts;
pub mod rooms;
pub mod shutdown;
pub mod social_services;
pub mod tasks;
#[cfg(test)]
mod test_lines;
pub mod web_shop;
pub mod wiring;
