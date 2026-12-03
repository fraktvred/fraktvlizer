"""Whether Jam's steering helps (`tiles::steer`), from Jam's log: `python3 steering.py <settings folder>`.
Steering shows one of two draws per tile by a soft toss, and logs the chance the one shown had
(`log::Tile::chance`), so the toss is an experiment in every steered round. Of the rounds the user
answered by hand (a pick of a tile or a Reroll; Autopilot's are left out), it compares how often a
tile was picked when it showed the draw the profile favoured against when it showed the one
passed over, by how sure the profile was, and weighs the picks by 0.5 / chance for the pick rate a
coin toss per tile would have got. Tiles of one round are not independent (one pick a round), so
read z as a hint. First run, 2026-11-18: 115 steered rounds answered, 66 picks; favoured 8.2% of
550, passed over 4.3% of 276 (z +2.05), lift +16.5% a tile: the right way, too few picks to be sure.
"""
import json, sys, glob, os, math, collections, gzip
d = sys.argv[1]
# rolled parts are gzipped since 2026-11-22 (`log::pack`)
files = sorted(glob.glob(os.path.join(d, "jam-log*.jsonl")) + glob.glob(os.path.join(d, "jam-log*.jsonl.gz")),
               key=lambda p: (not p.endswith(".1.jsonl"), p.endswith("jam-log.jsonl"), p))
def open(f, _open=open): return gzip.open(f, "rt") if f.endswith(".gz") else _open(f)
rounds = {}           # seed -> tiles of the round as last written in this run
done = set()
# per shown tile of a round the user answered (pick or Reroll): (confidence, favoured shown?, picked?)
rows = []; outcome = collections.Counter()
def close(seed, picked):
    tiles = rounds.get(seed)
    if tiles is None or seed in done: return
    done.add(seed)
    steered = any(t.get("chance") is not None for t in tiles)
    outcome[("steered" if steered else "unsteered", "pick" if picked is not None else "reroll")] += 1
    for at, t in enumerate(tiles):
        c = t.get("chance")
        if c is None: continue
        rows.append((max(c, 1 - c), None if c >= 0.9999 or abs(c - .5) < 1e-6 else c > .5, at == picked))
for f in files:
    for line in open(f):
        try: l = json.loads(line)
        except Exception: continue
        e = l.get("event")
        if e == "start": rounds.clear(); done.clear()
        elif e == "round": rounds[l["seed"]] = l["tiles"]
        elif e == "pick": close(l["seed"], l["tile"] if l["tile"] < 8 else None) if l["tile"] < 8 else None
        elif e == "reroll": close(l["seed"], None)
print("rounds answered:", dict(outcome))
for k in ("steered", "unsteered"):
    p, r = outcome[(k, "pick")], outcome[(k, "reroll")]
    print(f"  {k}: {p} picks, {r} Rerolls, {p/max(1,p+r):.3f} of rounds picked from, {r/max(1,p):.2f} Rerolls a pick")
def rate(sel):
    n = len(sel); k = sum(1 for r in sel if r[2]); return k, n, k / max(1, n)
def z(a, b):
    (k1, n1, p1), (k2, n2, p2) = a, b
    p = (k1 + k2) / max(1, n1 + n2); se = math.sqrt(max(1e-12, p * (1 - p) * (1 / max(1, n1) + 1 / max(1, n2))))
    return (p1 - p2) / se
even = rate([r for r in rows if r[1] is None])
print(f"tiles shown in steered rounds: {len(rows)}; scored even (no choice made): picked {even[0]}/{even[1]} = {even[2]:.4f}")
print("confidence      favoured draw shown        passed-over draw shown     z")
for lo, hi in ((.5, .55), (.55, .65), (.65, .8), (.8, 1.01), (.5, 1.01)):
    fav = rate([r for r in rows if r[1] is True and lo <= r[0] < hi]); dis = rate([r for r in rows if r[1] is False and lo <= r[0] < hi])
    print(f"{lo:.2f}-{min(hi,1):.2f}   {fav[0]:4}/{fav[1]:5} = {fav[2]:.4f}       {dis[0]:4}/{dis[1]:5} = {dis[2]:.4f}     {z(fav, dis):+.2f}")
# what showing each draw half the time would have got, per tile shown, against what steering got
ch = [r for r in rows if r[1] is not None]
actual = sum(r[2] for r in ch) / max(1, len(ch))
w = [(0.5 / (r[0] if r[1] else 1 - r[0])) for r in ch]
uniform = sum(wi * r[2] for wi, r in zip(w, ch)) / max(1e-9, sum(w))
print(f"pick rate per tile where steering chose: {actual:.4f}; at a coin toss per tile (weighted by 0.5 / chance): {uniform:.4f}; lift {actual/max(1e-9,uniform)-1:+.1%}")
