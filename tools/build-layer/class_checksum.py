"""Computes a class network checksum (G-P1-06, docs/phase-1/blockers.md) from its base's checksum and the replicated
properties the class adds, in declaration order.

    python tools/build-layer/class_checksum.py 0x295e1466 CurrentGateState:bool
    python tools/build-layer/class_checksum.py --unfold 0x3d06ca97 SpawnSSid:int32 IsNpcSleep:bool

`--unfold` goes the other way: the checksum of the base, from a class's checksum and the properties it owns (CRC-32 is
invertible byte by byte). CW-DOOR: AICharacter_C's checksum 0x5347882e is BP_NPC_Base_C's 0x3d06ca97 unfolded by the
two properties BP_NPC_Base_C owns, and BP_CastleDefenseWarInteractableDoor_C's 0x035597b1 is DoorStatus bool folded
onto it.

The engine's rule (UE 5.8.2 CoreNet.cpp, FClassNetCacheMgr): for every replicated property, its lower-case name,
its lower-case C++ type and its array dimension are folded into the checksum with FCrc::StrCrc32, which takes every
character as four bytes. Checked against the captured checksums: AActor 0x295e1466 with [BoxType uint8, OwnerID
FString, OwnerParty int32] gives DropBox_C's 0xd9acb8d3, and UActorComponent 0xcaaaee3e with [IsAway bool] gives
SocialSystemComponent_C's 0xa012a0a3 (run with --check).
"""

import sys

POLY = 0xEDB88320
TABLE = []
for i in range(256):
    c = i
    for _ in range(8):
        c = (c >> 1) ^ POLY if c & 1 else c >> 1
    TABLE.append(c)


def str_crc32(text, crc):
    crc = ~crc & 0xFFFFFFFF
    for ch in text:
        value = ord(ch)
        for _ in range(4):
            crc = (crc >> 8) ^ TABLE[(crc ^ value) & 0xFF]
            value >>= 8
    return ~crc & 0xFFFFFFFF


def fold(base, properties):
    crc = base
    for name, cpp_type, dim in properties:
        crc = str_crc32(name.lower(), crc)
        crc = str_crc32(cpp_type.lower(), crc)
        crc = str_crc32(str(dim), crc)
    return crc


TOP_BYTE = {entry >> 24: index for index, entry in enumerate(TABLE)}


def str_uncrc32(text, crc):
    """The checksum before `str_crc32(text, ...)` gave `crc`."""
    crc = ~crc & 0xFFFFFFFF
    data = []
    for ch in text:
        value = ord(ch)
        for _ in range(4):
            data.append(value & 0xFF)
            value >>= 8
    for byte in reversed(data):
        index = TOP_BYTE[crc >> 24]
        crc = (((crc ^ TABLE[index]) << 8) & 0xFFFFFFFF) | (index ^ byte)
    return ~crc & 0xFFFFFFFF


def unfold(checksum, properties):
    crc = checksum
    for name, cpp_type, dim in reversed(properties):
        crc = str_uncrc32(str(dim), crc)
        crc = str_uncrc32(cpp_type.lower(), crc)
        crc = str_uncrc32(name.lower(), crc)
    return crc


def parse(arg):
    parts = arg.split(":")
    return parts[0], parts[1], int(parts[2]) if len(parts) > 2 else 1


def check():
    actor, component = 0x295E1466, 0xCAAAEE3E
    cases = [
        (actor, [("BoxType", "uint8", 1), ("OwnerID", "FString", 1), ("OwnerParty", "int32", 1)], 0xD9ACB8D3),
        (component, [("IsAway", "bool", 1)], 0xA012A0A3),
    ]
    for base, properties, expected in cases:
        got = fold(base, properties)
        if got != expected:
            sys.exit(f"0x{got:08x} is not the captured 0x{expected:08x}")
        if unfold(expected, properties) != base:
            sys.exit(f"unfolding 0x{expected:08x} does not give 0x{base:08x}")
    npc = [("SpawnSSid", "int32", 1), ("IsNpcSleep", "bool", 1)]
    ai_character = unfold(0x3D06CA97, npc)
    door = fold(ai_character, [("DoorStatus", "bool", 1)])
    if (ai_character, door) != (0x5347882E, 0x035597B1):
        sys.exit(f"AICharacter_C 0x{ai_character:08x}, the door 0x{door:08x}")
    print("both captured checksums are reproduced and unfolded; AICharacter_C 0x5347882e, the door 0x035597b1")


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        check()
    elif sys.argv[1:2] == ["--unfold"] and len(sys.argv) > 3:
        print(f"0x{unfold(int(sys.argv[2], 16), [parse(a) for a in sys.argv[3:]]):08x}")
    elif len(sys.argv) < 3:
        sys.exit(__doc__)
    else:
        print(f"0x{fold(int(sys.argv[1], 16), [parse(a) for a in sys.argv[2:]]):08x}")
