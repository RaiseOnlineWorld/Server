"""Reference of the page cipher for the ro-gamedb tests: encrypts tiny.sqlite with the TEST key and prints the
sha256 of the result. The formulas are those of the peer's round 41 (KuGou KGMusicV3 / wxSQLite3 class), written
anew here; the test key is no client key.

    python reference_cipher.py
"""
import hashlib
import struct
import sys
from Crypto.Cipher import AES

TEST_KEY = b"ro-gamedb tests!"  # 16 bytes, made up for the tests
PAGE = 1024


def page_key(key, n):
    return hashlib.md5(key + struct.pack("<I", n) + struct.pack("<I", 0x546C4173)).digest()


def step(x):
    v = (x * 0x9EF4 - (x // 0xCE26) * 0x7FFFFF07) & 0xFFFFFFFF
    if v & 0x80000000:
        v = (v + 0x7FFFFF07) & 0xFFFFFFFF
    return v


def page_iv(n):
    x = (n + 1) & 0xFFFFFFFF
    m = b""
    for _ in range(4):
        x = step(x)
        m += struct.pack("<I", x)
    return hashlib.md5(m).digest()


def encrypt(plain, key):
    out = bytearray()
    for i in range(len(plain) // PAGE):
        n = i + 1
        p = plain[i * PAGE:(i + 1) * PAGE]
        if n == 1:
            c = AES.new(page_key(key, 1), AES.MODE_CBC, page_iv(1)).encrypt(p[16:])
            page = bytearray(PAGE)
            page[8:16] = c[0:8]
            page[16:24] = p[16:24]
            page[24:] = c[8:]
            out += page
        else:
            out += AES.new(page_key(key, n), AES.MODE_CBC, page_iv(n)).encrypt(p)
    return bytes(out)


data = open(sys.argv[1] if len(sys.argv) > 1 else "tiny.sqlite", "rb").read()
enc = encrypt(data, TEST_KEY)
print("sha256", hashlib.sha256(enc).hexdigest(), "bytes", len(enc))
print("page 2 iv", page_iv(2).hex(), "page 2 key", page_key(TEST_KEY, 2).hex())
