# K359 follow-up — lucky-draw recorder fix + Q8 death-match DataTable (2026-12-26)

## Q8 — DeathMatchEventEquipmentTable DataTable path
The struct is in the SDK (`DeathMatchEventEquipmentTable : TableRowBase` with `WarriorGroup / RogueGroup /
MageGroup / PriestGroup`, each a `DeathMatchEventEquipmentGroup{ ProteanEquipmentGroup[],
LunaskarEquipmentGroup[] }`), **but the DataTable asset has no client-shipped rows**:
- `data/csv/row_DeathMatchEventEquipmentTable.csv` and `data/csv/row_DeathMatchCharacterData.csv` are both
  **header-only, 0 data rows**.
- `pak_mmo_datatables.jsonl` (the 154 `Content/MMO/DataTables/` tables) contains **no DeathMatch table** (0
  hits), and the build-17 file list has no `DeathMatchEventEquipmentTable.uasset` (only the DeathMatchSB UI
  widgets and the Deathmatch maps/materials).
So the death-match equipment/character presets are **server-side data** (the server fills them at event
time); the client pak carries only the struct schema, not the rows. For import, use the SDK struct schema;
the row values must come from the server, not a client DataTable asset.

## K359 recorder fix — why luckydraw-*.jsonl was always empty
The lucky draw rides the Socket.IO **subevent** socket (`subevent.riseonlineworld.com:8435`, Socket.IO v4
WSS): c2s `Server_SubEventAuth / Server_LuckyDrawOpen / Session / Close / CleanSession`, s2c
`Client_SubEventAuthResult / SubEventList / LuckyDrawResult / RollingResult / InterplayResult`. The clan
socket only carries the draw **list** (`lucky` event). Our emulator has `server/components/
luckydraw-socket-server.js` on :8435 (HTTPS cert SAN includes subevent, port listens, `init()` runs,
record mode creates the jsonl + MITM-forwards). All 16 `logs/pcap/luckydraw-*.jsonl` were still 0 bytes.

Two causes:
1. **Operational** — in the record-mode sessions no lucky draw was opened through the proxy, so the client
   (which opens :8435 lazily, only on a draw) never connected → the record file was created but never
   written.
2. **Record-mode bug (fixed)** — `_attachUpstream` connected to `SUBEVENT_UPSTREAM_URL` as the **hostname**
   `subevent.riseonlineworld.com`, which the hosts file resolves to 127.0.0.1 → the upstream self-loops
   back to our own server, and it did **not** forward the client's handshake query, so the real subevent
   server would ignore the relayed connection and send no s2c. `social-socket-server.js` already solves
   this with `SOCIAL_UPSTREAM_IP` + the `upstream-port` helper (connect by real IP, keep the Host header,
   forward the auth query). Applied the same to `luckydraw-socket-server.js`: it now calls
   `upstreamForPort(this.upstreamUrl, socket)` and passes `query: upstreamForPort.handshakeQuery(socket)`.

To record next time (also in `NEXT-RECORDING.md`): `SOCKET_PROXY_MODE=record`;
`SUBEVENT_UPSTREAM_URL=https://<real subevent IP>:8435/` (the IP resolved off a machine without the hosts
redirect — kept out of the repo); hosts `subevent.riseonlineworld.com -> proxy`; and actually open a draw
+ buy a ticket. The capture then yields the per-event `LuckyDrawSettings` (RequiredItems = ticket cost,
WinnerRewardsArray = prizes, EventStart/EndTime, limits) that answers U10 — which, as K359 established, is
per-event (no single template) and not in any zone pcap.
