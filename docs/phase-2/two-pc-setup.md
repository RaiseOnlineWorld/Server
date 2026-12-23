# Two-PC setup for the multi-player checks (K113 Q10, K116)

Phase 2 checks multi-player behaviour with two real clients on two PCs (no bot client, K113 Q10).
The server PC runs the server and one client; the second PC runs only a client. Since decision
K116 every listen address, advertised address and port is a row of the game-server tables, not a
config key (reference: [docs/tools/game-servers.md](../tools/game-servers.md)).

In the examples the server PC's LAN address is `192.168.1.103` (the user's setup of 2026-12-10).
Replace it with the server PC's address (`ipconfig`, the IPv4 address of the LAN adapter).

## On the server PC

### 1. The game-server rows: bind every interface, advertise the LAN address

The client learns the zone address from the login API (`ZoneIP` of `/select-character`): that is
the zone endpoint's `advertised_ip`. Every other host name is built into the client and reaches
the server through the second PC's hosts file (step "On the second PC"). So the server needs:

- the listeners of the login API and the side services on `0.0.0.0` (every interface), except the
  plain-HTTP development listener `login_dev`, which stays on `127.0.0.1` (the boot refuses it on
  another address: plain HTTP carries passwords);
- every zone endpoint on `0.0.0.0`, advertised as `192.168.1.103`: endpoint 1 (Dorion channel 1)
  and the Phase 2 endpoints 2 to 5 (Dorion channel 2, Lunaskar, Protean, Death Valley;
  docs/tools/game-servers.md).

In development each Dorion channel has 2 seats (`[[channel_capacity]]` in
`config/development.toml`, guessed, Task 24): a third player logging in lands on Dorion channel 2
and does not see the players of channel 1 (fill-first). For a check where everyone must meet, log
in at most two players, or raise the seats of channel 1 in the configuration.

Both clients then use the LAN address, the server PC's own client included (its hosts entries may
keep pointing at `127.0.0.1`: the zone address comes from the row, not from the hosts file).

If `game.game_server` is still empty (a fresh database), `ro-import import` writes the
development rows (every listener on `127.0.0.1`, the `login_dev` row disabled); or insert them
directly with the SQL of [game-servers.md](../tools/game-servers.md) with the addresses below.

With the server running (admin API on its default loopback bind: a request from loopback needs no
token):

```powershell
$admin = 'http://127.0.0.1:9130'
# The rows and the listener ids.
(Invoke-RestMethod "$admin/game-servers")[0].listeners | Format-Table listener_id, service, listen_ip, port
# Every zone endpoint: bind every interface, advertise the LAN address.
foreach ($e in (Invoke-RestMethod "$admin/game-servers")[0].zone_endpoints) {
  $body = @{ args = @('1', "$($e.endpoint_id)", 'listen_ip=0.0.0.0', 'advertised_ip=192.168.1.103') } | ConvertTo-Json
  Invoke-RestMethod -Method Post "$admin/cmd/game-server-zone-endpoint" -ContentType application/json -Body $body
}
# Every listener but login_dev on every interface.
foreach ($l in (Invoke-RestMethod "$admin/game-servers")[0].listeners) {
  if ($l.service -ne 'login_dev') {
    $body = @{ args = @("$($l.listener_id)", 'listen_ip=0.0.0.0') } | ConvertTo-Json
    Invoke-RestMethod -Method Post "$admin/cmd/game-server-listener" -ContentType application/json -Body $body
  }
}
```

The pre-login ticket of a client inside the LAN carries the LAN's public address (Task 42, a
guessed workaround: the client compares the ticket's `ip` with its own public address):

```powershell
Invoke-RestMethod -Method Post "$admin/cmd/game-server-lan-public-ip" -ContentType application/json `
  -Body '{"args":["1","203.0.113.6"]}'
```

Each answer says `"applies": "at the next start"`: restart the server (`scripts\start.bat
development`). The same change in SQL (server stopped or running; applies at the next start):

```sql
UPDATE game.game_server_listener SET listen_ip = '0.0.0.0', updated_at = now()
WHERE game_server_id = 1 AND service <> 'login_dev';
UPDATE game.game_server_zone_endpoint
SET listen_ip = '0.0.0.0', advertised_ip = '192.168.1.103', updated_at = now()
WHERE game_server_id = 1;
UPDATE game.game_server SET lan_public_ip = '203.0.113.6', updated_at = now()
WHERE game_server_id = 1;
```

Back to a single-PC setup: `advertised_ip=127.0.0.1` (and `listen_ip=127.0.0.1` if wanted).

### 2. Firewall

Inbound on the server PC, from the LAN only:

| Protocol | Ports | Service |
|---|---|---|
| TCP | 443 | login API (TLS) |
| TCP | 8443, 8444 | chat and auction |
| TCP | 2096, 2097, 8084 | clan socket and clan HTTP API |
| TCP | 8435 | subevent |
| TCP | 3492 | game events |
| TCP | 27000, 27001, 22000, 21000, 26000 | zone endpoints 1 to 5 TCP (`udp_port + 20000`) |
| UDP | 7000, 7001, 2000, 1000, 6000 | zone endpoints 1 to 5 UDP |

Not opened: 9200 (development listener, loopback) and 9130 (admin API, loopback).

The current Windows rules allow `ro-server.exe` on the **Public** profile (a program rule, every
port of that executable). If the LAN is classified *Private*, or to open exactly the ports above
instead of the program, add port rules (administrator PowerShell):

```powershell
New-NetFirewallRule -DisplayName 'Rizeonline TCP' -Direction Inbound -Protocol TCP `
  -LocalPort 443,8443,8444,2096,2097,8084,8435,3492,27000,27001,22000,21000,26000 -RemoteAddress LocalSubnet -Action Allow
New-NetFirewallRule -DisplayName 'Rizeonline UDP' -Direction Inbound -Protocol UDP `
  -LocalPort 7000,7001,2000,1000,6000 -RemoteAddress LocalSubnet -Action Allow
```

A changed port row means a changed rule: the table above follows the rows (`GET /game-servers`).

## On the second PC

1. **Client files:** the same client build (2026-12-04) and the same client-side redirect as on
   the server PC: the login-URL shim (the prototype's `eos-shim` in place of
   `EOSSDK-Win64-Shipping.dll`, `C:/riseonlinepoc/docs/full-proxy-capture-and-key-extraction.md`
   step 1). If the shim names an address rather than the login host name, point it at
   `192.168.1.103`.
2. **Hosts file** (`C:\Windows\System32\drivers\etc\hosts`, as administrator): the login and
   side-service host names to the server's LAN address:

   ```text
   192.168.1.103    login.riseonlineworld.com
   192.168.1.103    chat.riseonlineworld.com
   192.168.1.103    auction.riseonlineworld.com
   192.168.1.103    clan.riseonlineworld.com
   192.168.1.103    subevent.riseonlineworld.com
   192.168.1.103    game-events.riseonlineworld.com
   ```

   The zone server needs no entry: its address comes from the login API.
3. **CA certificate, if the client needs it:** the client does not check the TLS host name
   (`docs/phase-1/e2e-1.md`). If it refuses the certificate on the second PC, import the server's
   CA (`certs/ca-cert.pem` of the server PC; the certificate, never the key) into the trusted roots:
   `certutil -addstore -f Root ca-cert.pem` (administrator).
4. Check: `Test-NetConnection 192.168.1.103 -Port 443` and `-Port 27000` succeed; then log in.
