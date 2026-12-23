# The wire log experiment (RPC 95 `AntiCheatMessageToServer`)

The development wire log (`log.wire_dump`, plan Task 41; reference: [logging.md](logging.md),
section "The wire log") writes every message whose implementation matrix record is not
`implemented`. Its first use: compare the client's anti-cheat report, c2s RPC 95
`MMOPlayerController_C.AntiCheatMessageToServer(Message: Array<u8>)`, with and without Cheat
Engine open. The report is the client's own scan result and is logged in full (no field of the
record is `secret`).

## Steps

1. In the development configuration (never production: the server refuses the key there), switch
   the log on:

   ```toml
   [log]
   wire_dump = true
   # Optional: more lines per connection and record in one minute (default 60).
   wire_dump_lines_per_minute = 60
   ```

2. Start the server (`scripts\start.bat development`). The boot logs
   `boot: wire dump on (development only) …` at `warn`.
3. **Clean sample:** log in, enter the world and play normally for N minutes (for example 10) without
   any tool running. Note the time.
4. **Cheat Engine sample:** open Cheat Engine (attach it to the game or just leave it running) and
   keep playing for another N minutes. Note the time.
5. Stop the server and switch `wire_dump` off again.

## Reading the result

The file is `logs/wire.log.<YYYY-MM-DD>` (the date of the day the lines were written):

```text
grep "name=AntiCheatMessageToServer" logs/wire.log.2026-12-10
Select-String -Path logs\wire.log.* -Pattern "name=AntiCheatMessageToServer"
```

One line per call:

```text
2026-12-10 14:02:11.481 [RPC-IN rec=rpc:MMOPlayerController_C.AntiCheatMessageToServer impl=none phase=8 peer=char:42 outcome=not_served class=MMOPlayerController_C object=actor idx=95 name=AntiCheatMessageToServer bits=49 len=7 params={Message=ByteProperty[4]:deadbeef} hex=0900bc5b7ddf01]
```

- `params={Message=ByteProperty[<count>]:<hex>}` is the report itself: the element count and the
  bytes in order. Compare these between the clean and the Cheat Engine part.
- `hex` is the whole parameter payload as it came off the wire (the send bit, the 16-bit count and
  the bytes, packed LSB first), `bits` its length in bits.
- Up to 64 KiB are written per call; a longer report ends with `hex_cut=true` and `…` after the
  bytes, and `len` still gives its full size.
- More than `wire_dump_lines_per_minute` calls in one minute are counted in one
  `[WIRE-SUPPRESSED rec=rpc:MMOPlayerController_C.AntiCheatMessageToServer … count=<k>]` line; raise
  the key if the client reports more often than that.
- `[WIRE-DROPPED count=<k>]` means the writer fell behind and events were lost; the game is never
  slowed down by the log.

The same file has every other stub or unimplemented message of the session (for example the
sub-object calls of `SocialSystemComponent_C` with `object=sub_object`), useful for the next
reverse-engineering task.
