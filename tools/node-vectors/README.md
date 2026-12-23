# node-vectors

Generates the oracle test vectors that `ro-bitstream` (Phase 0 Task 4), `ro-zlib` (Phase 0 Task 5) and `ro-net-tcp` (Phase 1 Task 10) are measured against. The oracle is the working Node prototype in `C:/riseonlinepoc` (read-only): `BitWriter` / `BitReader` from `server/components/zone-udp-server.js`, `vanillaDeflate` from `server/components/zlib-deflate-1.3.1.js`, and the zone TCP cipher (`MAIN_KEY32`, `buildCipherTable`, `riseMixerWithTable`, `build0x78LoginSubTunnel`) from `server/components/zone-tcp-server.js`.

```
node tools/node-vectors/export.mjs [--out DIR] [--poc DIR] [--fixtures DIR]
```

- `--out` defaults to `tests/golden/2026-12-04/vectors`.
- `--poc` defaults to `C:/riseonlinepoc`.
- `--fixtures` defaults to `tests/golden/2026-12-04` (the sanitized `tcp-frames.jsonl` of `ro-pcap`).
- Plain Node, no npm dependencies. The prototype files are only `require`d; loading them opens no sockets, starts no timers and writes nothing (`mkdirSync(pcap-logs, recursive)` at module load is a no-op because the directory exists).
- Output is deterministic (fixed seeds, no dates): two runs give byte-identical files.
- The script fails (exit 1) unless the `tcp-cipher.json` checks below pass and unless: all 65 original pcap frames re-encode byte-identically with `vanillaDeflate`, every zlib output inflates back to its input with Node's built-in zlib, the oracle output for the 65 sanitized pcap payloads equals the compressed bytes in the `ro-pcap` fixture, and there are at least 432 zlib cases.

## Conventions shared by all files

| Item | Encoding |
|---|---|
| Binary data | lower-case hex string (`hex`, `input_hex`, `output_hex`, hex args) |
| Doubles | 16 hex digits of the IEEE-754 little-endian bytes (byte 0 first). Lossless for `-0.0`, subnormals, huge values. No NaN or infinity is generated. |
| u64 values (`net_guid`) | decimal string (JSON numbers lose precision above 2^53) |
| Other integers | JSON numbers (all are <= 2^32 - 1) |
| `num_bits` | bit count BEFORE `finish`: payload bits only, the termination bit and padding are not counted |

## `bitstream.json`

```
{ "build", "source", "reader_source",
  "cases":        [ { "name", "ops":[{ "op", "args" }], "finish_termination", "hex", "num_bits" } ],
  "reader_cases": [ { "name", "op", "args", "start_bit", "hex", "num_bits", "value", "bits_consumed", "error" } ] }
```

### Writer `cases`

Replay `ops` on a Rust `BitWriter`, then finish with `finish_termination`; the bytes must equal `hex` and the pre-finish bit count must equal `num_bits`. The Node method is called `finalize(appendTerminationBit)`; the plan and the Rust API call it `finish`.

Finish semantics (Node `finalize`): if `finish_termination` is true one `1` bit is appended, then zero bits pad to a byte boundary. If false, only the zero padding is added (so a byte-aligned stream gets no extra byte).

| op | args | Node call | Effect |
|---|---|---|---|
| `bit` | `[0\|1]` | `writeBit` | 1 bit |
| `bits` | `[value, n]` | `writeBitsU` | low `n` bits of `value`, LSB first; `1 <= n <= 32`; `value < 2^n` in every case |
| `bytes` | `[hex]` | `writeBytes` | each byte as 8 bits LSB first (not byte aligned in general) |
| `u16le` / `u32le` | `[value]` | `writeUInt16LE` / `writeUInt32LE` | little-endian bytes, 16 / 32 bits |
| `f64le` | `[f64hex]` | `writeDoubleLE` | 64 bits, the 8 LE bytes |
| `int_packed` | `[u32]` | `writeIntPacked` | UE SerializeIntPacked: 7 data bits per byte, bit 0 of each byte is the "more" flag |
| `net_guid` | `[u64 decimal string]` | `writeNetGUID` -> `writeIntPacked64` | same encoding as `int_packed`, 64-bit input; value 0 writes one byte |
| `fvector_f64` | `[x, y, z]` f64hex | `writeFVectorDouble` | 3 x f64le (192 bits) |
| `frotator_f64` | `[pitch, yaw, roll]` f64hex | `writeFRotatorDouble` | 3 x f64le (192 bits) |
| `raw_bits` | `[hex, n]` | `writeRawBits` | first `n` bits of `hex` (bit `i` = bit `i & 7` of byte `i >> 3`); bits beyond `n` are ignored |

Case groups (`name` prefix): single ops (`bit/…`, `bits/w<n>/…`, `bytes/…`, `u16le/…`, `u32le/…`, `f64le/…`, `int_packed/…`, `net_guid/…`, `fvector_f64/…`, `frotator_f64/…`, `raw_bits/…`, each with `/term` and `/noterm`), exact lengths (`length/7|8|9|64_…`), mixed sequences that end on a half byte (`mixed/…`), and 240 seeded random sequences (`random/NNN`, PRNG `mulberry32(0x52495345)`).

### Reader `reader_cases`

The Node writer has no SerializeInt, FString or FName encoder, so a Rust round trip alone cannot prove those encodings. Each reader case was produced by running the Node `BitReader` over constructed input.

How to use a case: build a reader over `hex` (the reader derives its bit length from the termination bit, see below; `num_bits` is the length it must derive), consume `start_bit` bits (the prefix is the pattern 1,0,1,0,…), run `op` with `args`, then compare:

- `value`: for `int_wrapped` and `int_packed` the number; for `fstring` the string; for `fname` an object `{ "hardcoded": true, "index": n }` or `{ "hardcoded": false, "name": s, "number": n }`.
- `bits_consumed`: read position after the op minus `start_bit`.
- `error`: the Node reader's sticky `error` flag after the op. On error the value is whatever the Node reader returned (`0` or `""`) and `bits_consumed` is where it stopped.

| op | args | Notes |
|---|---|---|
| `int_wrapped` | `[max]` | UE `SerializeInt(Value, ValueMax)` |
| `int_packed` | `[]` | UE `SerializeIntPacked` (32-bit result) |
| `fstring` | `[]` or `[max_chars]` | UE FString; default limit 2048 |
| `fname` | `[]` | UE `StaticSerializeName` |

#### Exact semantics of the Node `BitReader` (Task 4 implements from this)

Written from reading the code; where it deviates from Unreal's `FBitReader` this is stated and NOT corrected, because the vectors reproduce the Node behavior.

- **Bit order.** LSB first inside each byte: bit `i` of the stream is `(buf[i >> 3] >> (i & 7)) & 1`. Multi-bit values are assembled LSB first (`readBitsU(n)` puts the first bit read at bit 0). Bytes and little-endian integers are read as 8 / 16 / 32 consecutive bits, so they need not be byte aligned.
- **Length / termination.** The constructor finds the last non-zero byte and its highest set bit; that bit is the termination bit and is NOT part of the data: `nbits = lastNonZeroByte * 8 + topBitIndex`. A buffer that is empty or all zero has `nbits = 0`. (Consequence: a stream whose payload legitimately ends in zero bits only round-trips because the termination bit follows it.) `remaining() = nbits - pos`.
- **Reading past the end.** `readBit()` at `pos >= nbits` sets the sticky `error = true`, returns 0 and does NOT advance `pos`. Higher reads continue and each failing bit sets `error` again; there is no exception. This is why `bits_consumed` of an errored case can be short.
- **int_wrapped (`readIntWrapped(max)`).** `value = 0; newValue = 0; for (mask = 1; newValue + mask < max && mask != 0; mask *= 2) { bit = readBit(); if bit { value |= mask; newValue += mask } }`. Result is `value >>> 0`. The loop reads `ceil(log2(max))` bits when `max` is a power of two and may read one fewer for other values (early stop when the running total can no longer be below `max`). `max` of 0 or 1 reads no bits and returns 0. The result is NOT range checked: for an out-of-range encoded value the reader returns what the bits say (`int_wrapped/max5/writer_v7_out_of_range`). Same algorithm as UE's `FBitReader::SerializeInt`.
- **int_packed (`readIntPacked`).** Up to 10 bytes, each read as 8 bits. Per byte: `more = b & 1`, `data = (b >> 1) & 0x7f`, `value += data * 2^(7 * count)`; stop when `more` is 0 or after 10 bytes. The result is returned as `value >>> 0`, i.e. modulo 2^32: groups beyond bit 31 are dropped (`int_packed/high_bits_truncated_mod_2_32`). **Caveat (prototype artifact):** Node accumulates in a double, so `>>> 0` is only correct while the running sum is exactly representable (below 2^53); beyond that the double addition rounds. No committed vector depends on it: the script decodes every `int_packed` case and every hardcoded `fname` index with exact BigInt arithmetic and fails if Node differs. **The Rust reader deliberately does NOT reproduce the truncation (R-PROTO-7):** `read_int_packed` is strict like Unreal's 32-bit `SerializeIntPacked`: at most 5 bytes, and a fifth byte with the "more" flag set or a value above `u32::MAX` is `ValueTooLarge`. Exactly two vectors differ from Node for this reason, `int_packed/high_bits_truncated_mod_2_32` and `int_packed/ten_byte_cap`; the Rust test lists them by name and asserts `ValueTooLarge` for both. The 10-byte form exists in Rust as `read_int_packed64` / `read_net_guid` (a value that does not fit in u64 is `ValueTooLarge`). There is no `read_int_packed64` in Node (the writer has `writeIntPacked64`).
- **fstring (`readFString(maxBytes = 2048)`).** Reads `saveNum` as 32 bits LE interpreted as signed `i32`.
  - `0` -> empty string, value `""`, no error.
  - `> 0` -> ANSI, `n = saveNum` bytes, decoded as **latin1** (UE would use the platform ANSI/UTF-8 conversion; every byte maps to U+0000..U+00FF here).
  - `< 0` -> UTF-16LE, `n = -saveNum` code units (`2n` bytes). `saveNum = i32::MIN` gives `n = 2147483648` and trips the limit.
  - The limit check is `n > maxBytes` on the **character count**, not on bytes, despite the parameter name; for UTF-16 `2n` bytes are then read (up to 4096 for the default). If it trips, `error = true`, the value is `""` and only the 4 length bytes were consumed.
  - Terminator handling: one trailing NUL (a single `0x00` for ANSI, two `0x00` bytes for UTF-16) is stripped IF present; a string without a NUL terminator is accepted as is (UE would reject it). Embedded NULs are kept. Only ONE trailing NUL is removed. `saveNum = 1` / `-1` (just the terminator) gives `""`.
  - Surrogate pairs are decoded by `utf16le` as usual; no extra validation of lone surrogates.
  - Truncated body: bytes missing from the stream read as zero bits, `error` is set, and the partially zero-filled bytes are still decoded (see `fstring/ansi/truncated_body`).
- **fname (`readFName`).** 1 bit `bHardcoded`. If 1: `readIntPacked()` -> `{hardcoded: true, index}` (so the index is 32-bit truncated). If 0: `readFString()` (default limit) then 32 bits LE `readUInt32LE()` -> `{hardcoded: false, name, number}` with `number` an unsigned 32-bit value. This is the post-ChannelNames `StaticSerializeName` layout. No validation that `index` is a known hardcoded name.

#### Deviations from Unreal's FBitReader worth knowing

1. The termination bit is located by scanning the buffer (last set bit), not carried as a separate bit count; a stream cannot be distinguished from one with trailing zero bits unless the terminator is present.
2. Over-reads set a sticky flag and yield zeros instead of faulting, and do not advance the position.
3. `readIntPacked` returns the value modulo 2^32 (exact only below 2^53 of running sum, see the caveat above) and caps at 10 bytes; there is no 64-bit reader. Rust is strict instead (see the int_packed bullet).
4. FString: latin1 for ANSI, NUL terminator optional, the limit applies to the character count.
5. No range check on `int_wrapped`.

## `zlib.json`

```
{ "build", "source", "cases": [ { "name", "input_hex", "output_hex" } ] }
```

`output_hex` is `vanillaDeflate(input)`: vanilla zlib 1.3.1 `compress2` level 6 (zlib header `78 9c`, windowBits 15, memLevel 8, default strategy). The Rust `ro-zlib` output must be byte-identical.

Case categories (`name` prefix): `basic` (empty, 1/100/101/4096/65535 bytes of zeros and seeded random), `grid` (sizes around 258, 16384, 32768, 65535 across zeros, repeating pattern, text-like, ramp and random), `structs` (packed little-endian game-like records), `text`, `repetitive`, `runs`, `low_entropy`, `random`, `distance` (matches at the 32 KiB window edge), `multiblock` (inputs needing several deflate blocks), and `pcap` (inner payloads of the 65 server-to-client TCP opcode-4 frames of the captured session). Seeds: `mulberry32(0x52495345 ^ 0x5a4c4942)`.

### The pcap cases come from the sanitized fixture (R-SEC-1)

The 65 payloads come from a real play session. The script does not sanitize anything itself: the inner payload of each of the 65 server-to-client opcode-4 frames is taken from `tests/golden/2026-12-04/tcp-frames.jsonl`, which `ro-pcap convert` wrote after replacing credentials and identities (layout-based, content-independent replacements; see `fixtures.toml`). The script inflates those fixture frames (payload without the first 3 bytes = opcode + u16 inflated length) and compresses the result with `vanillaDeflate`.

Two checks run in memory:
- `vanillaDeflate` on the ORIGINAL inner payload of the raw capture equals the compressed bytes captured in the pcap frame, for all 65 frames (the oracle matches the real server). The originals are used only for this comparison and are never written.
- `vanillaDeflate` on the sanitized inner payload equals the compressed bytes stored in the fixture, for all 65 (the fixture was compressed by `ro-zlib`, so this cross-checks `ro-zlib` against the Node oracle).

Run `ro-pcap convert` first when the fixture does not exist yet. `--fixtures DIR` selects another fixture directory (default `tests/golden/2026-12-04`).

## `tcp-cipher.json`

```
{ "build", "source", "main_key",
  "cases":        [ { "name", "nonce", "plaintext_hex", "ciphertext_hex" } ],
  "nonce_frames": [ { "name", "nonce", "frame_hex" } ] }
```

- `main_key`: the prototype's `MAIN_KEY32` as ASCII, the 32 lower-case hex characters of the MD5 of `tcp.cipher.key_md5_input` (`catalog/tcp/facts.toml`). The script checks it against Node's own MD5 of that string.
- `cases`: `ciphertext_hex` is `riseMixerWithTable(buildCipherTable(MAIN_KEY32, nonce), plaintext, plaintext.length)`, the cipher of a normal frame over the whole payload (opcode included, `tcp.cipher.mixer_len = payload`). Encryption and decryption are the same operation; the script checks that applying it twice gives the plaintext.
  - `fixture/NNNN`: the payload of record `NNNN` (0-based line number) of the sanitized `tcp-frames.jsonl`, in file order, all 991 records. The fixture holds decrypted payloads and its nonces are sanitized, so no capture nonce is used: every case gets a synthetic nonce.
  - `synthetic/len<N>`: seeded random bytes of every length 0 to 513 (each value of `len & 0xff` twice, the table index wrapping) and of 1000, 4096, 16384 and 65535 bytes.
- `nonces` are 8 characters from `A-Z0-9` (`tcp.cipher.nonce_charset`), PRNG `mulberry32(0x52495345 ^ 0x54435043)`, one per case in file order.
- `nonce_frames`: 20 complete frames (STX to ETX) of `build0x78LoginSubTunnel(nonce)`: opcode 0x78, then the body `[0x79][0x02][u16le 8][nonce]` encrypted with the fixed key and nonce of the nonce frame (`tcp.cipher.nonce_frame_*`), frame type 0. The script parses each frame with the prototype's `tryParseFrame` and checks that the body decrypts to that layout.

## Regenerating

Re-run only when the oracle or the case set changes. Changing the files changes what the Rust tests measure (R-TEST-4): review the diff and the Rust side together.
