# 01 — Network Layer and Async Runtime Technology Research

> Date: 2026-12-06 · Scope: Rust rewrite of the UE5.8 MMORPG server emulator (single process, modular, target 3,000–5,000 CCU)
> **Platform decision (from the coordinator):** Production OS = **Linux**. The development environment stays Windows 11. The code must build and run on both OSes. Linux-specific optimizations (io_uring, `recvmmsg`/`sendmmsg`, `SO_REUSEPORT`) may be used in production builds, as long as there is a fallback path that works on Windows.
> Method: Versions, dates and download counts were pulled **from the crates.io API on 2026-12-06**. Stars, open issues/PRs and last-commit information were taken from the GitHub API. Technical claims were verified against source code (quinn-udp, mio) and official documentation. The "Downloads (90d)" column is the `recent_downloads` value on crates.io (last 90 days).

## 0. Executive Summary

| # | Category | Recommendation | Short rationale |
|---|---|---|---|
| 1 | Async runtime | **tokio 1.53.x LTS** (multi-thread, work-stealing) | axum, socketioxide, quinn-udp and rustls all run on tokio. First-class support on both Windows and Linux. Since map instance loads will be uneven, work-stealing is the right model. |
| 2 | UDP I/O | One `DatagramIo` trait, two backends: **tokio `UdpSocket` + `socket2` as the Windows/dev fallback**, **`recvmmsg` (quinn-udp or hand-written) + hand-written `sendmmsg` for Linux production** (+ optional `SO_REUSEPORT`). | Since production is Linux, batching is now planned work (syscall count drops 10–30x). The Windows path is only for correctness and development. |
| 3 | TCP framing | **tokio-util 0.7.20 `Decoder`/`Encoder`**, with hand-written STX/ETX + XOR logic inside | The codec skeleton comes ready-made. XOR state naturally lives in the codec struct. |
| 4 | TLS | **rustls 0.23.x + aws-lc-rs** (default). Builds without problems on Linux production. On the Windows dev machine the `prebuilt-nasm` feature can be enabled to avoid installing NASM. | Pure-Rust protocol layer, OS-independent behavior. native-tls uses SChannel on Windows and OpenSSL on Linux, meaning two different behaviors on two OSes. |
| 5 | HTTP/WS | **axum 0.8.9** (+ tower-http). For WebSocket, axum's built-in `ws` (tokio-tungstenite). | socketioxide is a tower layer and mounts directly onto axum. One runtime, one router. |
| 6 | Socket.IO | **socketioxide 0.19.1** (pinned to the exact version). Plan B: a hand-written EIO4/SIO-v5 subset with WebSocket transport only. | The default protocol (SIO v5 / EIO v4) is compatible with the C++ client 3.x. The project is active but 0.x and makes frequent breaking changes. |
| 7 | Channels | **tokio::sync::mpsc** (bounded) + `broadcast`/`watch` when needed. **flume 0.12** if a sync/async bridge is needed. | All tick tasks are already tokio tasks. Draining is done inside the tick with `try_recv`, no waker cost. |
| 8 | Tick scheduling | **`tokio::time::interval` + `MissedTickBehavior::Skip`**. On production Linux this alone is enough. The Windows dev build additionally needs `timeBeginPeriod(1)` (`cfg(windows)`). | On Linux tokio gives about 1 ms jitter. Windows' default 15.6 ms granularity breaks a 30 Hz tick in the dev environment and makes tests misleading. |

---

## 1. Async Runtime

### 1.1 Candidates

| Crate | Latest version (date) | Maintenance status | Downloads (total / 90d) | Strengths | Weaknesses | OS limits |
|---|---|---|---|---|---|---|
| **tokio** | 1.54.1 (2026-10-21). LTS: **1.53.x** (until September 2027), 1.51.x (until March 2027) | Very active. Last commit 2026-12-02. 34k★. 473 open issues+PRs (normal for the project's size). MSRV 1.85 | 1.30 B / 356 M | De facto standard, largest ecosystem. `LocalRuntime` became stable in 1.51, `worker_index()` became stable in 1.54. Has an official LTS policy. | Because of work-stealing, tasks must be `Send`. io_uring support is only for file operations and only behind an unstable feature, not for network I/O. | Windows: IOCP (via mio). Linux: epoll. Both fully supported. |
| **compio** | 0.19.2 (2026-08-18), 0.20.0-beta.2 (2026-12-01) | Active. Last commit 2026-12-02. 2k★. 38 open | 1.27 M / 427 k | Thread-per-core. The only serious completion-based runtime that uses **IOCP** on Windows and **io_uring** on Linux. Has compio-net/tls/ws/quic crates. | Pre-1.0. The README says "no stable release cadence" and gives no MSRV guarantee. No native support from axum, socketioxide and hyper, so a second runtime is needed. | Windows, Linux and macOS (polling). |
| **monoio** (ByteDance, repo now `monoio-rs`) | 0.2.4 (**2024-08-20**) | Slow. Last commit 2026-10-15. No release for 2 years. 5.1k★, 90 open | 1.85 M / 363 k | Very high throughput on Linux io_uring. `!Send` tasks possible. | No releases. Narrow ecosystem (the README says the HTTP framework is "on the way"). | **Windows not supported** (README: "experimental windows support is on the way"). Linux 5.6+ io_uring, macOS kqueue. |
| **glommio** (Datadog) | 0.9.0 (**2024-03-25**) | Stagnant. Last commit 2025-04. 88 open | 185 k / 23 k | Seastar-style, CPU pinning. | Maintenance appears to have effectively stopped. | **Linux only** (io_uring, requires a recent kernel). |
| **smol** | 2.0.2 (**2024-09-07**). async-io 2.6.0 (2025-09) | In maintenance mode. Last commit 2026-10-26 | 31 M / 9.3 M | Small and easy to understand. | The web and socket.io ecosystem depends on tokio. Releases are infrequent. | Windows and Linux (polling). |

### 1.2 Thread-per-core or work-stealing? (for the actor-per-instance tick model)

- **Load imbalance is decisive.** Load in an MMORPG is highly asymmetric: a city instance may have 800 players while hundreds of dungeon instances have 0–5 players. In the thread-per-core model you have to decide which core each instance runs on and rebalance the load by hand. The monoio README also states plainly that it may fall behind tokio under uneven load. Work-stealing (tokio multi-thread) does this balancing automatically.
- **The tick model is CPU-bound, not I/O-bound.** Instance ticks are CPU-heavy (simulation, replication deltas). io_uring's real gain is under heavy syscall load, and at this project's scale (5k CCU) the bottleneck will be game logic, not syscalls.
- **Ecosystem lock-in.** socketioxide, axum, hyper, tokio-rustls and quinn-udp's tokio integration all require tokio. Choosing compio or monoio means running a separate tokio runtime alongside for HTTP and Socket.IO. That means two separate schedulers, two separate timers and bridge channels.
- **OS requirement.** Production is Linux, but dev is Windows 11 and the code must run on both OSes. glommio and monoio cannot be the main runtime because they do not run on Windows. compio runs on both OSes but is pre-1.0 and has no web ecosystem.

### 1.3 Recommendation

**tokio, multi-thread runtime.** As version policy, **pin to the 1.53.x LTS line** (`tokio = "~1.53"`, supported until September 2027). Compatible, since socketioxide requires `^1.51`.

Architecture notes:
- Each map instance is a `tokio::spawn` task. Heavy work that exceeds the tick duration (pathfinding batches, large AoI recomputations) should be moved to `spawn_blocking` or a separate rayon pool. Otherwise network tasks on the same worker get delayed.
- If needed, **two runtimes** can be considered as a second step: a "sim" runtime (instance ticks, `worker_threads = N-2`) and an "io" runtime (UDP/TCP/HTTP/Socket.IO). That way HTTP or Socket.IO bursts do not affect tick jitter. Since this split is done via channels, adding it later is cheap. A single runtime is enough at the start.
- `tokio-console` and runtime metrics (expanded since 1.51) should be enabled to measure tick latency.

### 1.4 Risks
- A long-running tick blocks the worker thread. Mitigation: measure tick duration and emit a log/metric when the budget is exceeded.
- tokio does not offer io_uring for network I/O. Since production is Linux, io_uring is now a legitimate option. If needed, the UDP layer can be written on a separate thread with the raw `io-uring` crate (0.7.17, 2026-11-30) or compio. The tokio path also remains as the fallback on Windows. Recommended order: first `recvmmsg`/`sendmmsg` (Section 2), io_uring only if measurements find that insufficient too. Keep in mind that some container and seccomp profiles disable io_uring. In that case there should be a fallback that detects this at runtime and falls back to the epoll path.

### 1.5 Sources
- https://crates.io/crates/tokio · https://github.com/tokio-rs/tokio/blob/master/README.md (LTS table) · https://github.com/tokio-rs/tokio/blob/master/tokio/CHANGELOG.md
- https://github.com/compio-rs/compio · https://crates.io/crates/compio
- https://github.com/monoio-rs/monoio · https://crates.io/crates/monoio
- https://github.com/DataDog/glommio · https://github.com/smol-rs/smol

---

## 2. UDP I/O (UE5 IpNetDriver)

### 2.1 Rough load estimate
Assuming 5,000 CCU × 30 Hz net update rate, with an average of 1–2 packets sent and 1 packet received per client per tick: **roughly 150–300 k pps outbound, 150 k pps inbound**. With one syscall per packet, this comes to 300–450 k syscalls per second. Doable on a modern server, but it consumes several cores. Batching reduces this load significantly.

### 2.2 Candidates

| Option | Version (date) | Maintenance | Strengths | Weaknesses | OS limits |
|---|---|---|---|---|---|
| **tokio `UdpSocket`** (+ `socket2` 0.6.5) | tokio 1.54.1 / socket2 0.6.5 (2026-07) | Very active | Simple. Zero-await fast path with `try_send_to`/`try_recv_from`. `Arc<UdpSocket>` can be shared across multiple tasks. | One syscall per packet (`recvfrom`/`sendto`). No batching or GSO. | Windows: mio/IOCP. Linux: epoll. **On Windows `SIO_UDP_CONNRESET` is not disabled** (see below). |
| **quinn-udp** | 0.6.3 (2026-09-30), 0.5.16 maintenance line | Very active (used by quinn and Firefox). 480 M downloads | On Linux **`recvmmsg` (BATCH_SIZE = 32)**, **GRO** (`UDP_GRO`, 64 segments), **GSO** (`UDP_SEGMENT`), ECN, `IP_PKTINFO`. On Windows **USO** (`UDP_SEND_MSG_SIZE`, up to 512 segments) and optional **URO**. Can be used together with tokio (`UdpSocketState` + tokio readiness). | **No `sendmmsg`.** Sending has only `sendmsg` + GSO. GSO only coalesces **equal-sized** packets **going to the same destination**. No gain for small packets going to different clients. Designed for QUIC, low-level API. | On Windows **`BATCH_SIZE = 1`** (no recvmmsg equivalent). **URO is disabled by default** (quinn issue #2041). USO requires Windows 10 2004+, URO requires Windows 11 24H2+ and NIC support. |
| **Hand-written `recvmmsg`/`sendmmsg`** (`libc`/`nix` + tokio `AsyncFd`) | — | Your own code | Multi-destination send batching (`sendmmsg`), the most meaningful form of batching for a game server. | Unsafe FFI, maintenance is on you. | **Linux only.** |
| **io_uring** (`io-uring` 0.7.17 or compio) | 0.7.17 (2026-11-30) | Active | Multishot recv, zero-copy send (`SEND_ZC`). Lowest syscall cost. | Requires a separate thread and runtime, complex. | **Linux only** (5.x+ kernel; some container and security profiles disable io_uring). |
| **Windows RIO** (Registered I/O) | No maintained Rust crate. FFI must be written with `windows-sys` 0.101. | — | Lowest syscall cost on Windows. | A significant amount of unsafe code. No ecosystem support. | **Windows only** (Server 2012+). |

### 2.3 Critical platform pitfalls
1. **Windows `WSAECONNRESET` (10054).** After a send to a closed client port, Windows reports the returned ICMP "port unreachable" message as a `ConnectionReset` error on the next `recv_from` call. **mio's Windows UDP code does not disable `SIO_UDP_CONNRESET`** (verified against the source code). What needs to be done: (a) a `WSAIoctl(SIO_UDP_CONNRESET, FALSE)` call when the socket is created (`socket2` raw handle + `windows-sys`), **and** (b) not treating this error as fatal in the receive loop. Otherwise a single disconnecting client can bring down the receive task for the whole port. UDP `ConnectionRefused` behavior was documented in tokio 1.52. On Linux, `SO_ERROR` errors have surfaced during `recv` since 1.51.1, so similar error tolerance is needed on Linux too.
2. **Socket buffers.** Should be set to 4–8 MB with `socket2::Socket::set_recv_buffer_size` / `set_send_buffer_size`. On Linux the value is capped by the `net.core.rmem_max` / `wmem_max` sysctls, which also need to be raised. On Windows the default buffer is small (usually around 64 KB) but can be enlarged with `SO_RCVBUF`. This is the cheapest way to prevent packet loss during bursts.
3. **One socket per port.** On Linux, `SO_REUSEPORT` allows opening multiple sockets on the same port and having the kernel distribute the load (4-tuple hash, client affinity preserved). Since production is Linux, this can be used. **Windows has no such load balancing.** In the dev environment the one-socket-per-port fallback is enough. Since there is already a separate port per zone endpoint, there is natural sharding.

### 2.4 Recommendation
- **Phase 1 (both OSes):** One **receive task** per port (with `recv_from`, demuxing `SocketAddr` → connection → instance channel) and a shared `Arc<UdpSocket>`. **Sending should be done directly from the instance task** with `try_send_to`. No extra channel hop should be added. On `WouldBlock` a short async fallback kicks in. Buffers are set with `socket2`, `SIO_UDP_CONNRESET` is disabled.
- This layer should be kept behind a **`DatagramIo` trait** (receive batch, send batch). The UE5 bunch/packet encoding should be unaware of this trait.
- **Phase 2 (Linux production backend, `cfg(target_os = "linux")`):** Since production is Linux, this phase is planned work.
  - On the receive side, `recvmmsg`: either `quinn-udp` (batches of 32, GRO, `IP_PKTINFO`), or a hand-written version with `libc` + tokio `AsyncFd`.
  - On the send side, multi-destination packets collected at the end of the tick are sent in a single syscall with a hand-written `sendmmsg`.
  - For the busiest zone ports, if needed, N sockets and N receive tasks per port with `SO_REUSEPORT`.
  - This combination reduces the syscall count by roughly 10–30x. Phase 1 (tokio `UdpSocket`) remains as the fallback in the Windows dev environment, and both backends must pass the same `DatagramIo` tests.
- **Phase 3 (only if measurements require it):** io_uring multishot recv and `SEND_ZC`. Again Linux-only and with a fallback to the epoll/`recvmmsg` path.
- Windows note (dev only): quinn-udp's Windows path does not batch (`BATCH_SIZE = 1`). RIO is unnecessary; there is no performance target in the dev environment.

### 2.5 Risks
- UE5 packets are bit-exact and usually below MTU. The expected gain from GSO/USO is low, so the real value of batching is on the receive side (`recvmmsg`) and multi-destination send (`sendmmsg`).
- Minor versions of quinn-udp, such as the 0.5 → 0.6 transition, can break the API. The abstraction layer limits this risk.

### 2.6 Sources
- https://crates.io/crates/quinn-udp · https://github.com/quinn-rs/quinn/blob/main/quinn-udp/src/unix.rs · https://github.com/quinn-rs/quinn/blob/main/quinn-udp/src/windows.rs · https://github.com/quinn-rs/quinn/issues/2041
- https://learn.microsoft.com/en-us/windows-hardware/drivers/network/udp-segmentation-offload-uso- · https://learn.microsoft.com/en-us/windows-hardware/drivers/network/udp-rsc-offload
- https://github.com/tokio-rs/mio/blob/master/src/sys/windows/udp.rs (no CONNRESET handling) · https://github.com/tokio-rs/tokio/issues/5491 · https://golang.org/issue/5834
- https://www.kernel.org/doc/html/latest/networking/segmentation-offloads.html · https://crates.io/crates/socket2 · https://crates.io/crates/io-uring

---

## 3. TCP Framing (zone protocol: STX/ETX + XOR)

| Option | Version (date) | Strengths | Weaknesses | OS |
|---|---|---|---|---|
| **tokio-util `codec`** (`FramedRead`/`FramedWrite`, `Decoder`/`Encoder`) | 0.7.20 (2026-10-09). 1.04 B downloads. Maintained in the tokio repo | Buffer management (`BytesMut`), backpressure and `Stream`/`Sink` integration come ready-made. Since `Decoder` takes `&mut self`, **stateful XOR (rolling key)** naturally lives in the struct. Easy to test (like a pure function). | A small abstraction cost (negligible). `Sink` semantics are sometimes confusing. For the write side, plain `BytesMut` + `write_all` may be simpler. | Independent |
| **Hand-written read loop** (`BytesMut` + `AsyncReadExt::read_buf`) | — | Full control, zero dependencies | Edge cases such as partial frames, buffer growth and a maximum frame limit are written from scratch. | Independent |

**Recommendation:** A **hand-written `Decoder`/`Encoder`** inside the `tokio-util` codec skeleton. The read side becomes `FramedRead<OwnedReadHalf, ZoneCodec>`. On the write side, encoding into `BytesMut` inside the connection task and using `write_all` (or `FramedWrite`) is enough.

**Risks and points of attention:**
- **STX/ETX ambiguity.** Is framing applied before or after XOR? Can an ETX byte appear inside the payload? Is there a length field in the header? These must be verified exactly against the behavior of the original server and client (packet capture and reverse engineering). If ETX scanning alone is not reliable, framing should be based on the length field.
- A maximum frame size limit should be set (DoS protection). The decoder must not allow `BytesMut` to grow without bound.

Sources: https://crates.io/crates/tokio-util · https://docs.rs/tokio-util/latest/tokio_util/codec/index.html · https://crates.io/crates/bytes (1.12.2, 2026-11-17)

---

## 4. TLS (HTTPS login API)

| Option | Version (date) | Maintenance | Strengths | Weaknesses | OS limits |
|---|---|---|---|---|---|
| **rustls + aws-lc-rs** (default provider) | rustls **0.23.48** (2026-12-03). aws-lc-rs 1.19.0 (2026-10-28). tokio-rustls 0.26.6 (2026-09-28) | Very active. 0.24 in development (0.24.0-dev.3) | Pure-Rust TLS, same behavior regardless of OS. aws-lc-rs is fast, has a FIPS option and post-quantum (ML-KEM, ML-DSA) support. The provider recommended by the rustls team. | aws-lc-sys compiles C code. | **Windows x86_64 MSVC:** requires a C compiler + **NASM** (or the `prebuilt-nasm` feature / `AWS_LC_SYS_PREBUILT_NASM=1`). The FIPS build on Windows requires CMake, Go, Ninja, NASM and bindgen, and the DLLs also need to be distributed. Easy to build on Linux. |
| **rustls + ring** | ring 0.17.14 (**2025-03-11**) | The 2025 "unmaintained" advisory (RUSTSEC-2025-0007) was **withdrawn**. Maintenance continues but releases are slow. | Lighter to build. Does not require NASM on Windows. | Fewer algorithms (no PQ), no FIPS. | Independent |
| **native-tls** | 0.2.18 (2026-02-18) | Moderate | Natural integration with the OS certificate store. | Uses **SChannel on Windows, OpenSSL on Linux**, meaning different cipher/TLS version behavior and different error messages on the two OSes. Weak server-side ALPN/HTTP2 support. | OS-dependent |
| **openssl** | 0.10.82 (2026-11-01) | Active | Mature and has every feature. | Installing and distributing OpenSSL on Windows is cumbersome. C memory safety risk. | Requires vcpkg or a vendored build on Windows |
| **Terminating TLS at a reverse proxy** (nginx/Caddy/HAProxy/IIS) | — | — | Certificate renewal (ACME) and rate limiting stay outside, the application speaks plain HTTP. | An extra component. Conflicts with the "single process" goal. | Both OSes |

**Recommendation:** **rustls 0.23.x + aws-lc-rs**, via `tokio-rustls`. For axum, `axum-server` 0.9.2 (with the rustls feature) or manual accept with `hyper-util`. Building aws-lc-rs on production Linux is unproblematic. If installing NASM on the Windows dev machine is not wanted, `aws-lc-rs`'s `prebuilt-nasm` feature is enabled (as a `cfg(windows)`-targeted dependency). If that causes problems too, the provider is swapped for `ring`; the code change is a single line. native-tls/OpenSSL also works fine on Linux, but rustls should be preferred so that dev and prod use the same TLS stack.

**Risks:**
- **rustls 0.24** splits providers into separate crates (`rustls-aws-lc-rs`, `rustls-ring`) and makes explicit provider selection mandatory. A small migration will be needed when the final release comes out. For this reason the provider choice should be kept in a single module (`tls.rs`).
- If the login API is exposed externally, ACME/certificate renewal is needed. For this, `rustls-acme` or a reverse proxy should be evaluated.

Sources: https://crates.io/crates/rustls · https://github.com/rustls/rustls · https://aws.github.io/aws-lc-rs/requirements/windows.html · https://rustsec.org/advisories/RUSTSEC-2025-0007.html · https://www.infoq.com/news/2026/09/rustls-one-decade/ · https://phoronix.com/news/Rustls-0.23.44-Released · https://crates.io/crates/tokio-rustls · https://crates.io/crates/axum-server

---

## 5. HTTP / WebSocket Server

### 5.1 HTTP frameworks

| Crate | Latest version (date) | Maintenance (★ / open issues+PRs / last commit) | Downloads (total / 90d) | Strengths | Weaknesses | Socket.IO compatibility |
|---|---|---|---|---|---|---|
| **axum** | **0.8.9** (2026-04-14). 0.9 is being developed on the main branch, not yet released | 28.2k / 109 / 2026-12-03 (tokio-rs) | 651 M / 193 M | Developed by the tokio team. tower middleware ecosystem (tower-http 0.7.1: CORS, trace, compression, timeout, limit). Extractor model. WebSocket built in. | Breaking changes expected in the move to 0.9. | **socketioxide's primary target** (mounted as a tower Layer). |
| **actix-web** | 4.21.0 (2026-12-04) | 25k / 204 / 2026-12-04 | 94.6 M / 14.6 M | Among the fastest in raw throughput. Mature. | Has its own actor/runtime model (single-thread tokio per worker), not compatible with tower. | **No socketioxide integration.** |
| **salvo** | 1.2.2 (2026-12-02) | 4.5k / 27 / 2026-12-06 | 13.6 M / 1.1 M | Very active. HTTP/3 and ACME built in. | Small community, a single main developer. | socketioxide has an example (via a tower compatibility layer). |
| **poem** | 3.1.12 (**2025-07-28**) | 4.5k / 200 / last commit 2026-10 | 6.6 M / 1.0 M | Good OpenAPI generation. | Releases have stopped, high number of open issues. | Not directly |
| **ntex** | 4.12.1 (2026-12-04) | 2.6k / 2 / 2026-12-04 | 1.2 M / 188 k | Very fast (from the author of actix). | Has its own ecosystem, not compatible with tower/hyper. Frequent major versions (v4). | None |
| **hyper** (plain) | 1.13.0 (2026-11-23) | 16.6k / 227 / 2026-12-02 | 1.23 B / 331 M | Base layer. axum and socketioxide are already built on it. | No routing or middleware, everything is hand-written. | socketioxide runs directly as a hyper service. |

### 5.2 WebSocket crates

| Crate | Version (date) | Note |
|---|---|---|
| **tokio-tungstenite** | 0.30.0 (2026-07-11). 400 M downloads | The standard choice. axum 0.8.9 uses `^0.29`, engineioxide 0.18.1 uses `^0.30`. So there are **two versions in the dependency tree** (affects only build time and binary size). |
| **fastwebsockets** (Deno) | 0.10.0 (2025-01-14). 0.8.1 backport (2026-01-01). Last commit 2026-07 | Passes Autobahn, fuzzed, fast. No `permessage-deflate`. Release cadence has slowed. |
| **tokio-websockets** | 0.13.3 (2026-06-25). Last commit 2026-12-06 | Fast, SIMD masking. Small community. |

### 5.3 Recommendation
**axum 0.8.9 + tower-http.** Login REST (`jsonwebtoken` 12.0.0, 2026-11-13, for JWT), admin HTTP and admin WebSocket (`axum::extract::ws`) live in the same router tree. socketioxide is mounted as a `SocketIoLayer` on the same axum application or on a separate port. Everything runs in a single tokio runtime.

- The login API and the admin API should be **separate listeners/ports**. Admin should bind only to the internal network or localhost.
- Performance is not critical for the admin WebSocket. axum's built-in ws is enough; no need for fastwebsockets.

**Risks:** When axum 0.9 comes out there may be breaking changes in handler and extractor signatures. socketioxide will also have to track the axum version. The two crates should be upgraded together.

Sources: https://crates.io/crates/axum · https://github.com/tokio-rs/axum · https://crates.io/crates/actix-web · https://crates.io/crates/salvo · https://crates.io/crates/poem · https://crates.io/crates/ntex · https://crates.io/crates/hyper · https://crates.io/crates/tokio-tungstenite · https://github.com/denoland/fastwebsockets · https://crates.io/crates/tokio-websockets · https://crates.io/crates/tower-http · https://www.techempower.com/blog/tag/round-23/

---

## 6. Socket.IO v4 / Engine.IO v4 Server

### 6.1 Client-side facts (C++ socket.io-client)
- socket.io-client-cpp **3.x (master)**: compatible only with Socket.IO **3.x/4.x servers**, i.e. it speaks **Engine.IO v4 + Socket.IO protocol v5**. The **2.x** branch works with 3.x/4.x servers only with the `allowEIO3: true` setting.
- According to the README, the client supports **only the WebSocket transport** (no HTTP long-polling fallback). Binary emit is supported.
- **To do:** Which branch the game client actually uses, the `EIO=` parameter in the connection URL and the `transport=` value should be verified with packet capture.

### 6.2 Candidates

| Option | Version (date) | Maintenance | Strengths | Weaknesses |
|---|---|---|---|---|
| **socketioxide** (+ engineioxide) | **0.19.1 (2026-12-05)**. engineioxide 0.18.1 | Very active. Last commit 2026-12-05. 1.6k★, about 19 open issues+PRs. 1.69 M total / 473 k (90d) downloads | Default **protocol v5 (socket.io JS ≥3.0)**. Old EIO3 is also supported with the `v4` feature. Has polling and WebSocket transports, namespaces (including dynamic), rooms, acks, binary packets, a msgpack parser, `State` and extensions. Being tower/hyper-based, it plugs into axum. **The official socket.io end-to-end test suite runs in CI.** Has Redis/Postgres/MongoDB adapters (for multi-process later). Packet encode/decode micro-benchmarks on CodSpeed are at the microsecond level. | **0.x**: 0.19.0 had breaking changes (a `DisconnectReason` variant was added, the `tracing` feature was removed), 0.19.0 was yanked. No load or memory benchmarks published. Effectively a single main maintainer (bus factor). The internal WebSocket layer is tokio-tungstenite. |
| **rust_socketio** | 0.6.0 (2024-04-16) | Stagnant. Last commit 2024-11 | — | **Client only.** Cannot be used as a server. |
| **Hand-written EIO4 + SIO v5 (WebSocket only)** | — | Your own code | Since the C++ client uses only WebSocket, the required protocol subset is small. What is needed: the EIO `open` packet (`0{"sid","upgrades":[],"pingInterval","pingTimeout","maxPayload"}`), server-initiated ping/pong (`2`/`3`), `message` (`4`) and the SIO packet types CONNECT/DISCONNECT/EVENT/ACK/CONNECT_ERROR/BINARY_EVENT/BINARY_ACK (binary attachments arrive as separate WS binary frames). Estimated 1–2k lines. Full control, no dependency risk. | Edge cases (ack ids, binary placeholders, namespace multiplexing, reconnect behavior) and the testing burden are on you. You have to run the official test suite yourself. |

### 6.3 Recommendation
**socketioxide 0.19.1**, **pinned to the exact version** in `Cargo.toml` (`=0.19.1`), with upgrades done deliberately.
- Only the WebSocket transport should be enabled (`transports([TransportType::Websocket])`). This both matches the C++ client's behavior and removes the extra memory and complexity cost of polling.
- Chat, auction, clan and lucky draw should be defined as separate **namespaces**. Business logic should not see socketioxide types directly. There should be a thin `RealtimeGateway` abstraction (emit/room/ack) in between so that switching to Plan B is cheap.
- **A "spike" should be done in the first sprint:** the real game client (or socket.io-client-cpp 3.x) should connect to socketioxide, and the handshake, event, ack and binary flows should be verified with packet capture. The decision should not be finalized before this is done.
- **Plan B:** If incompatibility or performance problems arise, a hand-written EIO4/SIO-v5 (WebSocket only) on top of axum ws. Thanks to the gateway abstraction, business logic does not change.

**Risks:** 0.x API volatility; single maintainer; no published load benchmark (no problem is expected for 1–2k concurrent chat connections, but a load test should still be done). There may be edge cases where the C++ client behaves differently from socket.io JS (e.g. ping timing, reconnect).

Sources: https://github.com/Totodore/socketioxide · https://crates.io/crates/socketioxide · https://github.com/Totodore/socketioxide/releases · https://codspeed.io/Totodore/socketioxide · https://github.com/socketio/socket.io-client-cpp · https://socket.io/docs/v4/engine-io-protocol/ · https://socket.io/docs/v4/socket-io-protocol/ · https://socket.io/docs/v4/troubleshooting-connection-issues/ · https://crates.io/crates/rust_socketio

---

## 7. Inter-Task Channels

| Crate | Version (date) | Maintenance | Async/Sync | Strengths | Weaknesses |
|---|---|---|---|---|---|
| **tokio::sync::mpsc** (+ `broadcast`, `watch`, `oneshot`) | tokio 1.54.1 | Very active | Async. For the sync side there are `blocking_send`/`blocking_recv`, and `try_*` on both sides. | No extra dependency. Integrated with the runtime (coop budget). Bounded backpressure. Non-blocking draining inside the tick is possible with `try_recv`. | May be slower than crossbeam/kanal in pure throughput. Single consumer (mpsc). |
| **flume** | 0.12.0 (2025-12-08) | Active. Last commit 2026-11-13. 3.1k★ | **Sync + async on the same channel** | MPMC, `select`, mixes sync and async naturally. No unsafe code (`#![forbid(unsafe_code)]`). | Slow release cadence. |
| **kanal** | 0.1.1 (2025-03-23) | Last commit 2026-07. 1.8k★, 6 open | Sync + async (`as_async()`/`as_sync()`) | According to the README, highest throughput (Ryzen 9 9950X measurement, competitors not named). Stated to be model-checked with loom. | 0.1.x. Aggressive unsafe optimizations (stack-to-stack copying, embedding small data in the pointer). Single developer. |
| **crossbeam-channel** | 0.5.17 (2026-09-05) | Active. 761 M downloads | **Sync only** | The most mature and fastest option for sync MPMC, has `select!`. | Blocking `recv` cannot be used inside an async task, only `try_recv`. |
| **async-channel** (smol-rs) | 2.5.0 (2025-07-06) | Maintained | Async (+ `send_blocking`) | Runtime-independent MPMC. | No particular advantage. |

**Recommendation:**
- **Default: `tokio::sync::mpsc` (bounded).** Since instance tick tasks are tokio tasks, both ends of the channel are async. Each instance drains its inbox at the start of every tick with `while let Ok(msg) = rx.try_recv()` (no await mid-tick, deterministic order is preserved).
- For fan-out (e.g. a global chat announcement, config hot-reload), `broadcast` and `watch`. For request/response (e.g. "save and confirm" from an instance to persistence), `oneshot`.
- If a **sync ↔ async bridge** is needed (e.g. if ticks are later moved to separate OS threads, or results need to come back from a rayon pool), **flume 0.12**. Being unsafe-free is a plus for production.
- kanal should not be used unless there is a measured bottleneck: 0.1.x, unsafe-heavy, single developer.
- A **backpressure policy** should be defined up front. If `try_send` fails on the network → instance channel, should the packet be dropped or the client kicked? Unbounded channels should be used only for "must not be lost" flows such as the persistence queue, while monitoring a length metric.

Sources: https://crates.io/crates/flume · https://github.com/zesterer/flume · https://github.com/fereidani/kanal · https://crates.io/crates/crossbeam-channel · https://crates.io/crates/async-channel · https://docs.rs/crate/thingbuf/latest/source/mpsc_perf_comparison.md · https://github.com/asynchronics/tachyobench

---

## 8. Fixed-Rate Tick Scheduling

### 8.1 Facts
- **The tokio timer** uses a timer wheel with ms granularity. Wake-up time depends on the reactor's park timeout: `epoll_wait` (ms) on Linux, the IOCP wait duration on Windows.
- **`tokio::time::interval`** does not drift, because it computes deadlines in fixed steps from the start time. The default `MissedTickBehavior::Burst` runs late ticks back to back, which is **wrong for a game**. For a game, `Skip` (skip missed ticks, stay aligned to the grid) or `Delay` (shift the next tick to now + period) should be chosen. 1.54.0 brought interval deadline overflow and timer-wheel slot fixes.
- **Linux:** In practice about 1 ms jitter. Default timer slack is 50 µs. More than enough for a 20–30 Hz tick.
- **Windows:** Default system timer resolution is **15.6 ms**. tokio issue #4474 reports that `sleep` behavior on Windows gets stuck at about 16 ms granularity. At 30 Hz (33.3 ms) this means tick intervals oscillating between about 31 and 47 ms. Unacceptable for simulation and replication.
  - Since Windows 10 2004, `timeBeginPeriod(1)` affects **only the calling process**. On Windows 11, if a **window-owning** process is minimized or becomes invisible, high resolution is not guaranteed (applies only to window-owning processes; needs verification for a console application or service). Explicitly disabling the `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION` flag via `SetProcessInformation` is recommended.
  - Rust `std::thread::sleep` uses `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION` on Windows 10 1803+ (about 0.5 ms). A tick pump kept on a separate OS thread is therefore already precise.
  - Helper crates: `spin_sleep` 1.3.3 (2025-09; high-resolution waitable timer + spin), `tokio-hrtime` 0.1.7 (2026-05), `tokio-osinterval` 1.0.0 (2026-05; timerfd/kqueue/Windows threadpool timer, **very new and few downloads**).

### 8.2 Options

| Option | Precision (Linux / Windows) | Pros | Cons |
|---|---|---|---|
| A. `tokio::time::interval` per instance (Skip) | about 1 ms / **15.6 ms** (without timeBeginPeriod), about 1–2 ms (with `timeBeginPeriod(1)`) | The simplest option. Each instance is independent and runs at its own rate. | A process-level timer setting is mandatory on Windows. |
| B. A single "tick pump" OS thread (std sleep / spin_sleep) + waking instances via `Notify`/`watch` | about 0.5 ms / about 0.5 ms | OS-independent precision. Keeps a global tick counter (useful for determinism and log correlation). | All instances wake in the same phase (thundering herd: N instances land in the work-stealing queue at once). Extra logic is needed if a different rate per instance is required. |
| C. A separate OS thread per instance | very good | Full isolation | Does not scale with hundreds of instances. Leads to a sync/async mix on the channel side. |

### 8.3 Recommendation
- **Option A:** `interval` per instance + `MissedTickBehavior::Skip`. Game logic should always run with the **measured `dt`** (`Instant` difference). A fixed assumed `dt` should not be used.
- **On production Linux** nothing extra is needed. tokio interval is sufficient with about 1 ms jitter. If tighter jitter is wanted, a tick pump (option B) or a `timerfd`-based solution can be added later.
- **In the Windows dev build (`cfg(windows)`):** so that measurements in the dev environment are meaningful, `timeBeginPeriod(1)` (via `windows-sys` 0.101) at startup and disabling `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`. `timeEndPeriod` at shutdown.
- Tick scheduling should be kept behind a `TickSource` abstraction. If measurements still show jitter on Windows, switching to option B (tick pump) can be done from a single point.
- **Metrics to add on day one:** tick interval histogram (p50/p99/max), tick duration and a budget overrun counter.
- **Phase shifting:** Instance interval start times should be spread with a small random offset so that hundreds of instances do not wake in the same millisecond.

**Risks:** The power management profile on the Windows dev machine can distort tick measurements, so jitter numbers in dev do not represent production. Real tick metrics should be collected in the Linux staging environment. On Linux, the CPU frequency governor (`performance` is recommended) and VM/container CPU quota (CFS throttling) affect tick jitter.

Sources: https://docs.rs/tokio/latest/tokio/time/enum.MissedTickBehavior.html · https://github.com/tokio-rs/tokio/issues/4474 · https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod · https://devblogs.microsoft.com/go/high-resolution-timers-windows/ · https://github.com/rust-lang/rust/issues/43376 · https://rust.googlesource.com/rust/+/HEAD/library/std/src/sys/thread/windows.rs · https://crates.io/crates/spin_sleep · https://crates.io/crates/tokio-hrtime · https://crates.io/crates/tokio-osinterval · https://gitlab.com/CalcProgrammer1/OpenRGB/-/merge_requests/2802

---

## 9. Recommended Version Set (as of 2026-12-06)

| Crate | Recommended version constraint | Note |
|---|---|---|
| tokio | `~1.53` (LTS, until September 2027) | Alternative: latest 1.54.x |
| tokio-util | `0.7.20` | codec |
| bytes | `1.12` | |
| socket2 | `0.6.5` | buffer settings and raw handle |
| quinn-udp (or `libc`) | `0.6.3` / `libc` 0.2 | Linux production backend (`recvmmsg`, `sendmmsg`) |
| rustls / tokio-rustls / aws-lc-rs | `0.23.48` / `0.26.6` / `1.19` | Be prepared for the 0.24 migration |
| axum / tower-http / axum-server | `0.8.9` / `0.7.1` (compatibility with axum 0.8 must be verified at build time) / `0.9.2` | |
| socketioxide | `=0.19.1` | exact pin |
| jsonwebtoken | `12.0.0` | |
| flume | `0.12` | only if a sync↔async bridge is needed |
| windows-sys | `0.101` | `cfg(windows)` only: timeBeginPeriod, SIO_UDP_CONNRESET |

---

## 10. Decisions for the User

> The production OS decision has been made (Linux, dev Windows 11), so it is no longer an open decision. This decision has been reflected in all sections: a Linux-only batching backend and a Windows fallback for UDP, `timeBeginPeriod` for dev only in tick scheduling, `prebuilt-nasm` for dev only in TLS.

1. **Linux deployment form (bare-metal/VM or container?):** Affects topics such as io_uring being disabled by seccomp, `SO_REUSEPORT`, `net.core.rmem_max` sysctl settings and CFS CPU quota.
2. **Where TLS terminates:** Inside the application with rustls (single process), or with a reverse proxy (nginx/Caddy/HAProxy) in front? Determines the certificate renewal (ACME) and DDoS/rate-limit strategy.
3. **tokio version policy:** LTS (1.53.x, more stable) or the latest 1.54.x?
4. **socketioxide or hand-written EIO4?** The recommended path is socketioxide + an early spike test. However, your risk tolerance toward a 0.x dependency and a single maintainer may change the decision.
5. **Backpressure policy:** What happens when an instance inbox fills up is a game design decision: drop packets, kick the client, or slow down network reads?
6. **Tick rates:** Tick frequency per instance type (e.g. city 20 Hz, dungeon 30 Hz) and the UE5 `NetServerMaxTickRate` / `NetUpdateFrequency` values. These directly determine the UDP load estimate and the scheduling strategy.
