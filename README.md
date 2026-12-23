# RaiseOnline Server

The game server for **RaiseOnline**, our online RPG. It is written in Rust and serves the Unreal Engine 5 game client: login, character selection, the world and its zones, combat, items and the economy.

> **Status:** under active development. Phases 0–3 are complete: foundation, entering the world, the shared world, and combat with items. Phase 4 (items: trade, upgrade, bags, bank, mounts) is in progress. See the [roadmap](docs/superpowers/plans/2026-12-06-roadmap.md).

## Features

- **Login and characters:** HTTPS login API, character creation, selection and deletion.
- **World:**
  - zones with channels and interest management;
  - server-side movement validation;
  - zone change by gate, town return and channel change.
- **Combat:**
  - basic attacks and magic types 1–9 and 18, with range, cooldown, cast time, cost and target checks;
  - buffs and debuffs;
  - death and revive;
  - experience and levels;
  - HP and MP regeneration with sitting.
- **NPCs and monsters:** spawns, AI with chase and leash, attack montages per monster type.
- **Items and economy:**
  - inventory, equipment, NPC shops, drops, chests, ground loot and gold;
  - one item transaction core with anti-duplication rules that tests prove.
- **Social:** chat (say, yell, global, whisper) and presence.
- **Operations:** admin API and GM commands, structured logging, and a test-driven protocol catalog that generates the wire code.

## Design principles

- **Server-authoritative:** the server never trusts the client, and decoding never panics.
- **Memory first:** game state lives in memory. The database is written only when it must be (saves and durable item transactions).
- **Catalog first:** every packet is described in `catalog/` and turned into code by `ro-codegen`. Generated code is never edited by hand.
- **Mechanics match the original game:** every value that is not observed or verified is marked as *guessed* and listed in a register.
- **Test-driven:** unit, database, golden (byte-exact), parity and full-data tests, run by one CI script.

## Repository layout

| Path | Contents |
|---|---|
| `crates/ro-server` | The server binary: configuration, wiring, boot |
| `crates/ro-game` | Game logic: world, instances, combat, items, AI |
| `crates/ro-protocol` | The wire protocol, generated from `catalog/` |
| `crates/ro-net-tcp`, `crates/ro-net-ue` | TCP and Unreal Engine (UDP) networking |
| `crates/ro-login`, `crates/ro-social`, `crates/ro-admin` | Login API, chat and presence, admin API |
| `crates/ro-content` | Game content loaded from the database |
| `crates/ro-db` | Database access and migrations |
| `crates/ro-bitstream`, `crates/ro-zlib`, `crates/ro-util`, `crates/ro-script` | Shared building blocks |
| `tools/ro-codegen` | Catalog validation and code generation |
| `tools/ro-import` | Imports game data into the content database |
| `tools/ro-uexport`, `tools/ro-pcap`, `tools/ro-ramtables` | Asset export, capture conversion, table tools |
| `catalog/` | The protocol catalog (TCP opcodes, UDP RPCs, facts) |
| `migrations/` | Database migrations (`content` and `game` schemas) |
| `config/` | `development.toml` and `production.toml` |
| `docs/` | Rules, decisions, specification, plans, data and protocol docs ([index](docs/README.md)) |

## Requirements

- Rust 1.100 (pinned in `rust-toolchain.toml`).
- PostgreSQL.
- The game data snapshot for the client build (imported with `ro-import`).

## Getting started

1. Create a `.env` file in the repository root, holding the database URL (`RO_DB_URL`) and the other secrets. It is never committed.
2. Prepare the database:

   ```sh
   cargo run -p ro-import -- import --build 2026-12-04
   cargo run -p ro-import -- copy-drops
   ```

3. Build and start the server:

   ```sh
   scripts/build.sh                 # Windows: scripts\build.bat
   scripts/start.sh development     # Windows: scripts\start.bat development
   ```

4. Run the CI locally:

   ```sh
   ./scripts/ci.sh --scope quick    # Windows: ./scripts/ci.ps1 -Scope quick
   ```

   Other scopes include `db`, `golden`, `heavy`, `codegen`, `full` and `all` (see [docs/tools/ci.md](docs/tools/ci.md)).

## Documentation

- [Code and architecture rules](docs/rules/code-and-architecture-rules.md)
- [Design specification](docs/superpowers/specs/2026-12-06-rust-server-design.md)
- [Decision log](docs/brainstorm/2026-12-06-decision-log.md)
- [Roadmap and phase plans](docs/superpowers/plans/)
- [Protocol implementation matrix](docs/protocol/implementation-matrix.md)

## Contributing

Pull requests are welcome. Please read the [code and architecture rules](docs/rules/code-and-architecture-rules.md) first. In short:
- write the test first;
- no `unwrap` in production code;
- catalog first for any packet change;
- run the CI before you open a request.

## License

[MIT](LICENSE) © RaiseOnlineWorld
