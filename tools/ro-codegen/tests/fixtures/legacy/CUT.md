# How the legacy fixtures were cut

Both files are unchanged excerpts of the real sources in the Node prototype repository
(`C:/riseonlinepoc`, read-only). No record was edited. The TCP layouts were chosen so that they
carry no player data and no secret (R-SEC-1): no name, account or actor id, key, token, address or
coordinate. They do carry observations from the captures that describe the wire shape, not a
player:

- `pcapFrameExamples` (kept with every other key): references `<capture>#<frame number>`, no bytes.
- In `evidence`: payload lengths and flag bytes of 0x02 (`pcap 0x1f (31 B, flags 0x23)`), inflated
  lengths of 0x04 (`pcap values 4374,5662,…`) and the zlib header `78 9c`, the two bytes `05 01` of a
  0x05/01 frame with its frame number, and the 0x12 weight values (also in `semantic`), which are
  game data.

The converter imports none of these: `pcapFrameExamples` is not read, and the clauses that cite a
capture are dropped from every imported text (`src/legacy/text.rs`), which the tests check with the
secret guard.

Run from this directory with Python 3.11 (`python -I`):

```python
import json

# tcp-field-matrix-sample.json: 13 of the 143 layouts, every key of a layout kept.
d = json.load(open('C:/riseonlinepoc/data/tcp-field-matrix.json', encoding='utf-8'))
want = {('0x02', None, 'c2s'), ('0x03', '0x01', 'c2s'), ('0x04', None, 's2c'),
        ('0x05', '0x01', 'c2s'), ('0x05', '0x02', 's2c'), ('0x05', '0x03', 's2c'),
        ('0x06', None, 's2c'), ('0x12', None, 's2c'), ('0x33', None, 'c2s'),
        ('0x33', None, 's2c'), ('0x41', '0x01', 'c2s'), ('0x15', '0x01', 's2c')}
out = {'generatedBy': d['generatedBy'], 'source': d['source'],
       'opcodes': [o for o in d['opcodes'] if (o['opcode'], o['subOp'], o['direction']) in want]}
open('tcp-field-matrix-sample.json', 'w', encoding='utf-8', newline='\n').write(
    json.dumps(out, indent=1, ensure_ascii=False) + '\n')

# dump-enums-sample.jsonl: the enum records with these names (EAudioType and ESystemMessageType
# exist twice, once native and once as a blueprint enum) and, as the fourth line, the shortest
# record of another kind than enum or meta, which the converter must skip.
names = {'AuthorityTypes', 'EAudioType', 'ESystemMessageType', 'PlayerResHpType', 'PremiumType',
         'EInterpCurveMode', 'EBTFlowAbortMode'}
lines, other = [], None
for l in open('C:/riseonlinepoc/docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl',
              encoding='utf-8'):
    r = json.loads(l)
    if r.get('kind') == 'enum' and r['name'] in names:
        lines.append(l.rstrip('\n'))
    elif r.get('kind') not in ('enum', 'meta') and (other is None or len(l) < len(other)):
        other = l.rstrip('\n')
lines.insert(3, other)
open('dump-enums-sample.jsonl', 'w', encoding='utf-8', newline='\n').write('\n'.join(lines) + '\n')
```

The Dorion frames used for the Phase 1 marker are not cut into a fixture: they contain player data.
The tests build their frames in code from synthetic values instead.
