# `ops/`: files for the server machine

Copied into every release by `scripts/release.sh`. What to do with each: `docs/tools/deployment.md`.

| Folder | Goes to |
|---|---|
| `systemd/` | `/etc/systemd/system/` |
| `sysctl/` | `/etc/sysctl.d/` |
| `postgresql/` | `/etc/postgresql/19/main/conf.d/` |
| `journald/` | `/etc/systemd/journald.conf.d/` |
| `expected-changes/` | stays in the release: approved changes of what players own |
| `monitoring/` | everything goes on the game machine (K275 (2)); `docs/tools/monitoring.md` says where each file goes |
| `etc/` | examples for `/etc/rizeonline/`; no file here holds a secret |

The firewall has no file here: `scripts/ops/firewall.sh` writes it from the game-server rows.
