"""The list `tests/sections.rs` reads, from a DJ program's own analysis files (ANLZ): every track
with a phrase analysis (PSSI) and a beat grid (PQTZ), whose audio is found under ~/Music, as three
lines: `T <path>`, `B <seconds>:<beat in bar> ...`, `P <beat>:<phrase> ... <end>:End`.
python3 crates/control/tests/phrases.py '<analysis folder>/*/*/ANLZ0000.DAT' list.txt
Format: Deep Symmetry's crate-digger / dysentery notes on ANLZ files (newer files XOR-mask PSSI)."""
import struct, sys, os, glob

def tags(path):
    d = open(path,'rb').read()
    if d[:4] != b'PMAI': return
    hl = struct.unpack('>I', d[4:8])[0]; i = hl
    while i + 12 <= len(d):
        kind, h, n = d[i:i+4], *struct.unpack('>II', d[i+4:i+12])
        if n == 0: break
        yield kind, d[i:i+n]
        i += n
def ppth(t):
    n = struct.unpack('>I', t[12:16])[0]
    return t[16:16+n].decode('utf-16-be').rstrip('\x00')
def pqtz(t):
    n = struct.unpack('>I', t[20:24])[0]
    out = []
    for k in range(n):
        o = 24 + 8*k
        bn, tempo, ms = struct.unpack('>HHI', t[o:o+8])
        out.append((bn, tempo/100, ms/1000))
    return out
MASK = [0xCB,0xE1,0xEE,0xFA,0xE5,0xEE,0xAD,0xEE,0xE9,0xD2,0xE9,0xEB,0xE1,0xE9,0xF3,0xE8,0xE9,0xF4,0xE1]
def pssi(t):
    t = bytearray(t)
    n = struct.unpack('>H', t[16:18])[0]
    mood = struct.unpack('>H', t[18:20])[0]
    if mood not in (1,2,3):  # masked
        for k in range(len(t)-18):
            t[18+k] ^= (MASK[k % len(MASK)] + n) & 0xFF
        mood = struct.unpack('>H', t[18:20])[0]
    end = struct.unpack('>H', t[26:28])[0]
    ph = []
    for k in range(n):
        o = 32 + 24*k
        idx, beat, kind = struct.unpack('>HHH', t[o:o+6])
        ph.append((beat, kind))
    return mood, end, ph
# the analysis's phrase kinds: high mood is EDM's (Chorus = the drop); mid and low share a pop layout
HIGH = {1: 'Intro', 2: 'Up', 3: 'Down', 5: 'Chorus', 6: 'Outro'}
def other(k): return {1: 'Intro', 8: 'Bridge', 9: 'Chorus', 10: 'Outro'}.get(k, 'Verse')

if __name__ == '__main__':
    names = {}
    for f in glob.glob(os.path.expanduser('~/Music/**/*.*'), recursive=True):
        names.setdefault(os.path.basename(f), f)
    out, seen = [], set()
    for dat in sorted(glob.glob(os.path.expanduser(sys.argv[1]))):
        ext = dat[:-3] + 'EXT'
        if not os.path.exists(ext): continue
        tg, te = dict(tags(dat)), dict(tags(ext))
        if b'PSSI' not in te or b'PPTH' not in tg or b'PQTZ' not in tg: continue
        # tracks imported from a USB stick keep a "?/" path: found by file name
        p = ppth(tg[b'PPTH'])
        real = p if os.path.exists(p) else names.get(os.path.basename(p))
        if not real or real in seen: continue
        seen.add(real)
        mood, end, ph = pssi(te[b'PSSI'])
        lab = (lambda k: HIGH.get(k, '?')) if mood == 1 else other
        out.append('T ' + real)
        out.append('B ' + ' '.join(f'{t:.3f}:{bn}' for bn, _, t in pqtz(tg[b'PQTZ'])))
        out.append('P ' + ' '.join(f'{b}:{lab(k)}' for b, k in ph) + f' {end}:End')
    open(sys.argv[2], 'w').write('\n'.join(out) + '\n')
    print(len(out) // 3, 'tracks')
