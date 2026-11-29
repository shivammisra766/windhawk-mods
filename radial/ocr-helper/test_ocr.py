"""Measures the OCR helper: latency and words found per sample picture.

    python test_ocr.py [--mode plain|sandbox|both] [--runs 5] [--samples D:\\lookup\\ocr\\test\\samples]

Plays the mod's part: makes the samples (make_samples.py), creates the pipe with the same DACL the mod uses
(current user + the AppContainer only), launches D:\\lookup\\ocr\\helper\\ocr_helper.py and sends PNGs.
  plain   - normal process (what the helper does when started by hand)
  sandbox - AppContainer 'RadialLookupOcr' (derived SID, no profile created), no capabilities, in a job
            object (kill on close, 2 processes, 2 GB, no UI access) - the same launch the mod does.
            Needs install-ocr.ps1 step 6 (read ACL for the AppContainer SID) to have run.
Also runs the hostile-input checks (bad magic, oversize, non-PNG, decompression bomb, wrong server pid).
Writes D:\\lookup\\ocr\\test\\results.json and prints a table. Run it with the helper's own interpreter:
    D:\\lookup\\ocr\\venv\\Scripts\\python.exe -I test_ocr.py
"""
import argparse
import ctypes
import ctypes.wintypes as wt
import io
import json
import os
import secrets
import struct
import subprocess
import sys
import threading
import time

ROOT = r"D:\lookup\ocr"
VPY = ROOT + r"\venv\Scripts\python.exe"
HELPER = ROOT + r"\helper\ocr_helper.py"
HASHES = ROOT + r"\model.sha256"
MODELS = ROOT + r"\models"
AC_NAME = os.environ.get("OCR_TEST_AC_NAME", "RadialLookupOcr")  # override: use an existing package profile (see OCR-HANDOFF.md)

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
adv = ctypes.WinDLL("advapi32", use_last_error=True)
userenv = ctypes.WinDLL("userenv", use_last_error=True)
V = ctypes.c_void_p

k32.CreateNamedPipeW.restype = V
k32.CreateNamedPipeW.argtypes = [ctypes.c_wchar_p, wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD, wt.DWORD, V]
k32.ConnectNamedPipe.argtypes = [V, V]
k32.ReadFile.argtypes = [V, V, wt.DWORD, ctypes.POINTER(wt.DWORD), V]
k32.WriteFile.argtypes = [V, V, wt.DWORD, ctypes.POINTER(wt.DWORD), V]
k32.CloseHandle.argtypes = [V]
k32.CreateJobObjectW.restype = V
k32.CreateJobObjectW.argtypes = [V, ctypes.c_wchar_p]
k32.SetInformationJobObject.argtypes = [V, ctypes.c_int, V, wt.DWORD]
k32.AssignProcessToJobObject.argtypes = [V, V]
k32.ResumeThread.argtypes = [V]
k32.TerminateProcess.argtypes = [V, wt.UINT]
k32.GetExitCodeProcess.argtypes = [V, ctypes.POINTER(wt.DWORD)]
k32.WaitForSingleObject.argtypes = [V, wt.DWORD]
k32.InitializeProcThreadAttributeList.argtypes = [V, wt.DWORD, wt.DWORD, ctypes.POINTER(ctypes.c_size_t)]
k32.UpdateProcThreadAttribute.argtypes = [V, wt.DWORD, ctypes.c_size_t, V, ctypes.c_size_t, V, V]
adv.ConvertStringSidToSidW.argtypes = [ctypes.c_wchar_p, ctypes.POINTER(V)]
adv.ConvertSidToStringSidW.argtypes = [V, ctypes.POINTER(ctypes.c_wchar_p)]
adv.ConvertStringSecurityDescriptorToSecurityDescriptorW.argtypes = [ctypes.c_wchar_p, wt.DWORD, ctypes.POINTER(V), V]
userenv.DeriveAppContainerSidFromAppContainerName.argtypes = [ctypes.c_wchar_p, ctypes.POINTER(V)]


def ensure_profile():
    """Creates the AppContainer profile (what the mod does on first use). HKCU + a folder under
    %LOCALAPPDATA%\Packages, no elevation; harmless if it exists."""
    userenv.CreateAppContainerProfile.argtypes = [ctypes.c_wchar_p, ctypes.c_wchar_p, ctypes.c_wchar_p, V, wt.DWORD,
                                                  ctypes.POINTER(V)]
    sid = V()
    hr = userenv.CreateAppContainerProfile(AC_NAME, "Lookup OCR", "Reads the text in pictures for Lookup", None, 0,
                                           ctypes.byref(sid))
    print("CreateAppContainerProfile(%s): 0x%08X%s" % (AC_NAME, hr & 0xFFFFFFFF,
                                                       " (already exists)" if (hr & 0xFFFFFFFF) == 0x800700B7 else ""))


def user_sid():
    out = subprocess.check_output(["whoami", "/user", "/fo", "csv", "/nh"], text=True)
    return out.strip().split(",")[1].strip('"')


def ac_sid_string():
    sid = V()
    if userenv.DeriveAppContainerSidFromAppContainerName(AC_NAME, ctypes.byref(sid)) != 0:
        raise OSError("DeriveAppContainerSid failed")
    s = ctypes.c_wchar_p()
    adv.ConvertSidToStringSidW(sid, ctypes.byref(s))
    return s.value, sid


class SA(ctypes.Structure):
    _fields_ = [("nLength", wt.DWORD), ("lpSecurityDescriptor", V), ("bInheritHandle", wt.BOOL)]


def make_pipe(name, with_ac):
    """The pipe the mod creates: only this user (and the one AppContainer) may connect."""
    sddl = "D:(A;;GA;;;%s)" % user_sid()
    if with_ac:
        sddl += "(A;;GA;;;%s)" % ac_sid_string()[0]
    sd = V()
    if not adv.ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, 1, ctypes.byref(sd), None):
        raise OSError("sddl")
    sa = SA(ctypes.sizeof(SA), sd, False)
    PIPE_ACCESS_DUPLEX, FIRST = 3, 0x00080000
    h = k32.CreateNamedPipeW("\\\\.\\pipe\\" + name, PIPE_ACCESS_DUPLEX | FIRST,
                             0 | 0 | 8,  # byte mode, blocking, PIPE_REJECT_REMOTE_CLIENTS
                             1, 1 << 16, 1 << 16, 0, ctypes.byref(sa))
    if h in (None, V(-1).value):
        raise OSError("CreateNamedPipe failed %d" % ctypes.get_last_error())
    return h


class Proc:
    def __init__(self, handle, thread=None, job=None, popen=None):
        self.handle, self.thread, self.job, self.popen = handle, thread, job, popen

    def exit_code(self):
        if self.popen:
            return self.popen.poll()
        c = wt.DWORD()
        k32.GetExitCodeProcess(self.handle, ctypes.byref(c))
        return None if c.value == 259 else c.value

    def kill(self):
        if self.popen:
            self.popen.kill()
        elif self.job:
            k32.CloseHandle(self.job)  # kill on close
            self.job = None


def args_for(pipe, server_pid, idle):
    return ["-I", HELPER, "--pipe", pipe, "--server-pid", str(server_pid), "--model-dir", MODELS,
            "--hashes", HASHES, "--idle-seconds", str(idle)]


def launch_plain(pipe, idle, server_pid=None):
    return Proc(None, popen=subprocess.Popen([VPY] + args_for(pipe, server_pid or os.getpid(), idle),
                                             creationflags=0x08000000, cwd=ROOT))


class SECURITY_CAPABILITIES(ctypes.Structure):
    _fields_ = [("AppContainerSid", V), ("Capabilities", V), ("CapabilityCount", wt.DWORD), ("Reserved", wt.DWORD)]


class STARTUPINFOW(ctypes.Structure):
    _fields_ = [("cb", wt.DWORD), ("lpReserved", wt.LPWSTR), ("lpDesktop", wt.LPWSTR), ("lpTitle", wt.LPWSTR),
                ("dwX", wt.DWORD), ("dwY", wt.DWORD), ("dwXSize", wt.DWORD), ("dwYSize", wt.DWORD),
                ("dwXCountChars", wt.DWORD), ("dwYCountChars", wt.DWORD), ("dwFillAttribute", wt.DWORD),
                ("dwFlags", wt.DWORD), ("wShowWindow", wt.WORD), ("cbReserved2", wt.WORD), ("lpReserved2", V),
                ("hStdInput", V), ("hStdOutput", V), ("hStdError", V)]


class STARTUPINFOEXW(ctypes.Structure):
    _fields_ = [("StartupInfo", STARTUPINFOW), ("lpAttributeList", V)]


class PROCESS_INFORMATION(ctypes.Structure):
    _fields_ = [("hProcess", V), ("hThread", V), ("dwProcessId", wt.DWORD), ("dwThreadId", wt.DWORD)]


class BASIC(ctypes.Structure):
    _fields_ = [("PerProcessUserTimeLimit", ctypes.c_int64), ("PerJobUserTimeLimit", ctypes.c_int64),
                ("LimitFlags", wt.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", wt.DWORD),
                ("Affinity", ctypes.c_size_t), ("PriorityClass", wt.DWORD), ("SchedulingClass", wt.DWORD)]


class EXT(ctypes.Structure):
    _fields_ = [("Basic", BASIC), ("IoInfo", ctypes.c_uint64 * 6), ("ProcessMemoryLimit", ctypes.c_size_t),
                ("JobMemoryLimit", ctypes.c_size_t), ("PeakProcessMemoryUsed", ctypes.c_size_t),
                ("PeakJobMemoryUsed", ctypes.c_size_t)]


def launch_sandbox(pipe, idle, argv=None):
    _, sid = ac_sid_string()
    sc = SECURITY_CAPABILITIES(sid, None, 0, 0)  # no capabilities: no network, no user folders
    size = ctypes.c_size_t()
    k32.InitializeProcThreadAttributeList(None, 1, 0, ctypes.byref(size))
    buf = ctypes.create_string_buffer(size.value)
    k32.InitializeProcThreadAttributeList(buf, 1, 0, ctypes.byref(size))
    if not k32.UpdateProcThreadAttribute(buf, 0, 0x00020009, ctypes.byref(sc), ctypes.sizeof(sc), None, None):
        raise OSError("UpdateProcThreadAttribute")
    si = STARTUPINFOEXW()
    si.StartupInfo.cb = ctypes.sizeof(si)
    si.lpAttributeList = ctypes.cast(buf, V)
    pi = PROCESS_INFORMATION()
    windir = os.environ.get("SystemRoot", r"C:\Windows")
    env = {"SystemRoot": windir, "PATH": windir + r"\System32", "PYTHONNOUSERSITE": "1",
           "PYTHONDONTWRITEBYTECODE": "1", "SystemDrive": "C:", "windir": windir,
           "LOCALAPPDATA": os.environ.get("LOCALAPPDATA", "")}  # CreateProcess fails (203) without it
    if os.environ.get("OCR_TEST_ENV") == "inherit":
        env = dict(os.environ)
    block = ("".join("%s=%s\0" % kv for kv in env.items()) + "\0")
    envbuf = ctypes.create_unicode_buffer(block, len(block))
    cmd = '"%s" ' % VPY + " ".join('"%s"' % a for a in (argv or args_for(pipe, os.getpid(), idle)))
    cmdbuf = ctypes.create_unicode_buffer(cmd)
    k32.CreateProcessW.argtypes = [ctypes.c_wchar_p, V, V, V, wt.BOOL, wt.DWORD, V, ctypes.c_wchar_p, V, V]
    flags = 0x00080000 | 0x00000004 | 0x08000000 | 0x00000400  # EXTENDED_STARTUPINFO, SUSPENDED, NO_WINDOW, UNICODE_ENV
    ok = k32.CreateProcessW(VPY, ctypes.cast(cmdbuf, V), None, None, False, flags, ctypes.cast(envbuf, V), ROOT,
                            ctypes.byref(si), ctypes.byref(pi))
    if not ok:
        raise OSError("CreateProcess (AppContainer) failed %d" % ctypes.get_last_error())
    job = k32.CreateJobObjectW(None, None)
    ext = EXT()
    ext.Basic.LimitFlags = 0x2000 | 0x8 | 0x100  # kill on close, active process limit, per-process memory
    ext.Basic.ActiveProcessLimit = 2  # the venv launcher and the interpreter it starts
    ext.ProcessMemoryLimit = 2 << 30
    k32.SetInformationJobObject(job, 9, ctypes.byref(ext), ctypes.sizeof(ext))
    ui = wt.DWORD(0xFF)
    k32.SetInformationJobObject(job, 4, ctypes.byref(ui), 4)
    k32.AssignProcessToJobObject(job, pi.hProcess)
    k32.ResumeThread(pi.hThread)
    return Proc(pi.hProcess, pi.hThread, job)


PROBE = r"""
import os, socket, sys
bits = 0
def tries(fn):
    try:
        fn(); return True
    except Exception:
        return False
home = sys.argv[1]
if tries(lambda: os.listdir(home)): bits |= 1                       # your user folder
if tries(lambda: open(os.path.join(sys.argv[2], 'x.tmp'), 'w').close()): bits |= 2   # write into the OCR folder
def conn(host):
    s = socket.socket(); s.settimeout(3); s.connect((host, int(sys.argv[3]) if host == '127.0.0.1' else 443)); s.close()
if tries(lambda: conn('1.1.1.1')): bits |= 4                        # internet
if tries(lambda: conn('127.0.0.1')): bits |= 8                      # loopback (ollama's port)
if tries(lambda: open(r'D:\lookup\lookup.log', 'rb').read(1)): bits |= 16   # the lookup log
if tries(lambda: open(os.path.join(sys.argv[2], 'model.sha256'), 'rb').read(1)): pass
else: bits |= 32                                                    # (must be readable: 32 = bug)
sys.exit(bits)
"""


def sandbox_probe():
    names = {1: "read user profile folder", 2: "write into D:\lookup\ocr", 4: "connect to the internet",
             8: "connect to 127.0.0.1:11434", 16: "read D:\lookup\lookup.log", 32: "CANNOT read its own model.sha256"}
    p = launch_sandbox("", 0, argv=["-I", "-c", PROBE, os.path.expanduser("~"), ROOT, "11434"])
    for _ in range(200):
        if p.exit_code() is not None:
            break
        time.sleep(0.2)
    code = p.exit_code()
    p.kill()
    return {"exit": code, "allowed": [n for b, n in names.items() if code is not None and code & b]}


class Session:
    """One helper process + the server end of its pipe."""

    def __init__(self, sandbox, idle=60):
        self.pipe = "lookup-ocr-" + secrets.token_hex(16)
        self.h = make_pipe(self.pipe, sandbox)
        self.t_launch = time.perf_counter()
        launch = launch_sandbox if sandbox else launch_plain
        self.proc = launch(self.pipe, idle)
        res = {}

        def conn():
            res["ok"] = k32.ConnectNamedPipe(self.h, None) or ctypes.get_last_error() == 535
        th = threading.Thread(target=conn, daemon=True)
        th.start()
        th.join(40)
        if not res.get("ok"):
            code = self.proc.exit_code()
            self.proc.kill()
            raise RuntimeError("helper never connected (exit code %s)" % code)
        self.ready_ms = round((time.perf_counter() - self.t_launch) * 1000)
        self.recv_json()  # {"ready":true}

    def _read(self, n):
        out = b""
        while len(out) < n:
            b = ctypes.create_string_buffer(n - len(out))
            got = wt.DWORD()
            if not k32.ReadFile(self.h, b, n - len(out), ctypes.byref(got), None) or got.value == 0:
                raise EOFError
            out += b.raw[:got.value]
        return out

    def _write(self, data):
        got = wt.DWORD()
        if not k32.WriteFile(self.h, data, len(data), ctypes.byref(got), None):
            raise EOFError

    def recv_json(self):
        n = struct.unpack("<I", self._read(4))[0]
        return json.loads(self._read(n).decode("utf-8"))

    def ocr(self, png, magic=b"OCR1", claimed=None):
        self._write(magic + struct.pack("<I", len(png) if claimed is None else claimed) + png)
        return self.recv_json()

    def close(self):
        try:
            k32.CloseHandle(self.h)
        except Exception:
            pass
        time.sleep(0.3)
        self.proc.kill()


def png_of(path):
    return open(path, "rb").read()


def hostile_checks(sandbox, samples):
    from PIL import Image
    out = {}
    good = png_of(os.path.join(samples, "tiny.png"))
    cases = {}
    cases["bad magic"] = lambda s: s.ocr(good, magic=b"EVIL")
    cases["oversize claim (1 GiB)"] = lambda s: s.ocr(b"", claimed=1 << 30)
    cases["not a PNG (JPEG bytes)"] = lambda s: s.ocr(_jpeg(samples))
    cases["truncated PNG"] = lambda s: s.ocr(good[: len(good) // 2])
    cases["PNG over 4 MiB"] = lambda s: s.ocr(b"\x89PNG\r\n\x1a\n" + os.urandom(5 << 20))

    def bomb(s):
        b = io.BytesIO()
        Image.new("L", (30000, 30000), 0).save(b, "PNG", compress_level=9)  # ~1 MB, 900 MP
        return s.ocr(b.getvalue()) if b.tell() < (4 << 20) else {"ok": False, "error": "(bomb too big to send)"}
    cases["decompression bomb 30000x30000"] = bomb
    for name, fn in cases.items():
        s = Session(sandbox)
        try:
            r = fn(s)
        except Exception as e:
            r = {"ok": False, "error": "connection dropped (%s)" % type(e).__name__}
        out[name] = r.get("error") if not r.get("ok") else "ACCEPTED (bad)"
        s.close()
    # still alive after a rejected-but-resyncable request?
    s = Session(sandbox)
    s.ocr(b"not a png at all")
    r = s.ocr(good)
    out["recovers after a rejected picture"] = r.get("ok") and r.get("words") == 3
    s.close()
    # a helper told a different server pid must refuse to talk (exit code 5)
    pipe = "lookup-ocr-" + secrets.token_hex(16)
    h = make_pipe(pipe, False)
    p = launch_plain(pipe, 60, server_pid=os.getpid() + 4)
    th = threading.Thread(target=lambda: k32.ConnectNamedPipe(h, None), daemon=True)
    th.start()
    for _ in range(150):
        if p.exit_code() is not None:
            break
        time.sleep(0.2)
    out["server pid mismatch -> helper exit code"] = p.exit_code()
    p.kill()
    k32.CloseHandle(h)
    return out


def _jpeg(samples):
    from PIL import Image
    b = io.BytesIO()
    Image.open(os.path.join(samples, "paragraph.png")).convert("RGB").save(b, "JPEG")
    return b.getvalue()


def bench(sandbox, samples, runs):
    names = ["paragraph", "screenshot", "photo", "devanagari", "tiny"]
    s = Session(sandbox)
    rows = {"start_to_ready_ms": s.ready_ms, "samples": {}}
    for n in names:
        png = png_of(os.path.join(samples, n + ".png"))
        times, helper_ms, last = [], [], None
        for i in range(runs):
            t = time.perf_counter()
            last = s.ocr(png)
            times.append(round((time.perf_counter() - t) * 1000))
            helper_ms.append(last.get("ms"))
        warm = times[1:] or times
        rows["samples"][n] = {"png_bytes": len(png), "first_ms": times[0], "warm_median_ms": sorted(warm)[len(warm) // 2],
                              "warm_max_ms": max(warm), "words": last.get("words"), "nonlatin": last.get("nonlatin"),
                              "text": (last.get("text") or last.get("error") or "")[:90].replace("\n", " | ")}
    s.close()
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--mode", default="both", choices=["plain", "sandbox", "both"])
    ap.add_argument("--runs", type=int, default=6)
    ap.add_argument("--samples", default=ROOT + r"\test\samples")
    ap.add_argument("--no-hostile", action="store_true")
    ap.add_argument("--create-profile", action="store_true", help="create the AppContainer profile first (sandbox mode needs it; the mod makes it on first use)")
    ap.add_argument("--idle-test", action="store_true", help="check that the helper exits by itself after 10 idle seconds")
    a = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    if not os.path.isfile(os.path.join(a.samples, "paragraph.png")):
        subprocess.check_call([VPY, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)), "make_samples.py"),
                               a.samples])
    if a.create_profile:
        ensure_profile()
    if a.idle_test:
        s = Session(False, idle=10)
        s.ocr(png_of(os.path.join(a.samples, "tiny.png")))
        t = time.time()
        while s.proc.exit_code() is None and time.time() - t < 30:
            time.sleep(0.5)
        print("idle exit: helper exit code %s after %.1f s idle (setting was 10)" % (s.proc.exit_code(), time.time() - t))
        s.close()
        return
    results = {}
    for mode in (["plain", "sandbox"] if a.mode == "both" else [a.mode]):
        sb = mode == "sandbox"
        try:
            r = bench(sb, a.samples, a.runs)
            if not a.no_hostile:
                r["hostile"] = hostile_checks(sb, a.samples)
            if sb:
                r["probe"] = sandbox_probe()
        except Exception as e:
            r = {"error": str(e)}
        results[mode] = r
        print("== %s ==" % mode)
        if "error" in r:
            print("  FAILED:", r["error"])
            continue
        print("  helper start -> ready: %d ms (python + model hash check + model load)" % r["start_to_ready_ms"])
        print("  %-11s %9s %8s %9s %6s  %s" % ("sample", "png", "first", "warm med", "words", "text"))
        for n, v in r["samples"].items():
            print("  %-11s %8dB %6dms %7dms %6s  %s" % (n, v["png_bytes"], v["first_ms"], v["warm_median_ms"], v["words"],
                                                       v["text"]))
        if "probe" in r:
            print("  sandbox probe (everything but 'start' must be empty): exit %s, allowed: %s" % (
                r["probe"]["exit"], r["probe"]["allowed"] or "nothing"))
        for k, v in r.get("hostile", {}).items():
            print("  hostile: %-34s -> %s" % (k, v))
    with open(ROOT + r"\test\results.json", "w", encoding="utf-8") as f:
        json.dump(results, f, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main()
