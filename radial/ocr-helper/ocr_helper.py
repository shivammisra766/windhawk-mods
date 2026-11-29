"""Lookup OCR helper: reads a PNG over a named pipe, runs OCRia-nano-1, answers with JSON.

Started by the radial-switcher mod in an AppContainer (no network, no capabilities, read-only access to
D:\\lookup\\ocr), never by hand except for measurements (test_ocr.py). It is a pipe CLIENT: the mod creates
the pipe (\\\\.\\pipe\\lookup-ocr-<random per start>, ACL'd to the current user and this AppContainer only)
and passes its own process id; the helper refuses to talk to a server that is anyone else.

    pythonw ocr_helper.py --pipe lookup-ocr-<random> --server-pid <pid> --model-dir <dir>
                          --hashes <model.sha256> --idle-seconds <n>

Wire format (little-endian), one request at a time on one connection:
    request : b"OCR1" + uint32 length + PNG bytes
    response: uint32 length + UTF-8 JSON  {"ok":true,"text":...,"words":n,"ms":n,"nonlatin":bool}
                                          {"ok":false,"error":"..."}   (then the connection is closed)
Exit codes: 0 idle exit or pipe closed, 2 model hash mismatch, 3 model missing, 4 import failure,
5 pipe / server check failed, 6 warm-up failed.
"""
import argparse
import ctypes
import hashlib
import io
import json
import msvcrt
import os
import struct
import sys
import threading
import time
import warnings

MAX_PNG_BYTES = 4 * 1024 * 1024
MAX_SIDE = 4096
MAX_PIXELS = 12_000_000
MAX_TEXT_CHARS = 6000
MAGIC = b"OCR1"

EXIT_HASH, EXIT_NOMODEL, EXIT_IMPORT, EXIT_PIPE, EXIT_WARM = 2, 3, 4, 5, 6


def die(code, msg=""):
    # No console and no log file in the sandbox: the exit code is the message.
    os._exit(code)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            b = f.read(1 << 20)
            if not b:
                break
            h.update(b)
    return h.hexdigest()


def verify_model(model_dir, hashes_path):
    """Every file of the model folder must match model.sha256, and nothing may be missing or extra."""
    pkg = os.path.join(model_dir, "ocria-nano")
    if not os.path.isdir(pkg) or not os.path.isfile(hashes_path):
        die(EXIT_NOMODEL)
    want = {}
    with open(hashes_path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            digest, _, rel = line.partition("  ")
            if len(digest) != 64 or not rel:
                die(EXIT_HASH)
            want[rel.replace("/", "\\")] = digest.lower()
    if not want:
        die(EXIT_HASH)
    have = {}
    for root, _dirs, files in os.walk(pkg):
        for n in files:
            full = os.path.join(root, n)
            have[os.path.relpath(full, pkg)] = full
    if set(have) != set(want):
        die(EXIT_HASH)
    for rel, full in have.items():
        if sha256_file(full) != want[rel]:
            die(EXIT_HASH)


# ---------------------------------------------------------------- pipe client (ctypes, no extra modules)

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateFileW.restype = ctypes.c_void_p
k32.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p,
                            ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p]
k32.GetNamedPipeServerProcessId.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_uint32)]
k32.WaitNamedPipeW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32]

GENERIC_READ, GENERIC_WRITE = 0x80000000, 0x40000000
OPEN_EXISTING = 3
SECURITY_SQOS_PRESENT, SECURITY_IDENTIFICATION = 0x100000, 0x10000  # the server may not impersonate us
INVALID = ctypes.c_void_p(-1).value


def connect(pipe, server_pid, wait_ms=15000):
    path = "\\\\.\\pipe\\" + pipe
    deadline = time.time() + wait_ms / 1000
    h = INVALID
    while time.time() < deadline:
        h = k32.CreateFileW(path, GENERIC_READ | GENERIC_WRITE, 0, None, OPEN_EXISTING,
                            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, None)
        if h not in (None, INVALID):
            break
        k32.WaitNamedPipeW(path, 250)
        h = INVALID
    if h in (None, INVALID):
        die(EXIT_PIPE)
    pid = ctypes.c_uint32(0)
    if not k32.GetNamedPipeServerProcessId(ctypes.c_void_p(h), ctypes.byref(pid)) or pid.value != server_pid:
        die(EXIT_PIPE)
    return os.fdopen(msvcrt.open_osfhandle(h, os.O_RDWR | os.O_BINARY), "r+b", buffering=0)


def read_exact(f, n):
    out = bytearray()
    while len(out) < n:
        b = f.read(min(1 << 16, n - len(out)))
        if not b:
            raise EOFError
        out += b
    return bytes(out)


def send(f, obj):
    data = json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode("utf-8")  # the mod parses it by key
    f.write(struct.pack("<I", len(data)) + data)


# ---------------------------------------------------------------- the picture

def setup_pillow():
    from PIL import Image, ImageFile
    Image.MAX_IMAGE_PIXELS = MAX_PIXELS // 2 + 1  # Pillow errors at 2x this; warnings become errors below
    ImageFile.LOAD_TRUNCATED_IMAGES = False
    warnings.simplefilter("error", Image.DecompressionBombWarning)
    try:
        from PIL import PngImagePlugin
        PngImagePlugin.MAX_TEXT_CHUNK = 64 * 1024
        PngImagePlugin.MAX_TEXT_MEMORY = 256 * 1024
    except Exception:
        pass
    return Image


class Rejected(Exception):
    pass


def decode_png(Image, data):
    """PNG bytes -> RGB image, or Rejected. Pillow is limited to the PNG decoder."""
    if len(data) > MAX_PNG_BYTES:
        raise Rejected("too many bytes")
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise Rejected("not a PNG")
    try:
        im = Image.open(io.BytesIO(data), formats=["PNG"])
        w, h = im.size
        if w < 8 or h < 8 or w > MAX_SIDE or h > MAX_SIDE or w * h > MAX_PIXELS:
            raise Rejected("bad dimensions")
        im.load()
    except Rejected:
        raise
    except Exception as e:  # corrupt, truncated, bomb warning...
        raise Rejected("undecodable: " + type(e).__name__)
    if im.mode != "RGB":
        if im.mode in ("RGBA", "LA", "P"):
            im = im.convert("RGBA")
            bg = Image.new("RGB", im.size, (255, 255, 255))
            bg.paste(im, mask=im.split()[3])
            im = bg
        else:
            im = im.convert("RGB")
    return im


def to_pdf(im):
    """One page at 250 dpi (OCRia's default render density) holding the pixels 1:1. LiteParse only reads
    this file, which we wrote ourselves from decoded pixels: it never sees the sender's bytes."""
    b = io.BytesIO()
    im.save(b, "PDF", resolution=250.0)
    return b.getvalue()


def has_nonlatin(text):
    for ch in text:
        c = ord(ch)
        if c >= 0x0250 and ch.isalpha():
            return True
    return False


def make_parser(model_dir):
    os.environ["LITEPARSE_MODEL_DIR"] = model_dir
    from liteparse import LiteParse
    return LiteParse(ocr_backend="ocria-nano", output_format="text", quiet=True, num_workers=2)


def ocr(Image, parser, data):
    t0 = time.perf_counter()
    im = decode_png(Image, data)
    res = parser.parse(to_pdf(im))
    text = "\n".join(p.text for p in res.pages).strip()[:MAX_TEXT_CHARS]
    # "text" last: the mod reads the numbers before it, so text can never spoof them.
    return {"ok": True, "words": len(text.split()), "nonlatin": has_nonlatin(text),
            "ms": round((time.perf_counter() - t0) * 1000), "text": text}


# ---------------------------------------------------------------- main

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pipe", required=True)
    ap.add_argument("--server-pid", type=int, required=True)
    ap.add_argument("--model-dir", required=True)
    ap.add_argument("--hashes", required=True)
    ap.add_argument("--idle-seconds", type=int, default=120)
    a = ap.parse_args()
    if not a.pipe.startswith("lookup-ocr-") or "\\" in a.pipe or "/" in a.pipe:
        die(EXIT_PIPE)

    verify_model(a.model_dir, a.hashes)
    try:
        Image = setup_pillow()
        parser = make_parser(a.model_dir)
    except Exception:
        die(EXIT_IMPORT)

    # Warm up: loads the ONNX models, so the first real picture is as fast as the rest.
    try:
        warm = Image.new("RGB", (160, 48), (255, 255, 255))
        b = io.BytesIO()
        warm.save(b, "PNG")
        ocr(Image, parser, b.getvalue())
    except Exception:
        die(EXIT_WARM)

    f = connect(a.pipe, a.server_pid)
    state = {"last": time.time(), "busy": False}
    idle = max(10, a.idle_seconds)

    def watchdog():
        while True:
            time.sleep(2)
            if not state["busy"] and time.time() - state["last"] > idle:
                os._exit(0)

    threading.Thread(target=watchdog, daemon=True).start()
    send(f, {"ok": True, "ready": True})

    while True:
        try:
            head = read_exact(f, 8)
        except Exception:
            os._exit(0)  # the mod closed the pipe or is gone
        state["busy"] = True
        try:
            magic, n = head[:4], struct.unpack("<I", head[4:])[0]
            if magic != MAGIC or n > MAX_PNG_BYTES:
                send(f, {"ok": False, "error": "bad request"})
                os._exit(0)  # can't resync: drop the connection, the mod restarts us if it wants
            data = read_exact(f, n)
            try:
                out = ocr(Image, parser, data)
            except Rejected as e:
                out = {"ok": False, "error": str(e)}
            except Exception as e:
                out = {"ok": False, "error": "ocr failed: " + type(e).__name__}
            send(f, out)
        except Exception:
            os._exit(0)
        state["busy"] = False
        state["last"] = time.time()


if __name__ == "__main__":
    main()
