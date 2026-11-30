"""Tiny minidump reader: exception, faulting thread context, stack scan for return addresses in known modules.
usage: python -I mdump.py <dump> [exe-with-coff-symbols]"""
import struct, sys, bisect

def u32(b, o): return struct.unpack_from('<I', b, o)[0]
def u64(b, o): return struct.unpack_from('<Q', b, o)[0]

d = open(sys.argv[1], 'rb').read()
assert d[:4] == b'MDMP'
nstreams, sdir = u32(d, 8), u32(d, 12)
streams = {}
for i in range(nstreams):
    t, size, rva = struct.unpack_from('<III', d, sdir + i * 12)
    streams[t] = (size, rva)

def mdstr(rva):
    n = u32(d, rva)
    return d[rva + 4: rva + 4 + n].decode('utf-16-le')

# modules (4)
mods = []
size, rva = streams[4]
n = u32(d, rva)
for i in range(n):
    o = rva + 4 + i * 108
    base, msize = u64(d, o), u32(d, o + 8)
    name = mdstr(u32(d, o + 20))
    mods.append((base, base + msize, name.split('\\')[-1], name))
mods.sort()

def modof(a):
    for b, e, n, full in mods:
        if b <= a < e:
            return n, a - b
    return None, None

# memory ranges: MemoryListStream (5) and Memory64ListStream (9)
mem = []
if 5 in streams:
    size, rva = streams[5]
    n = u32(d, rva)
    for i in range(n):
        o = rva + 4 + i * 16
        start, dsz, drva = u64(d, o), u32(d, o + 8), u32(d, o + 12)
        mem.append((start, dsz, drva))
if 9 in streams:
    size, rva = streams[9]
    n, base_rva = u64(d, rva), u64(d, rva + 8)
    cur = base_rva
    for i in range(n):
        start, dsz = u64(d, rva + 16 + i * 16), u64(d, rva + 24 + i * 16)
        mem.append((start, dsz, cur))
        cur += dsz

def read(a, n):
    for s, sz, r in mem:
        if s <= a and a + n <= s + sz:
            return d[r + a - s: r + a - s + n]
    return None

# symbols of the exe (COFF symbol table, GNU builds keep it)
syms = []
exe_base = None
if len(sys.argv) > 2:
    import pefile
    pe = pefile.PE(sys.argv[2], fast_load=True)
    fh = pe.FILE_HEADER
    raw = open(sys.argv[2], 'rb').read()
    st, ns = fh.PointerToSymbolTable, fh.NumberOfSymbols
    strtab = st + ns * 18
    secs = pe.sections
    i = 0
    while i < ns:
        o = st + i * 18
        nm = raw[o:o + 8]
        if nm[:4] == b'\0\0\0\0':
            so = strtab + u32(raw, o + 4)
            nm = raw[so: raw.index(b'\0', so)]
        else:
            nm = nm.rstrip(b'\0')
        val = u32(raw, o + 8)
        sec = struct.unpack_from('<h', raw, o + 12)[0]
        typ = struct.unpack_from('<H', raw, o + 14)[0]
        naux = raw[o + 17]
        if sec > 0 and (typ & 0x20):
            syms.append((secs[sec - 1].VirtualAddress + val, nm.decode('latin1')))
        i += 1 + naux
    syms.sort()
    for b, e, n, full in mods:
        if n.lower().startswith('holo-start'):
            exe_base = b
sym_addrs = [s[0] for s in syms]

def symof(a):
    n, off = modof(a)
    if n is None:
        return '?'
    if exe_base is not None and n.lower().startswith('holo-start') and syms:
        j = bisect.bisect_right(sym_addrs, off) - 1
        if j >= 0:
            return f'{n}!{syms[j][1]}+0x{off - syms[j][0]:x}'
    return f'{n}+0x{off:x}'

# exception (6)
size, rva = streams[6]
tid = u32(d, rva)
code, flags = u32(d, rva + 8), u32(d, rva + 12)
addr = u64(d, rva + 24)
nparams = u32(d, rva + 32)
params = [u64(d, rva + 40 + 8 * k) for k in range(nparams)]
ctx_size, ctx_rva = u32(d, rva + 8 + 152), u32(d, rva + 8 + 156)
print(f'exception 0x{code:08x} at {symof(addr)} thread {tid} params {[hex(p) for p in params]}')
# CONTEXT (AMD64): Rax at 0x78 ... Rip at 0xF8
c = ctx_rva
regs = ['rax', 'rcx', 'rdx', 'rbx', 'rsp', 'rbp', 'rsi', 'rdi', 'r8', 'r9', 'r10', 'r11', 'r12', 'r13', 'r14', 'r15']
rv = {r: u64(d, c + 0x78 + 8 * k) for k, r in enumerate(regs)}
rv['rip'] = u64(d, c + 0xF8)
print(' '.join(f'{k}={v:x}' for k, v in rv.items()))
for k, v in rv.items():
    n, off = modof(v)
    if n:
        print(f'  {k} -> {symof(v)}')

# thread names / list (3)
size, rva = streams[3]
n = u32(d, rva)
for i in range(n):
    o = rva + 4 + i * 48
    t = u32(d, o)
    if t == tid:
        sstart, ssz, srva = u64(d, o + 24), u32(d, o + 32), u32(d, o + 36)
        print(f'stack {sstart:x}+{ssz:x}')
        rsp = rv['rsp']
        lim = int(sys.argv[3]) if len(sys.argv) > 3 else 400
        k = 0
        for a in range(max(rsp, sstart), sstart + ssz, 8):
            v = u64(d, srva + a - sstart)
            nm, off = modof(v)
            if nm and nm.lower() not in ('ntdll.dll',) or (nm and k < 400):
                if nm:
                    print(f'  [{a:x}] {symof(v)}')
                    k += 1
            if k >= lim:
                break

# code bytes at the fault
b = read(addr - 32, 64)
if b:
    print('code around fault:', b.hex())
