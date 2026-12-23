# How the UDP legacy fixtures were cut

Excerpts of the real sources in the Node prototype repository (`C:/riseonlinepoc`, read-only) and of
`catalog/enums`. They carry no player data and no secret (R-SEC-1): no account, character or actor
id, key, token, address or position. Edits against the sources, all listed in the script:

- `class-net-field-tables-sample.json`: `MerchantProxyLite_C` whole; of `ModularPlayerCharacter_C`
  and `MMOPlayerController_C` only the RPC fields named in the script; three structs.
- `c2s-rpc-registry-sample.json`: the kept c2s RPCs without `examples` (decoded captured payloads).
- `rpc-value-matrix-sample.json`: two catalog entries without `pcapValues`, one resolver entry.
- `dump-udp-sample.jsonl`: struct records unchanged; class records without `props` and `funcs` (only
  the path is read from them in the sample).
- `sdk-udp-sample.h`: the blocks of the kept structs; `nmt-wire-formats-sample.md`: the message
  table of the document only.
- `enums/`: the catalog enum records the samples name, unchanged, in their catalog files
  (`blueprint.toml` decides native or blueprint).

The NMT corpus, the channel map, the static actor table and `pc-rpc-sequence.md` are not cut: the
corpus holds the login of a real account and the others capture values. The tests build them in
code from synthetic values.

Run from this directory with Python 3.12 (`python -I cut_udp.py .`, then `python -I cut_enums.py .`):

```python
import json, sys
SRC = 'C:/riseonlinepoc'
OUT = sys.argv[1]

def dump(name, obj):
    open(f'{OUT}/{name}', 'w', encoding='utf-8', newline='\n').write(
        json.dumps(obj, indent=1, ensure_ascii=False) + '\n')

# class-net-field-tables-sample.json: MerchantProxyLite_C whole; of ModularPlayerCharacter_C and
# MMOPlayerController_C the RPC fields named below; the structs those use.
d = json.load(open(f'{SRC}/data/class-net-field-tables.json', encoding='utf-8'))
keep = {
    'ModularPlayerCharacter_C': {'SendServerTradeTarget', 'ClinetTradeItemlerVerildi', 'ServerHideHelmet',
                                 'Client_JewelryUpgradeResult', 'ServerTradeGold', 'GetServerQuest',
                                 'ChangeAbilty', 'ClinetBagProcess'},
    'MMOPlayerController_C': {'ClientSetHUD', 'ServerAcknowledgePossession', 'ClientTravelInternal',
                              'ClientRestart', 'ClientCapBandwidth'},
}
classes = {'MerchantProxyLite_C': d['classes']['MerchantProxyLite_C']}
for cls, names in keep.items():
    c = d['classes'][cls]
    classes[cls] = {'chain': c['chain'], 'maxIndex': c['maxIndex'],
                    'fields': [f for f in c['fields'] if f['name'] in names]}
structs = {k: d['structs'][k] for k in ('InventorySlotInfo', 'ItemRuinSlot', 'Guid')}
dump('class-net-field-tables-sample.json',
     {'_source': d['_source'], '_doc': d['_doc'], 'classes': classes, 'structs': structs})

# replayout-cmd-tables-sample.json: the table of MerchantProxyLite_C.
d = json.load(open(f'{SRC}/data/replayout-cmd-tables.json', encoding='utf-8'))
dump('replayout-cmd-tables-sample.json',
     {'_meta': d['_meta'], 'classes': {'MerchantProxyLite_C': d['classes']['MerchantProxyLite_C']}})

# handle-value-matrix-sample.json: the handles of MerchantProxyLite_C.
d = json.load(open(f'{SRC}/data/handle-value-matrix.json', encoding='utf-8'))
dump('handle-value-matrix-sample.json',
     {k: d[k] for k in ('handleSpace', 'generated_by', 'tapeGrammar', 'categories')} |
     {'classes': {'MerchantProxyLite_C': d['classes']['MerchantProxyLite_C']}})

# rpc-param-types-live-sample.json: the entries of the kept RPCs.
d = json.load(open(f'{SRC}/data/rpc-param-types-live.json', encoding='utf-8'))
names = set().union(*keep.values())
dump('rpc-param-types-live-sample.json', {k: v for k, v in d.items() if k.split('.')[1] in names})

# c2s-rpc-registry-sample.json: the kept c2s RPCs without `examples` (decoded captured payloads).
d = json.load(open(f'{SRC}/data/c2s-rpc-registry.json', encoding='utf-8'))
rpcs = [{k: v for k, v in r.items() if k != 'examples'} for r in d['rpcs'] if r['name'] in keep.get(r['class'], ())]
dump('c2s-rpc-registry-sample.json', {'generated_by': d['generated_by'], 'note': d['note'], 'rpcs': rpcs})

# rpc-value-matrix-sample.json: catalog entries of ClientCapBandwidth and ClientSetHUD without
# `pcapValues`, and the resolver entry of ClientCapBandwidth.
d = json.load(open(f'{SRC}/data/rpc-value-matrix.json', encoding='utf-8'))
cat = {}
for key in ('MMOPlayerController_C.ClientCapBandwidth', 'MMOPlayerController_C.ClientSetHUD'):
    r = dict(d['catalog']['rpcs'][key])
    r['params'] = [{k: v for k, v in p.items() if k != 'pcapValues'} for p in r['params']]
    cat[key] = r
dump('rpc-value-matrix-sample.json',
     {'_doc': d['_doc'],
      'rpcs': {'MMOPlayerController_C.ClientCapBandwidth': d['rpcs']['MMOPlayerController_C.ClientCapBandwidth']},
      'catalog': {'_doc': d['catalog']['_doc'], 'rpcs': cat, 'enums': {}}})

# dump-udp-sample.jsonl: the class and struct records the samples name, from the UE5CEDumper dump.
want = {'MerchantProxyLite_C', 'ModularPlayerCharacter_C', 'MMOPlayerController_C', 'PazarPreview',
        'ItemRuinSlot', 'RuinSlotDetails', 'InventorySlotInfo', 'Guid', 'BingoEventRowData'}
lines = []
for l in open(f'{SRC}/docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl', encoding='utf-8'):
    if '"kind": "enum"' in l[:30]:
        continue
    r = json.loads(l)
    if r.get('kind') in ('class', 'struct') and r['name'] in want:
        if r['kind'] == 'class':
            r = {k: v for k, v in r.items() if k not in ('props', 'funcs')} | {'props': [], 'funcs': []}
            lines.append(json.dumps(r, ensure_ascii=False))
        else:
            lines.append(l.rstrip('\n'))
open(f'{OUT}/dump-udp-sample.jsonl', 'w', encoding='utf-8', newline='\n').write('\n'.join(lines) + '\n')

# sdk-udp-sample.h: the SDK blocks of the kept structs.
text = open(f'{SRC}/docs/RiseOnline-Win64-Shipping_SDK-Ingame.h', encoding='utf-8').read().split('\n')
out = []
for i, line in enumerate(text):
    for s in ('PazarPreview', 'ItemRuinSlot', 'RuinSlotDetails', 'InventorySlotInfo', 'Guid', 'BingoEventRowData'):
        if line == f'struct {s}' or line.startswith(f'struct {s} :'):
            j = i
            while not text[j].startswith('};'):
                j += 1
            out.extend(text[i - 1:j + 1] + [''])
open(f'{OUT}/sdk-udp-sample.h', 'w', encoding='utf-8', newline='\n').write('\n'.join(out))

# nmt-wire-formats-sample.md: the message table of the document.
md = open(f'{SRC}/docs/nmt-wire-formats.md', encoding='utf-8').read().split('\n')
table = [l for l in md if l.startswith('|')]
open(f'{OUT}/nmt-wire-formats-sample.md', 'w', encoding='utf-8', newline='\n').write('\n'.join(table) + '\n')
```

```python
import json, re, sys, os, glob
OUT = sys.argv[1]
CAT = 'C:/rizeonline/.superpowers/wt/task-9/catalog/enums'
need = set()
d = json.load(open(f'{OUT}/class-net-field-tables-sample.json', encoding='utf-8'))
for c in d['classes'].values():
    for f in c['fields']:
        for p in f.get('params', []):
            if p.get('enum'): need.add(p['enum'])
for v in json.load(open(f'{OUT}/rpc-param-types-live-sample.json', encoding='utf-8')).values():
    if v.get('enum'): need.add(v['enum'])
for c in json.load(open(f'{OUT}/replayout-cmd-tables-sample.json', encoding='utf-8'))['classes'].values():
    for x in c['cmds']:
        if x.get('enum'): need.add(x['enum'])
for l in open(f'{OUT}/dump-udp-sample.jsonl', encoding='utf-8'):
    for p in json.loads(l).get('props', []):
        if p.get('enum'): need.add(p['enum'])
need.add('ESystemMessageType')
need.add('ETravelType')  # param_type row of udp-fixes.toml
print(sorted(need))
for path in glob.glob(f'{CAT}/**/*.toml', recursive=True):
    text = open(path, encoding='utf-8').read()
    blocks = text.split('\n[[enum]]\n')
    keep = []
    for b in blocks[1:]:
        m = re.search(r'^name = "([^"]+)"', b, re.M)
        c = re.search(r'^client_name = "([^"]+)"', b, re.M)
        if m.group(1) in need or (c and c.group(1) in need):
            keep.append('[[enum]]\n' + b.rstrip('\n') + '\n')
    if keep:
        rel = os.path.relpath(path, CAT).replace(os.sep, "/")
        dst = f'{OUT}/enums/{rel}'
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        open(dst, 'w', encoding='utf-8', newline='\n').write(
            '# Records of catalog/enums used by the UDP samples, unchanged.\n\n' + '\n'.join(keep))
        print(rel, len(keep))

```
