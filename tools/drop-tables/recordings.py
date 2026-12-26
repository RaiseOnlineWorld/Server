"""The recordings of the official server: where they lie, reading them once, and the cache.

Used by drop_stats.py and meant for other tools too: `sessions(paths, out)` gives every session of
drop_session.read_file, with duplicates and own-server sessions marked. Its result is cached by the
file's content and by the code that read it. A recording that is still being written is read from a copy.
Files of a recording that was interrupted are read as one, with a gap between them.
"""

import concurrent.futures
import ctypes
import hashlib
import json
import os
import re
import shutil
import sys
import tempfile
import time
import tomllib
from pathlib import Path

import drop_rates
from layouts import ROOT

HERE = Path(__file__).resolve().parent
PROTOTYPE = Path(os.environ.get("RO_RECORDINGS", "C:/riseonlinepoc"))
FOLDERS = ("captures", "logs/pcap", "pcap")
KEYS = "session-keys"  # never opened, never listed
READERS = ("zone_udp.py", "zone_tcp.py", "zone_state.py", "layouts.py", "drop_tables.py",
           "drop_session.py", "drop_other.py", "masking.py")
STILL_WRITTEN = 600  # s since the last change: read a copy
BELOW_NORMAL = 0x4000
# Copies of traffic that other files hold: a safety copy, and joined files (which hide where the gap was).
LEFT_OUT = re.compile(r"official-drop-backup-|.*-MERGED\.")
STARTED = time.time()


def quiet():
    """The lowest useful priority: the user plays on this PC."""
    if os.name == "nt":
        ctypes.windll.kernel32.SetPriorityClass(ctypes.windll.kernel32.GetCurrentProcess(), BELOW_NORMAL)


def reader_version():
    """The hash of everything that decides how a file is read."""
    h = hashlib.sha256()
    paths = [HERE / n for n in READERS] + sorted((HERE / "builds").glob("*.toml"))
    paths += sorted((ROOT / "catalog/udp").rglob("*.toml")) + sorted((ROOT / "catalog/tcp").rglob("*.toml"))
    paths += sorted((ROOT / "catalog/builds").rglob("*.toml"))
    for path in paths:
        h.update(path.name.encode() + b"\0" + path.read_bytes())
    return h.hexdigest()[:16]


def content_hash(path):
    """The hash of a file; remembered by size and time of change, so an unchanged file is not read again."""
    stat, memory = Path(path).stat(), HERE / "out" / "hashes.json"
    known = json.loads(memory.read_text(encoding="utf8")) if memory.is_file() else {}
    key = "%s|%d|%d" % (Path(path).resolve().as_posix(), stat.st_size, stat.st_mtime_ns)
    if key not in known:
        known[key] = file_hash(path)
        memory.parent.mkdir(exist_ok=True)
        part = memory.with_suffix(".part")
        part.write_text(json.dumps(known, indent=0), encoding="utf8")
        part.replace(memory)
    return known[key]


def in_use(path):
    """Whether another program has the file open: dumpcap keeps the file it writes open. Nothing is changed:
    the question is an opening that shares with nobody and is given back at once."""
    if os.name != "nt":
        return time.time() - path.stat().st_mtime < 120
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.restype = ctypes.c_void_p
    kernel.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p, ctypes.c_uint32,
                                   ctypes.c_uint32, ctypes.c_void_p]
    kernel.CloseHandle.argtypes = [ctypes.c_void_p]
    generic_read, open_existing, sharing_violation = 0x80000000, 3, 32
    handle = kernel.CreateFileW(str(path), generic_read, 0, None, open_existing, 0, None)
    if handle == ctypes.c_void_p(-1).value:
        return ctypes.get_last_error() == sharing_violation
    kernel.CloseHandle(handle)
    return False


def whole(series):
    """(the recordings without the files that are still being written, those files)."""
    done, open_ = [], []
    for paths in series:
        ready = []
        for p in paths:
            (open_ if in_use(p) else ready).append(p)
        if ready:
            done.append(tuple(ready))
    return done, open_


def file_hash(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            h.update(block)
    return h.hexdigest()


def recordings():
    out = []
    for folder in FOLDERS:
        for path in sorted((PROTOTYPE / folder).glob("*.pcap*")):
            if KEYS not in path.name and not LEFT_OUT.match(path.name) and path.is_file():
                out.append(path)
    return joined(out)


def joined(paths):
    """Files of one recording that was stopped and went on: the same name up to dumpcap's number and time."""
    series = {}
    for path in paths:
        m = re.fullmatch(r"(.+)_\d{5}_(\d{14})\.pcap(ng)?", path.name)
        series.setdefault((path.parent, m[1]) if m else (path,), []).append((m[2] if m else "", path))
    return [tuple(p for _, p in sorted(parts)) for parts in series.values()]


def peak_mb():
    """The most memory this process has held."""
    class Counters(ctypes.Structure):
        _fields_ = [("cb", ctypes.c_uint32), ("faults", ctypes.c_uint32)] + [
            (n, ctypes.c_size_t) for n in ("peak", "now", "a", "b", "c", "d", "pagefile", "peak_pagefile")]
    if os.name != "nt":
        import resource
        return resource.getrusage(resource.RUSAGE_SELF).ru_maxrss // 1024
    c, kernel = Counters(cb=ctypes.sizeof(Counters)), ctypes.windll.kernel32
    kernel.GetCurrentProcess.restype = ctypes.c_void_p
    kernel.K32GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint32]
    kernel.K32GetProcessMemoryInfo(kernel.GetCurrentProcess(), ctypes.byref(c), c.cb)
    return c.peak >> 20


def read_one(paths, copy, cache):
    """Reads one recording into its cache entry; runs in a process of its own, so its memory goes back."""
    quiet()
    from drop_session import read_file

    started = time.time()
    with tempfile.TemporaryDirectory() as folder:
        parts = [Path(shutil.copy(p, Path(folder) / p.name)) if copy else p for p in paths]
        result = read_file(parts)
    result.update(seconds=round(time.time() - started, 1), peak_mb=peak_mb())
    part = Path(str(cache) + ".part")
    part.write_text(json.dumps(result), encoding="utf8")
    part.replace(cache)


def load(series, out, fresh):
    """The summaries of the recordings (tuples of files), in order; reads what the cache does not have,
    one recording at a time."""
    folder = out / "cache"
    folder.mkdir(parents=True, exist_ok=True)
    version, files, owner, read = reader_version(), [], {}, 0
    for paths in series:
        name = paths[0].name + (" + %d more" % (len(paths) - 1) if len(paths) > 1 else "")
        whole = hashlib.sha256("".join(map(content_hash, paths)).encode()).hexdigest()
        entry = {"name": name}
        files.append(entry)
        if whole in owner:
            entry["same_as"] = owner[whole]
            continue
        owner[whole] = name
        cache = folder / ("%s-%s.json" % (whole[:32], version))
        if fresh or not cache.is_file():
            copy = any(time.time() - p.stat().st_mtime < STILL_WRITTEN for p in paths)
            with concurrent.futures.ProcessPoolExecutor(max_workers=1) as pool:
                pool.submit(read_one, paths, copy, cache).result()
            read += 1
        entry.update(json.loads(cache.read_text(encoding="utf8")))
        if read and cache.stat().st_mtime > STARTED:
            print("%s: %.0f s, %d MB" % (name, entry["seconds"], entry["peak_mb"]), file=sys.stderr)
    return files, read


def check_reasons(files):
    """The vacuum guard: a file without a session, or a session that is not counted, says why."""
    silent = [f["name"] for f in files if "same_as" not in f and not f["sessions"] and not f["notes"]]
    silent += [f["name"] for f in files for s in f.get("sessions", []) if not s["counted"] and not s.get("why")]
    if silent:
        raise SystemExit("no session and no reason: %s" % ", ".join(silent))


def hand_kept(sessions):
    """sessions.toml fills in what the traffic does not say; it never overrides the traffic."""
    with open(HERE / "sessions.toml", "rb") as f:
        rows = tomllib.load(f).get("session", [])
    for row in rows:
        for s in sessions:
            if s["counted"] and s["start"] == row["start"] and s["premium"] is None:
                s["premium"], s["premium_by"] = row["premium_type"], "sessions.toml"
    for s in sessions:
        if s["counted"]:
            s.setdefault("premium_by", "traffic" if s["premium"] is not None else "unknown")


def evaluate(files):
    """All sessions with their numbers; duplicates and own-server sessions are marked, not dropped."""
    sessions = []
    for f in files:
        for number, s in enumerate(f.get("sessions", [])):
            sessions.append({**s, "file": f["name"], "number": number, "id": "%s #%d" % (f["name"], number)})
    drop_rates.dedupe(sessions)
    hand_kept(sessions)
    return sessions
