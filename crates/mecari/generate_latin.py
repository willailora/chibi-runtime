# Ported to Rust via a static table from icu_transliterator_to_latin.cc.
# Copyright 2026 Google LLC, Apache-2.0.
"""Optional offline regeneration of src/data/latin.bin with Windows ICU.

This is not a build step. The non-ASCII filter is the intersection of
JapaneseTransliterator::Build's list and models-20261217's G2P vocabulary.
The table covers independent letters. Context-sensitive transliteration
can differ from ICU applied to an entire word.
"""
import ctypes as ct
from pathlib import Path
import struct

icu = ct.CDLL("icu.dll")
icu.utrans_openU.restype = ct.c_void_p
icu.u_charType.restype = ct.c_int8
error = ct.c_int32()
alphabet = "abcdefghijklmnopqrstuvwxyz'äèéëüöçřñ"
rules = "Latin; [^[a-zA-Z'äèéëüöçřñ]] Latin-ASCII; Lower"
trans = ct.c_void_p(icu.utrans_openU(rules, -1, 0, None, 0, None, ct.byref(error)))
if not trans or error.value > 0:
    raise RuntimeError(error.value)


def latin(c):
    if ord(c) < 128 or not 1 <= icu.u_charType(ord(c)) <= 5:
        return ""
    buf = ct.create_unicode_buffer(c, 128)
    length = ct.c_int32(1 + int(ord(c) > 0xFFFF))
    limit = ct.c_int32(length.value)
    icu.utrans_transUChars(trans, buf, ct.byref(length), len(buf), 0,
                          ct.byref(limit), ct.byref(error))
    if error.value > 0:
        raise RuntimeError(error.value)
    return "".join(x for x in buf.value if x in alphabet)


# Deduplicate 256-codepoint pages and intern the variable-length spellings.
pool = bytearray()
offsets = bytearray()
strings = {}
pages = {}
directory = bytearray()
for base in range(0, 0x110000, 256):
    page = bytearray()
    for cp in range(base, base + 256):
        text = latin(chr(cp))
        if text not in strings:
            strings[text] = len(strings)
            offsets += struct.pack("<I", len(pool))
            pool += text.encode("utf-8") + b"\0"
        page += struct.pack("<H", strings[text])
    index = pages.setdefault(bytes(page), len(pages))
    directory += struct.pack("<H", index)
icu.utrans_close(trans)
blocks = directory + b"".join(pages)
Path(__file__).with_name("src").joinpath("data/latin.bin").write_bytes(
    struct.pack("<II", len(blocks), len(offsets)) + blocks + offsets + pool
)

