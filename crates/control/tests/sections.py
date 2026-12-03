"""control::Sections ported to Python, run on the per-beat dump files `sections.rs` writes
(FRAKTVLIZER_DUMP=<dir>, best at FRAKTVLIZER_GAIN=0.25 so the spectrum doesn't clip), scored as
sections.rs scores: a rule tried here in seconds, then in Rust. Matched the Rust test to within a
count on 2026-11-17. `P` holds the reader's numbers; the knobs past them (LEVEL, CEN, LEAVE_K, BK)
are rules tried and left out, all off by default. `run(..., chain=True)` plays
the tracks as one set through one reader.

    FRAKTVLIZER_DUMP=<dir> python3 crates/control/tests/sections.py
"""
import glob, os, random
from collections import deque, defaultdict

D = os.environ.get("FRAKTVLIZER_DUMP", "dump")

def load():
    tracks = []
    for f in sorted(glob.glob(D + "/*.txt")):
        rows = []
        for line in open(f):
            p = line.split()
            rows.append(dict(i=int(p[0]), down=p[1] == "1", name=p[2], kick=float(p[3]), h=[float(x) for x in p[4:7]],
                             bass=float(p[7]), at=float(p[10]), sp=[float(x) for x in p[11:75]],
                             peak=float(p[75]), mean=[float(x) for x in p[76:79]]))
        tracks.append((os.path.basename(f), rows))
    return tracks

# BEATWISE=0 is the bar's catch before step 3; BASS "line" / "peak" the bass at the beat line or its peak over the beat
P = dict(DROP=0.75, STAY=0.6, BREAKDOWN=0.5, CATCH=0.9, GONE=0.5, CATCH_BARS=3, CATCH_BEATS=2, RISE=0.01,
         QUIET=0.01, QUIET_S=4.0, LOUD_Q=0.8, LOUD_BARS=64, PEAK_SHARE=0.9, PEAK_KEEP=0.975, FLOOR=0.2, BEATWISE=1, BASS="mean", LEVEL="heard", CEN=None, CEN_BARS=4, BAR_PEAK=0.975, BAR_SHARE=0.9, MIX=0.5, CEN_MH=0.0,
         LEAVE_K=0, LEAVE_B=0.3, BK="heard", BK_B=0.5)

def slope(ys):
    n = len(ys); mx = (n - 1) / 2; my = sum(ys) / n
    return sum((x - mx) * (y - my) for x, y in enumerate(ys)) / sum((x - mx) ** 2 for x in range(n))

class Sections:
    def __init__(s, p, catch_ok=None):
        s.p = p; s.bars = deque(maxlen=4); s.basses = deque(maxlen=p["LOUD_BARS"]); s.bar = [0.0, 0.0, 0]
        s.peak = 0.0; s.section = "N"; s.pending = None; s.low_bars = 0; s.quiet_since = None; s.caught = False
        s.caught_in_bar = False; s.back = 0; s.loud_hits = 0.0; s.catch_ok = catch_ok; s.hist = deque(maxlen=64)
        s.cen = [0.0, 0]; s.cens = deque(maxlen=max(p["CEN_BARS"], 2)); s.bar_peak = 0.0; s.low_run = 0

    def beat(s, r, ends_bar):
        p = s.p; h = r["h"]; bass = {"line": r["bass"], "peak": r["peak"], "mean": r["mean"][0]}[p["BASS"]]
        if all(x < p["QUIET"] for x in h):
            if s.quiet_since is None: s.quiet_since = r["at"]
        else:
            s.quiet_since = None
        s.bar[0] += h[1] + h[2]; s.bar[1] += bass; s.bar[2] += 1
        if p["CEN"] is not None:
            sp = r["sp"]; tot = sum(sp)
            if tot > 0: s.cen[0] += sum(i * x for i, x in enumerate(sp)) / tot; s.cen[1] += 1
        s.hist.append(r)
        catch = False
        if p["BEATWISE"]:
            s.back = s.back + 1 if s.loud_hits > 0 and bass >= p["CATCH"] * s.loud_hits else 0
            catch = (s.section not in ("D", "N") and s.low_bars >= p["CATCH_BARS"] and s.back >= p["CATCH_BEATS"]
                     and s.quiet_since is None and (s.catch_ok is None or s.catch_ok(s, r)))
            if catch:
                s.section, s.pending, s.caught, s.caught_in_bar, s.low_bars = "D", None, True, True, 0
        if ends_bar:
            s.end_bar(r["at"], h[0], catch)

    def end_bar(s, at, heard_bass, catch):
        p = s.p
        highs, hits, n = s.bar; s.bar = [0.0, 0.0, 0]; n = max(n, 1)
        s.bars.append(highs / n); s.basses.append((hits / n, highs / n))
        def loud(i):
            a = sorted(b[i] for b in s.basses)
            return max(a[int((len(a) - 1) * p["LOUD_Q"])], 1e-30)
        s.peak = max(s.peak * p["PEAK_KEEP"], heard_bass)
        lh = loud(1); floor = p["FLOOR"] * lh
        loud_heard = max(p["PEAK_SHARE"] * s.peak, floor, 1e-30); loud_hits = max(loud(0), floor)
        s.loud_hits = loud_hits
        bass = heard_bass / loud_heard; hit = hits / n / loud_hits
        s.rise = rise = slope(list(s.bars)) / lh if len(s.bars) >= 4 else 0.0
        s.hit = hit; s.bassr = bass
        s.bar_peak = max(s.bar_peak * p["BAR_PEAK"], hits / n)
        barr = hits / n / max(p["BAR_SHARE"] * s.bar_peak, floor, 1e-30)
        if p["LEVEL"] == "bar": bass = barr
        elif p["LEVEL"] == "mix": bass = p["MIX"] * barr + (1 - p["MIX"]) * bass
        elif p["LEVEL"] == "min": bass = min(barr, bass)
        cen_rise = 0.0
        if p["CEN"] is not None:
            if s.cen[1]: s.cens.append(s.cen[0] / s.cen[1])
            s.cen = [0.0, 0]
            if len(s.cens) >= p["CEN_BARS"]: cen_rise = slope(list(s.cens))
        mh = highs / n / lh
        s.low_run = s.low_run + 1 if barr < p["LEAVE_B"] else 0
        left = p["LEAVE_K"] and s.low_run >= p["LEAVE_K"]
        low = (barr < p["BK_B"] if p["BK"] == "bar" else bass < p["BREAKDOWN"]) or left
        if s.quiet_since is not None and at - s.quiet_since >= p["QUIET_S"]: read = "N"
        elif bass >= (p["STAY"] if s.section == "D" else p["DROP"]) and not left: read = "D"
        elif rise > p["RISE"] or (p["CEN"] is not None and cen_rise > p["CEN"] and mh >= p["CEN_MH"]): read = "B"
        elif low: read = "K"
        else: read = "C"
        if p["BEATWISE"]:
            s.caught = catch
            fresh = s.caught_in_bar; s.caught_in_bar = False
            s.low_bars = s.low_bars + 1 if hit < p["GONE"] and not fresh else 0
        else:
            s.caught = s.section != "D" and read != "N" and hit >= p["CATCH"] and s.low_bars >= p["CATCH_BARS"]
            fresh = s.caught
            s.low_bars = s.low_bars + 1 if hit < p["GONE"] else 0
            if fresh: s.section = "D"
        s.read = read
        if fresh or read == s.section: s.pending = None
        elif s.pending == read: s.section, s.pending = read, None
        else: s.pending = read

def run(tracks, p=P, catch_ok=None, make=None, verbose=False, chain=False):
    table = defaultdict(lambda: defaultdict(int)); catches = false = 0; to_catch = []; to_drop = []; never = 0
    lost = 0; seconds = 0.0; false_in = defaultdict(int); changes = 0
    s = None
    for name, rows in tracks:
        if s is None or not chain:
            s = make(p) if make else Sections(p, catch_ok)
        if chain:  # a set: one reader across tracks, time running on
            s.quiet_since = None; s.bar = [0.0, 0.0, 0]
        reads = []  # (at, section, caught)
        was = False
        for k, r in enumerate(rows):
            if k == 0: continue
            s.beat(r, r["down"])
            c = s.caught and not was; was = s.caught
            if r["down"] or c: reads.append((r["at"], s.section, c))
        # reference bars: downbeat rows; phrase of a bar = name at row j+1 (phrase of beat j)
        downs = [k for k, r in enumerate(rows) if r["down"]]
        bars = []
        def held(t):
            sec = "N"
            for a, sc, _ in reads:
                if a <= t + 0.1: sec = sc
                else: break
            return sec
        for j, k in zip(downs, downs[1:]):
            if j + 1 >= len(rows) or rows[j + 1]["name"] == "?": continue
            bars.append((rows[j + 1]["name"], rows[j]["at"], rows[k]["at"], held(rows[k]["at"])))
        for b in bars: table[b[0]][b[3]] += 1
        starts = []
        for i in range(len(bars) - 1):
            w0, w1 = bars[i], bars[i + 1]
            if w0[0] == "Chorus" and w1[0] == "Chorus" and w0[3] == "D" and w1[3] != "D": lost += 1
            if w1[0] == "Chorus" and (i == 0 or w0[0] != "Chorus"): starts.append((i + 1, w1[1], w1[2] - w1[1]))
        for first, frm, bar in starts:
            to = frm
            for b in bars[first:]:
                if b[0] != "Chorus": break
                to = b[2]
            if held(frm) == "D": to_drop.append(0.0)
            else:
                hit = next((a for a, sc, _ in reads if frm + 0.1 < a <= to + 0.1 and sc == "D"), None)
                if hit is None: never += 1
                else: to_drop.append((hit - frm) / bar)
        for a, sc, c in reads:
            if not c: continue
            catches += 1
            st = next(((frm, bar) for _, frm, bar in starts if frm <= a <= frm + 2.5 * bar), None)
            if st: to_catch.append((a - st[0]) / st[1] * 4)
            else:
                false += 1
                nm = next((b[0] for b in bars if a <= b[2] + 0.5 * (b[2] - b[1])), "?")
                false_in[nm] += 1
        changes += sum(1 for x, y in zip(reads, reads[1:]) if x[1] != y[1])
        seconds += rows[-1]["at"] - rows[0]["at"]
        if verbose:
            print(name)
    pct = lambda n, sec: 100 * table[n][sec] / max(1, sum(table[n].values()))
    res = dict(chorus=pct("Chorus", "D"), up=pct("Up", "B"), down=pct("Down", "K"), lost=lost, never=never,
               to_drop=sum(to_drop) / max(1, len(to_drop)), late=sum(1 for x in to_drop if x > 2.5), catches=catches,
               false=false, false_h=false / (seconds / 3600), beats=sum(to_catch) / max(1, len(to_catch)),
               changes=changes / (seconds / 60), false_in=dict(false_in))
    return res

def show(tag, r):
    print(f"{tag:24} C>D {r['chorus']:.1f} U>B {r['up']:.1f} W>K {r['down']:.1f} lost {r['lost']} never {r['never']} "
          f"toDrop {r['to_drop']:.2f} ({r['late']}) catches {r['catches']} false {r['false']} ({r['false_h']:.1f}/h) "
          f"beats {r['beats']:.1f} ch/min {r['changes']:.2f}")

if __name__ == "__main__":
    T = load()
    show("each track fresh", run(T))
    sets = [random.Random(k).sample(T, len(T)) for k in range(2)]
    for k, t in enumerate(sets):
        show(f"set {k}", run(t, chain=True))
