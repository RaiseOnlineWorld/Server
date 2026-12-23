// Oracle test-vector exporter (Phase 0, Task 3; TCP cipher: Phase 1, Task 10).
//
// Loads the Node prototype's BitWriter/BitReader, vanillaDeflate and the zone
// TCP cipher with `require` (read-only, nothing is written under the prototype
// directory) and writes three deterministic JSON files that the Rust crates
// `ro-bitstream`, `ro-zlib` and `ro-net-tcp` load as their byte-exact oracle.
//
//   node tools/node-vectors/export.mjs [--out DIR] [--poc DIR] [--fixtures DIR]
//
// Rules: R-PROTO-9 (vectors live only under tests/golden, never in production
// code), R-SEC-1 (the pcap inner payloads come from the sanitized ro-pcap fixture),
// R-TEST-3 (corpus sizes are printed so the Rust tests can assert bounds).
// See tools/node-vectors/README.md for the file formats.

import { createRequire } from 'node:module';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import nodeZlib from 'node:zlib';
import { createHash } from 'node:crypto';

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, '..', '..');

// ---------------------------------------------------------------- CLI
function parseArgs(argv) {
  const parsed = {
    out: join(repoRoot, 'tests', 'golden', '2026-12-04', 'vectors'),
    poc: 'C:/riseonlinepoc',
    fixtures: join(repoRoot, 'tests', 'golden', '2026-12-04'),
  };
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--out' && argv[i + 1]) parsed.out = resolve(argv[++i]);
    else if (argv[i] === '--poc' && argv[i + 1]) parsed.poc = argv[++i];
    else if (argv[i] === '--fixtures' && argv[i + 1]) parsed.fixtures = resolve(argv[++i]);
    else throw new Error(`unknown or incomplete argument: ${argv[i]}`);
  }
  return parsed;
}
const opts = parseArgs(process.argv.slice(2));

// ---------------------------------------------------------------- load oracle
const require = createRequire(import.meta.url);
function quietRequire(path) {
  // The prototype logs a few lines at load time; keep our stdout clean.
  const saved = [console.log, console.error, console.warn, console.info];
  console.log = console.error = console.warn = console.info = () => {};
  try {
    return require(path);
  } finally {
    [console.log, console.error, console.warn, console.info] = saved;
  }
}
const componentsDir = join(opts.poc, 'server', 'components');
const { BitWriter, BitReader } = quietRequire(join(componentsDir, 'zone-udp-server.js'));
const { vanillaDeflate } = quietRequire(join(componentsDir, 'zlib-deflate-1.3.1.js'));
if (typeof BitWriter !== 'function' || typeof BitReader !== 'function' || typeof vanillaDeflate !== 'function') {
  throw new Error('oracle modules did not export BitWriter, BitReader and vanillaDeflate');
}
// Zone TCP cipher (constants and functions at the top of zone-tcp-server.js). Loading the module
// starts no server: createZoneTcpServer is only called by server/index.js.
const tcpOracle = quietRequire(join(componentsDir, 'zone-tcp-server.js'));
for (const name of ['buildCipherTable', 'riseMixerWithTable', 'build0x78LoginSubTunnel', 'decryptSubCipher', 'tryParseFrame']) {
  if (typeof tcpOracle[name] !== 'function') throw new Error(`zone-tcp-server.js did not export ${name}`);
}
if (!Buffer.isBuffer(tcpOracle.MAIN_KEY32)) throw new Error('zone-tcp-server.js did not export MAIN_KEY32');

// ---------------------------------------------------------------- helpers
const BUILD = '2026-12-04';
const SEED = 0x52495345; // "RISE"

function mulberry32(seed) {
  let a = seed >>> 0;
  return function next() {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const randInt = (rng, n) => Math.floor(rng() * n); // [0, n)
const pick = (rng, arr) => arr[randInt(rng, arr.length)];
const randU32 = (rng) => Math.floor(rng() * 4294967296) >>> 0;
const randBytes = (rng, n) => {
  const b = Buffer.alloc(n);
  for (let i = 0; i < n; i++) b[i] = randInt(rng, 256);
  return b;
};
const hex = (buf) => Buffer.from(buf).toString('hex');
const fromHex = (h) => Buffer.from(h, 'hex');

// Doubles travel as the 16 hex digits of their IEEE-754 little-endian bytes
// (byte 0 first). This is lossless for -0.0, subnormals and every finite value.
const f64Hex = (d) => {
  const b = Buffer.alloc(8);
  b.writeDoubleLE(d, 0);
  return hex(b);
};
const randF64Hex = (rng) => {
  for (;;) {
    const b = randBytes(rng, 8);
    if (Number.isFinite(b.readDoubleLE(0))) return hex(b);
  }
};
// u64 values travel as decimal strings (JSON numbers lose precision above 2^53).
const randU64Str = (rng) => ((BigInt(randU32(rng)) << 32n) | BigInt(randU32(rng))).toString();

// ---------------------------------------------------------------- bitstream: writer cases
function applyOp(w, { op, args }) {
  switch (op) {
    case 'bit': w.writeBit(args[0]); break;
    case 'bits': w.writeBitsU(args[0], args[1]); break;
    case 'bytes': w.writeBytes(fromHex(args[0])); break;
    case 'u16le': w.writeUInt16LE(args[0]); break;
    case 'u32le': w.writeUInt32LE(args[0]); break;
    case 'f64le': w.writeDoubleLE(fromHex(args[0]).readDoubleLE(0)); break;
    case 'int_packed': w.writeIntPacked(args[0]); break;
    case 'net_guid': w.writeNetGUID(BigInt(args[0])); break;
    case 'fvector_f64': w.writeFVectorDouble(...args.map((h) => fromHex(h).readDoubleLE(0))); break;
    case 'frotator_f64': w.writeFRotatorDouble(...args.map((h) => fromHex(h).readDoubleLE(0))); break;
    case 'raw_bits': w.writeRawBits(fromHex(args[0]), args[1]); break;
    default: throw new Error(`unknown op ${op}`);
  }
}

function makeBitCase(name, ops, finishTermination) {
  const w = new BitWriter();
  for (const o of ops) applyOp(w, o);
  const numBits = w.numBits(); // bit count BEFORE finish
  const out = w.finalize(finishTermination);
  return { name, ops, finish_termination: finishTermination, hex: hex(out), num_bits: numBits };
}

const EDGE_DOUBLES = [
  0, -0, 1, -1, 0.5, 1.5, -1.5, Math.PI, -Math.PI, 141892, 100000.125,
  5e-324, -5e-324, 2.2250738585072014e-308, 2.225073858507201e-308,
  1e-300, 1e300, 1.7976931348623157e308, -1.7976931348623157e308,
  2 ** 53, 2 ** 53 + 2, -(2 ** 53), 9007199254740993, 1e15 + 0.5, 123456789.123456789,
];

const vec3 = (a, b, c) => [a, b, c].map(f64Hex);

function buildSingleOpCases(add) {
  const both = (name, ops) => { add(`${name}/term`, ops, true); add(`${name}/noterm`, ops, false); };

  both('bit/0', [{ op: 'bit', args: [0] }]);
  both('bit/1', [{ op: 'bit', args: [1] }]);

  // bits: widths 1, 3, 7, 8, 13, 31, 32
  const widthRng = mulberry32(SEED ^ 0x1001);
  for (const n of [1, 3, 7, 8, 13, 31, 32]) {
    const max = n === 32 ? 4294967295 : 2 ** n - 1;
    const values = [...new Set([0, 1, max, Math.floor(max / 2), randU32(widthRng) % (max + 1)])];
    for (const v of values) both(`bits/w${n}/v${v}`, [{ op: 'bits', args: [v, n] }]);
  }

  both('bytes/empty', [{ op: 'bytes', args: [''] }]);
  both('bytes/one', [{ op: 'bytes', args: ['a5'] }]);
  both('bytes/seq', [{ op: 'bytes', args: ['00ff0180fe7f'] }]);
  for (const v of [0, 1, 0x00ff, 0x0100, 0x1234, 0x8000, 0xffff]) both(`u16le/${v}`, [{ op: 'u16le', args: [v] }]);
  for (const v of [0, 1, 0xff, 0x100, 0x12345678, 0x80000000, 0xffffffff]) both(`u32le/${v}`, [{ op: 'u32le', args: [v] }]);

  EDGE_DOUBLES.forEach((d, i) => both(`f64le/edge${i}`, [{ op: 'f64le', args: [f64Hex(d)] }]));

  for (const v of [0, 1, 127, 128, 255, 16383, 16384, 2097151, 2097152, 268435455, 268435456, 4294967295]) {
    both(`int_packed/${v}`, [{ op: 'int_packed', args: [v] }]);
  }

  for (const v of ['0', '1', '2', '141892', '127', '128', '4294967295', '4294967296',
    '9007199254740991', '9007199254740993', '18446744073709551615']) {
    both(`net_guid/${v}`, [{ op: 'net_guid', args: [v] }]);
  }

  both('fvector_f64/zero', [{ op: 'fvector_f64', args: vec3(0, 0, 0) }]);
  both('fvector_f64/negzero', [{ op: 'fvector_f64', args: vec3(-0, -0, -0) }]);
  both('fvector_f64/world', [{ op: 'fvector_f64', args: vec3(1234.5, -987.25, 100.125) }]);
  both('fvector_f64/extremes', [{ op: 'fvector_f64', args: vec3(5e-324, 1.7976931348623157e308, -1e300) }]);
  both('frotator_f64/zero', [{ op: 'frotator_f64', args: vec3(0, 0, 0) }]);
  both('frotator_f64/angles', [{ op: 'frotator_f64', args: vec3(-90, 179.99, 360) }]);

  // raw_bits: hex + bit count; bits of the hex beyond the count are ignored
  both('raw_bits/1of1', [{ op: 'raw_bits', args: ['01', 1] }]);
  both('raw_bits/5of8', [{ op: 'raw_bits', args: ['b5', 5] }]);
  both('raw_bits/ignores_high_bits', [{ op: 'raw_bits', args: ['ff', 3] }]);
  both('raw_bits/12of16', [{ op: 'raw_bits', args: ['a55a', 12] }]);
  both('raw_bits/0of8', [{ op: 'raw_bits', args: ['ff', 0] }]);
  both('raw_bits/33of40', [{ op: 'raw_bits', args: ['deadbeef01', 33] }]);
}

function buildMixedCases(add) {
  // exact lengths 7, 8, 9, 64 bits, both finishes (the termination bit can spill into a new byte)
  for (const n of [7, 8, 9, 64]) {
    const alt = n === 64
      ? [{ op: 'raw_bits', args: ['a5c3e1f00f1e3c5a', 64] }]
      : [{ op: 'bits', args: [0x155 % 2 ** n, n] }];
    const ones = n === 64
      ? [{ op: 'raw_bits', args: ['ffffffffffffffff', 64] }]
      : [{ op: 'bits', args: [2 ** n - 1, n] }];
    for (const [tag, ops] of [['alt', alt], ['ones', ones]]) {
      add(`length/${n}_${tag}/term`, ops, true);
      add(`length/${n}_${tag}/noterm`, ops, false);
    }
  }

  // mixed sequences that end on a half byte
  add('mixed/half_byte_a', [
    { op: 'bit', args: [1] }, { op: 'bits', args: [5, 3] }, { op: 'u16le', args: [0xabcd] },
    { op: 'bits', args: [3, 2] },
  ], true);
  add('mixed/half_byte_b', [
    { op: 'bits', args: [0x15, 5] }, { op: 'net_guid', args: ['141892'] }, { op: 'bit', args: [0] },
    { op: 'int_packed', args: [16384] }, { op: 'bits', args: [1, 4] },
  ], true);
  add('mixed/half_byte_c_noterm', [
    { op: 'bit', args: [1] }, { op: 'f64le', args: [f64Hex(-0)] }, { op: 'bits', args: [0x7f, 7] },
  ], false);
  add('mixed/vec_rot_offset', [
    { op: 'bits', args: [5, 3] }, { op: 'fvector_f64', args: vec3(1, 2, 3) },
    { op: 'frotator_f64', args: vec3(10, 20, 30) }, { op: 'bits', args: [1, 1] },
  ], true);
  add('mixed/bytes_after_odd_bits', [
    { op: 'bits', args: [1, 1] }, { op: 'bytes', args: ['deadbeef'] }, { op: 'u32le', args: [0x01020304] },
    { op: 'bits', args: [0x2a, 6] },
  ], true);
  add('mixed/empty_term', [], true);
  add('mixed/empty_noterm', [], false);
}

function buildRandomCases(add) {
  const rng = mulberry32(SEED);
  const OPS = ['bit', 'bits', 'bytes', 'u16le', 'u32le', 'f64le', 'int_packed', 'net_guid',
    'fvector_f64', 'frotator_f64', 'raw_bits'];
  for (let i = 0; i < 240; i++) {
    const count = 1 + randInt(rng, 12);
    const ops = [];
    for (let k = 0; k < count; k++) {
      const op = pick(rng, OPS);
      switch (op) {
        case 'bit': ops.push({ op, args: [randInt(rng, 2)] }); break;
        case 'bits': {
          const n = 1 + randInt(rng, 32);
          ops.push({ op, args: [n === 32 ? randU32(rng) : randU32(rng) % 2 ** n, n] });
          break;
        }
        case 'bytes': ops.push({ op, args: [hex(randBytes(rng, randInt(rng, 9)))] }); break;
        case 'u16le': ops.push({ op, args: [randInt(rng, 65536)] }); break;
        case 'u32le': ops.push({ op, args: [randU32(rng)] }); break;
        case 'f64le': ops.push({ op, args: [rng() < 0.2 ? f64Hex(pick(rng, EDGE_DOUBLES)) : randF64Hex(rng)] }); break;
        case 'int_packed': {
          const width = 1 + randInt(rng, 32);
          ops.push({ op, args: [width === 32 ? randU32(rng) : randU32(rng) % 2 ** width] });
          break;
        }
        case 'net_guid': {
          const shift = BigInt(randInt(rng, 64));
          ops.push({ op, args: [(BigInt(randU64Str(rng)) >> shift).toString()] });
          break;
        }
        case 'fvector_f64':
        case 'frotator_f64':
          ops.push({ op, args: [randF64Hex(rng), randF64Hex(rng), randF64Hex(rng)] });
          break;
        case 'raw_bits': {
          const len = 1 + randInt(rng, 6);
          ops.push({ op, args: [hex(randBytes(rng, len)), randInt(rng, len * 8 + 1)] });
          break;
        }
        default: throw new Error('unreachable');
      }
    }
    add(`random/${String(i).padStart(3, '0')}`, ops, rng() < 0.75);
  }
}

function buildBitCases() {
  const cases = [];
  const add = (name, ops, term) => cases.push(makeBitCase(name, ops, term));
  buildSingleOpCases(add);
  buildMixedCases(add);
  buildRandomCases(add);
  return cases;
}

// ---------------------------------------------------------------- bitstream: reader cases
// The Node writer has no SerializeInt/FString/FName encoder, so the inputs are
// built here from writer primitives and the Node BitReader is the oracle for
// value and bits_consumed.
function buildReaderCases() {
  const cases = [];
  const prefixWriter = (k) => {
    const w = new BitWriter();
    for (let i = 0; i < k; i++) w.writeBit((i + 1) & 1); // 1,0,1,0,... (non-byte-aligned start)
    return w;
  };

  // Exact reference for IntPacked: BigInt arithmetic, result mod 2^32, same 10-byte cap and
  // zero-fill past the end. Node accumulates in a double, so it can differ once the running
  // sum exceeds 2^53; no committed vector may depend on that rounding.
  function exactIntPacked(buf, numBits, bitPos) {
    const bitAt = (i) => (i < numBits ? (buf[i >> 3] >> (i & 7)) & 1 : 0);
    let value = 0n;
    let pos = bitPos;
    for (let count = 0; count < 10; count++) {
      let b = 0;
      for (let k = 0; k < 8; k++) b |= bitAt(pos + k) << k;
      pos += 8;
      value += BigInt((b >> 1) & 0x7f) << BigInt(7 * count);
      if (!(b & 1)) break;
    }
    return { value: Number(value & 0xffffffffn), pos };
  }

  function add(name, startBit, op, args, encode, run) {
    const w = prefixWriter(startBit);
    encode(w);
    const numBits = w.numBits();
    const buf = w.finalize(true);
    const r = new BitReader(buf);
    if (r.nbits !== numBits) throw new Error(`${name}: reader nbits ${r.nbits} != writer ${numBits}`);
    r.readBitsU(startBit);
    if (r.error) throw new Error(`${name}: prefix read failed`);
    const value = run(r);
    cases.push({
      name, op, args, start_bit: startBit, hex: hex(buf), num_bits: numBits,
      value, bits_consumed: r.pos - startBit, error: r.error,
    });
    if (op === 'int_packed' || (op === 'fname' && value.hardcoded)) {
      const exact = exactIntPacked(buf, numBits, startBit + (op === 'fname' ? 1 : 0));
      const node = op === 'fname' ? value.index : value;
      if (exact.value !== node) throw new Error(`${name}: Node IntPacked ${node} != exact mod 2^32 ${exact.value}`);
    }
    return value;
  }

  // int_wrapped (SerializeInt)
  const MAXES = [1, 2, 3, 5, 8, 16, 255, 256, 1000, 16384, 65536, 4294967295];
  for (const max of MAXES) {
    const vals = [...new Set([0, Math.floor(max / 2), max - 1])];
    for (const v of vals) {
      for (const start of [0, 3]) {
        const got = add(`int_wrapped/max${max}/v${v}/s${start}`, start, 'int_wrapped', [max],
          (w) => w._serializeIntWrapped(v, max), (r) => r.readIntWrapped(max));
        if (got !== v) throw new Error(`int_wrapped round trip failed max=${max} v=${v} got=${got}`);
      }
    }
  }
  add('int_wrapped/max5/writer_v7_out_of_range', 0, 'int_wrapped', [5],
    (w) => w._serializeIntWrapped(7, 5), (r) => r.readIntWrapped(5));
  add('int_wrapped/max0_reads_nothing', 0, 'int_wrapped', [0], () => {}, (r) => r.readIntWrapped(0));
  add('int_wrapped/past_end_sets_error', 0, 'int_wrapped', [256],
    (w) => w.writeBitsU(5, 3), (r) => r.readIntWrapped(256));

  // int_packed (SerializeIntPacked; the reader returns value >>> 0)
  for (const v of [0, 1, 127, 128, 255, 16383, 16384, 2097152, 268435456, 4294967295]) {
    for (const start of [0, 5]) {
      const got = add(`int_packed/${v}/s${start}`, start, 'int_packed', [],
        (w) => w.writeIntPacked(v), (r) => r.readIntPacked());
      if (got !== v) throw new Error(`int_packed round trip failed v=${v} got=${got}`);
    }
  }
  // The 5th group carries bits above bit 31; the Node reader truncates modulo 2^32.
  add('int_packed/high_bits_truncated_mod_2_32', 0, 'int_packed', [],
    (w) => w.writeBytes(Buffer.from([0xff, 0xff, 0xff, 0xff, 0x7e])), (r) => r.readIntPacked());
  // The continuation bit never clears: the reader stops after 10 bytes (the 10th still has
  // 'more' set). Only the low four groups carry data (1,2,3,4), so every running sum is exactly
  // representable and the value does not depend on double rounding; two trailing bytes stay
  // unread, which makes bits_consumed (80 of 96) prove the cap.
  add('int_packed/ten_byte_cap', 0, 'int_packed', [],
    (w) => w.writeBytes(Buffer.from([0x03, 0x05, 0x07, 0x09, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x03, 0x03])),
    (r) => r.readIntPacked());
  add('int_packed/truncated_input', 0, 'int_packed', [],
    (w) => w.writeBytes(Buffer.from([0x81])), (r) => r.readIntPacked());

  // fstring
  const writeAnsi = (w, s, withNul = true) => {
    const bytes = Buffer.from(s, 'latin1');
    w.writeUInt32LE((bytes.length + (withNul ? 1 : 0)) >>> 0);
    w.writeBytes(bytes);
    if (withNul) w.writeByte(0);
  };
  const writeUtf16 = (w, s, withNul = true) => {
    const bytes = Buffer.from(s, 'utf16le');
    w.writeUInt32LE((-(bytes.length / 2 + (withNul ? 1 : 0))) >>> 0);
    w.writeBytes(bytes);
    if (withNul) w.writeUInt16LE(0);
  };
  const fstr = (name, start, args, enc) => add(name, start, 'fstring', args, enc, (r) => r.readFString(...args));

  for (const start of [0, 1, 6]) {
    fstr(`fstring/ansi/hello/s${start}`, start, [], (w) => writeAnsi(w, 'Hello'));
    fstr(`fstring/ansi/empty_savenum0/s${start}`, start, [], (w) => w.writeUInt32LE(0));
    fstr(`fstring/utf16/merhaba/s${start}`, start, [], (w) => writeUtf16(w, 'Merhaba'));
    fstr(`fstring/utf16/turkish/s${start}`, start, [],
      (w) => writeUtf16(w, '\u015Ei\u015Fli \u00E7a\u011F\u0131rd\u0131 \u00F6\u00FC \u0130\u011E'));
  }
  fstr('fstring/ansi/latin1_high_bytes', 0, [], (w) => writeAnsi(w, 'caf\u00E9 \u00FF'));
  fstr('fstring/ansi/single_nul_only', 0, [], (w) => { w.writeUInt32LE(1); w.writeByte(0); });
  fstr('fstring/utf16/single_nul_only', 0, [], (w) => { w.writeUInt32LE((-1) >>> 0); w.writeUInt16LE(0); });
  fstr('fstring/ansi/no_terminating_nul', 0, [], (w) => writeAnsi(w, 'abc', false));
  fstr('fstring/utf16/no_terminating_nul', 0, [], (w) => writeUtf16(w, 'abc', false));
  fstr('fstring/ansi/embedded_nul_kept', 0, [], (w) => { w.writeUInt32LE(5); w.writeBytes(Buffer.from([0x61, 0, 0x62, 0x63, 0])); });
  fstr('fstring/ansi/at_limit_default_2048', 0, [], (w) => writeAnsi(w, 'x'.repeat(2047)));
  fstr('fstring/ansi/over_limit_default', 0, [], (w) => { w.writeUInt32LE(2049); });
  fstr('fstring/utf16/over_limit_default', 0, [], (w) => { w.writeUInt32LE((-2049) >>> 0); });
  fstr('fstring/ansi/custom_limit_ok', 0, [6], (w) => writeAnsi(w, 'Hello'));
  fstr('fstring/ansi/custom_limit_exceeded', 0, [5], (w) => writeAnsi(w, 'Hello'));
  fstr('fstring/utf16/savenum_int32_min', 0, [], (w) => w.writeUInt32LE(0x80000000));
  fstr('fstring/ansi/truncated_body', 0, [], (w) => { w.writeUInt32LE(10); w.writeBytes(Buffer.from('abc')); });

  // fname
  const fname = (name, start, enc) => add(name, start, 'fname', [], enc, (r) => r.readFName());
  for (const start of [0, 2]) {
    for (const idx of [0, 5, 127, 128, 300000]) {
      fname(`fname/hardcoded/${idx}/s${start}`, start, (w) => { w.writeBit(1); w.writeIntPacked(idx); });
    }
    fname(`fname/string/Actor_0/s${start}`, start, (w) => { w.writeBit(0); writeAnsi(w, 'Actor'); w.writeUInt32LE(0); });
    fname(`fname/string/Player_7/s${start}`, start, (w) => { w.writeBit(0); writeAnsi(w, 'Player'); w.writeUInt32LE(7); });
    fname(`fname/string_utf16/turkish_max_number/s${start}`, start,
      (w) => { w.writeBit(0); writeUtf16(w, '\u015Eehir'); w.writeUInt32LE(4294967295); });
  }
  fname('fname/string/empty_name', 0, (w) => { w.writeBit(0); w.writeUInt32LE(0); w.writeUInt32LE(3); });
  fname('fname/truncated_after_flag', 0, (w) => { w.writeBit(0); });
  return cases;
}

// ---------------------------------------------------------------- tcp cipher cases
// Nonce charset of the official server (catalog tcp.cipher.nonce_charset = upper-alphanumeric).
const NONCE_CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789';
const NONCE_LEN = 8;
const NONCE_FRAMES = 20;
// Synthetic payload lengths: every length up to two table rounds plus one (each value of
// len & 0xff twice, the table index wrapping), then large ones up to the u16 limit.
const SYNTHETIC_LENGTHS = [...Array.from({ length: 514 }, (_, i) => i), 1000, 4096, 16384, 65535];

function randomNonce(rng) {
  let s = '';
  for (let i = 0; i < NONCE_LEN; i++) s += NONCE_CHARS[randInt(rng, NONCE_CHARS.length)];
  return s;
}

function mainCipher(nonce, plaintext) {
  const table = tcpOracle.buildCipherTable(tcpOracle.MAIN_KEY32, Buffer.from(nonce, 'ascii'));
  return Buffer.from(tcpOracle.riseMixerWithTable(table, plaintext, plaintext.length));
}

// Every case is checked here: the mixer is its own inverse, and every nonce frame parses with the
// prototype's frame parser and decrypts to [0x79][0x02][u16le 8][nonce].
function buildCipherCases(records) {
  const rng = mulberry32(SEED ^ 0x54435043); // "TCPC"
  const cases = [];
  const addCase = (name, nonce, plaintext) => {
    const ciphertext = mainCipher(nonce, plaintext);
    if (!mainCipher(nonce, ciphertext).equals(plaintext)) throw new Error(`${name}: cipher is not an involution`);
    cases.push({ name, nonce, plaintext_hex: hex(plaintext), ciphertext_hex: hex(ciphertext) });
  };
  records.forEach((r, i) => addCase(`fixture/${String(i).padStart(4, '0')}`, randomNonce(rng), fromHex(r.payload_hex)));
  for (const len of SYNTHETIC_LENGTHS) addCase(`synthetic/len${len}`, randomNonce(rng), randBytes(rng, len));

  const nonceFrames = [];
  for (let i = 0; i < NONCE_FRAMES; i++) {
    const nonce = randomNonce(rng);
    const frame = Buffer.from(tcpOracle.build0x78LoginSubTunnel(Buffer.from(nonce, 'ascii')));
    const parsed = tcpOracle.tryParseFrame(frame);
    if (parsed.error || parsed.partial || parsed.consumed !== frame.length) throw new Error(`nonce frame ${i}: does not parse`);
    const body = tcpOracle.decryptSubCipher(parsed.payload.subarray(1));
    const expected = Buffer.concat([Buffer.from([0x79, 0x02, NONCE_LEN, 0x00]), Buffer.from(nonce, 'ascii')]);
    if (!Buffer.from(body).equals(expected)) throw new Error(`nonce frame ${i}: body does not decrypt to the nonce`);
    nonceFrames.push({ name: `nonce_frame/${String(i).padStart(2, '0')}`, nonce, frame_hex: hex(frame) });
  }
  return { cases, nonceFrames };
}

// ---------------------------------------------------------------- zlib cases
const TEXT_WORDS = ['the', 'rise', 'online', 'server', 'packet', 'zone', 'player', 'item', 'quest', 'guild',
  'merhaba', 'oyun', 'savas', 'b\u00fcy\u00fc', '\u015fehir', '\u00e7ant\u0131', 'g\u00fc\u00e7', 'ejderha',
  'sword', 'shield', 'potion', 'gold', 'level', 'experience', 'monster', 'castle', '12345', '0.75',
  '{"id":', '":"', '","', '}\n'];

function textLike(rng, len) {
  const parts = [];
  let bytes = 0;
  while (bytes < len) {
    const piece = pick(rng, TEXT_WORDS) + (rng() < 0.15 ? '\n' : ' ');
    parts.push(piece);
    bytes += Buffer.byteLength(piece);
  }
  return Buffer.from(parts.join(''), 'utf8').subarray(0, len);
}
function repetitive(rng, len) {
  const patLen = 1 + randInt(rng, 24);
  const pat = randBytes(rng, patLen);
  const b = Buffer.alloc(len);
  for (let i = 0; i < len; i++) b[i] = pat[i % patLen];
  return b;
}
function byteRuns(rng, len) {
  const b = Buffer.alloc(len);
  let i = 0;
  while (i < len) {
    const v = randInt(rng, 256);
    const n = 1 + randInt(rng, 300);
    for (let k = 0; k < n && i < len; k++) b[i++] = v;
  }
  return b;
}
function lowEntropy(rng, len, symbols) {
  const alphabet = randBytes(rng, symbols);
  const b = Buffer.alloc(len);
  for (let i = 0; i < len; i++) b[i] = alphabet[randInt(rng, symbols)];
  return b;
}
function structs(rng, len) {
  // Packed little-endian records (u16 id, u32 value, f32 coord, u8 flag) like game packets.
  const rec = Buffer.alloc(11);
  const parts = [];
  let total = 0;
  let id = randInt(rng, 60000);
  while (total < len) {
    rec.writeUInt16LE(id & 0xffff, 0);
    rec.writeUInt32LE(rng() < 0.5 ? randInt(rng, 1000) : randU32(rng), 2);
    rec.writeFloatLE((rng() - 0.5) * 20000, 6);
    rec.writeUInt8(randInt(rng, 4), 10);
    parts.push(Buffer.from(rec));
    total += rec.length;
    id += rng() < 0.7 ? 1 : randInt(rng, 40);
  }
  return Buffer.concat(parts).subarray(0, len);
}
function rampPattern(len) {
  const b = Buffer.alloc(len);
  for (let i = 0; i < len; i++) b[i] = (i * 7 + (i >> 8)) & 0xff;
  return b;
}
// The same 300-byte random block repeated at an exact distance (window-edge behavior).
function farMatch(rng, distance, total) {
  const block = randBytes(rng, 300);
  const filler = randBytes(rng, distance - 300);
  return Buffer.concat([block, filler, block, block]).subarray(0, total);
}

function buildZlibCases(frames, sanitizedInners) {
  const cases = [];
  const categories = new Map();
  const add = (category, name, input, expectedOutput) => {
    categories.set(category, (categories.get(category) || 0) + 1);
    cases.push({ name: `${category}/${name}`, input, expectedOutput });
  };
  const rng = mulberry32(SEED ^ 0x5a4c4942); // "ZLIB"

  add('basic', 'empty', Buffer.alloc(0));
  for (const n of [1, 100, 101, 4096, 65535]) {
    add('basic', `zeros_${n}`, Buffer.alloc(n));
    add('basic', `random_${n}`, randBytes(rng, n));
  }

  // sizes around deflate thresholds: 258 (MAX_MATCH), 16384 (lit_bufsize), 32768 (window), 65535
  const GRID = [2, 3, 4, 5, 6, 17, 255, 256, 257, 258, 259, 260, 261, 515, 516, 1000, 16383, 16384, 16385,
    32767, 32768, 32769, 65535, 65536];
  for (const n of GRID) {
    add('grid', `zeros_${n}`, Buffer.alloc(n));
    add('grid', `text_${n}`, textLike(rng, n));
    if (n <= 16385 || n === 65535) {
      add('grid', `repeat_${n}`, repetitive(rng, n));
      add('grid', `ramp_${n}`, rampPattern(n));
    }
    if (n <= 1000 || n === 32768 || n === 65535) add('grid', `random_${n}`, randBytes(rng, n));
  }

  for (let i = 0; i < 90; i++) add('structs', `s${i}`, structs(rng, 4 + randInt(rng, i < 60 ? 400 : 6000)));
  for (let i = 0; i < 70; i++) add('text', `t${i}`, textLike(rng, 10 + randInt(rng, i < 50 ? 2000 : 10000)));
  for (let i = 0; i < 40; i++) add('repetitive', `r${i}`, repetitive(rng, 50 + randInt(rng, 10000)));
  for (let i = 0; i < 30; i++) add('runs', `n${i}`, byteRuns(rng, 20 + randInt(rng, 12000)));
  for (let i = 0; i < 40; i++) add('low_entropy', `e${i}`, lowEntropy(rng, 20 + randInt(rng, 9000), 2 + randInt(rng, 14)));
  for (let i = 0; i < 40; i++) add('random', `x${i}`, randBytes(rng, 1 + randInt(rng, i < 30 ? 600 : 6000)));
  for (const d of [4096, 32000, 32767, 32768, 32769]) {
    add('distance', `d${d}`, farMatch(rng, d, 66000));
  }
  add('multiblock', 'text_70000', textLike(rng, 70000));
  add('multiblock', 'structs_70000', structs(rng, 70000));

  // pcap frames: the inner payloads come from the sanitized ro-pcap fixture (never from the raw
  // capture); the originals are inflated in memory only for the oracle check.
  const pcapOriginals = [];
  frames.forEach((f, idx) => {
    const compressed = fromHex(f.plaintext_hex).subarray(3); // skip opcode + u16 length
    const original = nodeZlib.inflateSync(compressed);
    pcapOriginals.push({ original, compressed });
    // Pair by position: a (pcap file, frame) pair is not unique in the capture (6 repeats), but
    // the fixture keeps the capture's order. The reference must still agree.
    const fixture = sanitizedInners[idx];
    const ref = `${f.pcap.split(/[/\\]/).pop()}#${f.frame}`;
    if (!fixture || fixture.ref !== ref) throw new Error(`frame ${f.frame} does not match the sanitized fixture at position ${idx}`);
    add('pcap', `frame_${String(f.frame).padStart(5, '0')}_n${String(idx).padStart(2, '0')}`, fixture.inner, fixture.compressed);
  });
  return { cases, categories, pcapOriginals };
}

// ---------------------------------------------------------------- main
function writeVectorFile(path, header, caseArrays) {
  // One case per line keeps diffs reviewable; the output is byte-deterministic.
  let text = '{\n' + header.map(([k, v]) => `  ${JSON.stringify(k)}: ${JSON.stringify(v)},\n`).join('');
  caseArrays.forEach(([key, arr], i) => {
    text += `  ${JSON.stringify(key)}: [\n${arr.map((c) => '    ' + JSON.stringify(c)).join(',\n')}\n  ]${i === caseArrays.length - 1 ? '' : ','}\n`;
  });
  text += '}\n';
  writeFileSync(path, text);
}

// Inner payloads of the 0x04 frames of the sanitized ro-pcap fixture, in capture order.
function readSanitizedInners() {
  const text = readFileSync(join(opts.fixtures, 'tcp-frames.jsonl'), 'utf8');
  const list = [];
  for (const line of text.split('\n').filter(Boolean)) {
    const r = JSON.parse(line);
    if (r.opcode !== 4) continue;
    const payload = fromHex(r.payload_hex);
    const compressed = payload.subarray(3);
    const inner = nodeZlib.inflateSync(compressed);
    if (payload.readUInt16LE(1) !== inner.length) throw new Error(`${r.source_ref}: length field is not the inflated length`);
    list.push({ ref: r.source_ref, inner, compressed });
  }
  return list;
}

function main() {
  const bitCases = buildBitCases();
  const readerCases = buildReaderCases();

  const framesPath = join(opts.poc, 'tests', 'pcap-golden', 'frames.jsonl');
  const frames = readFileSync(framesPath, 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l))
    .filter((f) => f.proto === 'TCP' && f.plain_opcode === 4);
  const sanitizedInners = readSanitizedInners();
  if (sanitizedInners.length !== frames.length) throw new Error('fixture and capture disagree on the number of compressed frames');
  const { cases, categories, pcapOriginals } = buildZlibCases(frames, sanitizedInners);

  // Self-check 1 (memory only): vanillaDeflate on the ORIGINAL payload reproduces the real server bytes.
  let pcapMatches = 0;
  for (const { original, compressed } of pcapOriginals) {
    if (Buffer.from(vanillaDeflate(original)).equals(compressed)) pcapMatches++;
  }
  console.log(`oracle vs real pcap frames: ${pcapMatches}/${pcapOriginals.length} byte-identical`);
  if (pcapOriginals.length !== 65 || pcapMatches !== 65) {
    console.error('FAIL: vanillaDeflate does not reproduce all 65 pcap frames');
    process.exit(1);
  }

  // Self-check 2: every output inflates back to its input with Node's own zlib, and for the pcap
  // cases the oracle output equals the compressed bytes of the ro-pcap fixture (the fixture was
  // compressed by ro-zlib, so this cross-checks ro-zlib against the Node oracle).
  let fixtureMatches = 0;
  const zlibCases = cases.map((c) => {
    const out = Buffer.from(vanillaDeflate(c.input));
    if (!nodeZlib.inflateSync(out).equals(c.input)) throw new Error(`${c.name}: output does not inflate to input`);
    if (c.expectedOutput) {
      if (!out.equals(c.expectedOutput)) throw new Error(`${c.name}: oracle output differs from the ro-pcap fixture`);
      fixtureMatches++;
    }
    return { name: c.name, input_hex: hex(c.input), output_hex: hex(out) };
  });
  console.log(`inflate round trip: ${zlibCases.length}/${zlibCases.length} ok`);
  console.log(`oracle vs ro-pcap fixture streams: ${fixtureMatches}/${pcapOriginals.length} byte-identical`);
  if (fixtureMatches !== 65) {
    console.error('FAIL: the oracle does not reproduce all 65 fixture streams');
    process.exit(1);
  }

  mkdirSync(opts.out, { recursive: true });
  writeVectorFile(join(opts.out, 'bitstream.json'), [
    ['build', BUILD],
    ['source', 'riseonlinepoc/server/components/zone-udp-server.js BitWriter'],
    ['reader_source', 'riseonlinepoc/server/components/zone-udp-server.js BitReader'],
  ], [['cases', bitCases], ['reader_cases', readerCases]]);
  writeVectorFile(join(opts.out, 'zlib.json'), [
    ['build', BUILD],
    ['source', 'zlib-deflate-1.3.1.js vanillaDeflate (compress2 level 6)'],
  ], [['cases', zlibCases]]);

  // TCP cipher: every plaintext payload of the sanitized fixture (no capture nonce is used; the
  // fixture's nonces are sanitized), the synthetic lengths and the nonce frames.
  const tcpRecords = readFileSync(join(opts.fixtures, 'tcp-frames.jsonl'), 'utf8').split('\n').filter(Boolean)
    .map((l) => JSON.parse(l));
  const mainKeyAscii = tcpOracle.MAIN_KEY32.toString('ascii');
  if (mainKeyAscii !== createHash('md5').update('Getlasterror() = 1042019').digest('hex')) {
    console.error('FAIL: the prototype main key is not the lower-case hex MD5 of the catalog string');
    process.exit(1);
  }
  const { cases: cipherCases, nonceFrames } = buildCipherCases(tcpRecords);
  writeVectorFile(join(opts.out, 'tcp-cipher.json'), [
    ['build', BUILD],
    ['source', 'riseonlinepoc/server/components/zone-tcp-server.js buildCipherTable + riseMixerWithTable (MAIN_KEY32), build0x78LoginSubTunnel'],
    ['main_key', mainKeyAscii],
  ], [['cases', cipherCases], ['nonce_frames', nonceFrames]]);

  console.log(`bitstream.json: ${bitCases.length} writer cases, ${readerCases.length} reader cases`);
  console.log(`zlib.json: ${zlibCases.length} cases`);
  for (const [cat, n] of categories) console.log(`  zlib ${cat}: ${n}`);
  const fixtureCipherCases = cipherCases.filter((c) => c.name.startsWith('fixture/')).length;
  console.log(`tcp-cipher.json: ${cipherCases.length} cases (${fixtureCipherCases} fixture, ${cipherCases.length - fixtureCipherCases} synthetic), ${nonceFrames.length} nonce frames`);
  if (fixtureCipherCases !== tcpRecords.length || tcpRecords.length < 948 || nonceFrames.length !== NONCE_FRAMES) {
    console.error('FAIL: tcp-cipher.json does not cover every fixture payload and 20 nonce frames');
    process.exit(1);
  }
  if (zlibCases.length < 432) {
    console.error('FAIL: fewer than 432 zlib cases');
    process.exit(1);
  }
}

main();
