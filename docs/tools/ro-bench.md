# ro-bench: load inside the process and the tick profile

Phase 8 Task 8. `tools/ro-bench` runs the real `Instance` of `ro-game` with hundreds of simulated
players in one process, times every tick and every part of it, counts what leaves per kind of message,
and writes a report a later run is compared with. It is a measuring tool, not a client: it opens no
socket, performs no login over a network and cannot reach any server.

Measure with a release build on a machine that does nothing else. Never beside the test queue.

```text
cargo build --release -p ro-bench
target/release/ro-bench run --scenario combat --players 500 --label <commit> --out combat.json
target/release/ro-bench growth --scenario combat --players 125,250,500 --out-dir growth
target/release/ro-bench compare before.json after.json
RO_TEST_DB_URL=... target/release/ro-bench run --scenario save_storm --players 5000 --out saves.json
```

| Option | Default | Meaning |
|---|---|---|
| `--players` | 500 | players per zone; characters for `save_storm` |
| `--ticks` | 900 | ticks to measure (30 are one second of game time) |
| `--instances` | 1 | copies of the scenario's zones in the process, ticked one after the other |
| `--moves-per-s` | 5 | movement states a walking player sends; **guessed**, see below |
| `--seed` | 1 | equal seeds and parameters give equal bytes for every player |
| `--time-limit-s` | 300 | the measurement of a run stops there; the report then says so and is not compared |
| `--json`, `--out` | | the report as JSON on the console, into a file |

## How a player enters and lives

1. An account and a character in memory, World's session, selection and admission: the calls the login
   service makes.
2. `InstanceInput::PlayerJoin` with a real `TcpSender` of the configured length. The tool holds the
   other end of the queue (`TcpSender::unattached`).
3. `InstanceInput::UdpAttach` with a `UeConnection` whose control channel is open, as the endpoint hands
   it over; then `NMT_Join`, the acknowledged possession, `AuthorizeEnterGame` and the three requests of
   the own character.
4. After every tick the tool empties both queues, reads every packet and acknowledges it before the next
   tick. It asks for the record of every actor that comes into view.
5. It walks a circle, swings, casts and loots as its scenario says. The players are out of step.

`Instance::add_player` is not used: a player added that way has no connection, so visibility,
replication and encoding would cost nothing for it.

## Scenarios

| Name | Zones | What happens |
|---|---|---|
| `idle` | field | everybody stands 60 m apart; no monsters |
| `spread` | field | 60 m apart, 4 monsters each (2,000 with 500 players); walking, swinging, casting, looting |
| `crowd` | town | a disc of 80 m radius, 47 placed NPCs; every second player walks |
| `combat` | war | two nations in pairs within 80 m; everybody walks, swings every 2 s, casts every 1.5 s and an area skill every 5 s |
| `join_storm` | town | as `crowd`, but everybody enters during the first 10 s of the measurement |
| `mixed` | town, field, war | the three at once, each an instance of its own with `--players` players |
| `save_storm` | – | no instance: the final saves of so many characters through the real persistence writer into a leased test database |

All content is made up in memory (`src/content.rs`): one level, one monster, three skills. No value of
it may be used as game content. Each of the two classes has its own copy of the three skills, a free
skill of its class's page: a player casts only the open skills of its own class and nation (K221), so a
skill without a class would be refused and a war would hurt nobody. A class skill deals the server's
magic damage, not its row's amount: an unarmed warrior's strong bolt takes 50 HP whatever the row says,
so a monster has 90 HP and two bolts kill it (a monster of 1,000 never died, and the field gave no loot).

## The report

Per zone: the tick (p50, p99, longest, ticks over 33.3 ms), the same per part, the number and mean time
of each kind of request, messages, bytes and encoding time per kind of TCP message, bunches and bits per
kind of UDP bunch, the fullest the queues got, and what happened (players seen, hurt, dead, item
transactions, stalls). Read `happened` first: dead or refused players make a tick cheap.

The parts are marked by the instance itself (`ro_game::instance::TickPart`). `apply` is everything
between compute and persist: the effects, the appear sinks and the projections. A UDP datagram is only
sorted in `compute.requests`; it is decoded and answered in `apply`.

`growth` prints the exponent `e` of `time ~ players^e` between two numbers of players: 1 is a cost per
player, 2 a cost per pair of players. Because at most 128 subjects are visible to one player, a cost per
pair flattens out above that number in a crowd; compare small steps too.

`compare` lists the differences and judges none. Run the same build twice first: what those two runs
differ by is noise. It refuses reports of other parameters, machines or builds, and says when the output
is not the same byte for byte, which an optimisation must not change.

With the feature `heap` (`--features heap`) the program counts the heap blocks of a tick and writes
`dhat-heap.json` with the places they come from. It is many times slower: use `--ticks 30` and few
players, and read no time from such a run.

With the feature `tracy` (`cargo run -p ro-bench --release --features tracy -- run --scenario crowd
...`) every tick is a span `tick` with one span per phase inside it (`input`, `compute`, `apply`,
`after_apply`, `project`, `persist`, `replicate`; the feature `tick-spans` of `ro-game`), sent to a
running Tracy profiler (<https://github.com/wolfpld/tracy>, the version that `tracing-tracy` 0.11 names).
Start Tracy, connect, then start the run. The spans cost time themselves, so a run with the feature is a
picture of where the time goes, not a measurement of L1: the numbers of the report come from a run
without it. No release build turns either feature on (spec §16); building the feature needs a C++
compiler (the Tracy client is C++).

## What a number proves, and what not

| Number | Proves | Does not prove |
|---|---|---|
| tick p99 (L1) | what one instance costs on this machine with one busy core | the tick under other instances, the network tasks, the database and a second runtime on the same cores |
| a part, a request | where to look first | that an improvement there shows in the whole |
| encoding time | the cost of building and compressing the messages, which the network tasks pay | the cipher, the socket and the kernel |
| bytes per player (L13) | what the instance hands out | headers of IP, UDP and TCP; resends |
| UDP queue peak | how much one instance puts into the endpoint's queue in one tick; production's holds 4,096 for all instances of the endpoint | that datagrams are dropped: the socket task empties the queue meanwhile |
| memory per player (L4) | an upper bound: the simulated client's half is in it | the memory of the sockets, the login and the side services |
| time per save (L8) | what one save holds the writer, on this disk and with these made-up characters | the same with write-ahead log archiving, or on another machine |

Left out entirely: sockets, the handshake, the cipher and TLS, the login API, chat, clan and market
services, latency and loss (every packet is acknowledged one tick later, so no send window ever fills),
the database behind an exchange (it commits at once), Lua, and the real content with its own spawns and
skills. The network run of Task 30 and Task 31 measures those.

**Guessed** (nobody has counted them): 5 movement states per second, half of a town walking, 200 ms
between two steps at a loot box, a ping every 5 s, and the size of a played character in `save_storm`
(32 items, 14 worn pieces, 20 skills on the bars, 8 buffs). The client's real peak rate comes from Task 4.

## Machine

A run needs one core and stays far below the 16 GB of the development machine; the exact numbers are
recorded with the first run in `docs/phase-8/performance.md`. Every zone fills with 10 players per tick,
waits until everybody sees its surroundings (a field also for its monsters, 15 s of game time), and
warms up for 60 ticks before the measurement.
