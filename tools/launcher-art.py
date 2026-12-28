#!/usr/bin/env python3
"""The launcher's portraits (Vice Souls): each character's looks posed by the game's own clips, drawn by the engine's
offscreen test (crates/larp-gpu/src/preview.rs, launcher_portraits), then inked here: two flat tones, a rim of light, brush-like
outlines, a transparent ground.

  python tools/launcher-art.py poses  <characters> <work> [name ...]     candidate poses, one sheet each: <work>/poses-<name>.png
  python tools/launcher-art.py make   <characters> <work> [name ...]     <characters>/<name>/portraits/<look>.png, <look>-bust.png, face.png
  python tools/launcher-art.py ink    <characters> <work> [name ...]     the same from the drawings already in <work>

LARP_GPU_TEST: the built test program (cargo test --release -p larp-gpu --lib --no-run). Refuses to draw while the game runs."""
import os, re, subprocess, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

# One line per look: model, clip, ms, yaw, pitch, how much of him is covered and how far under the top his head is
# (his size, ankles to head: 1); the bust's clip, ms and yaw are the character's (BUST).
LOOKS = {}
BUST = {}
exec((Path(__file__).with_name("launcher-art-poses.py")).read_text(encoding="utf-8"))

TALL, BUST_TALL = 1160, 300


def model(root, who, look):
    for p in (root / who / "models" / "bt3", root / who / "models"):
        if (p / f"{look}.vmdl").exists():
            return p / f"{look}.vmdl"
    raise SystemExit(f"no model: {who}/{look}")


def clip(root, who, name):
    """The clip's file, or its style's of the base form."""
    f = root / who / "anims" / f"{name}.vanm"
    if f.exists():
        return f
    print("no", name)
    return root / who / "anims" / f"{STYLE[who]}{name[name.index('_', 3):]}.vanm"


def draw(jobs, work):
    tasks = subprocess.run(["tasklist", "/NH"], capture_output=True, text=True, errors="replace").stdout
    if re.search(r"^(darner|victory|game_scarlett|vodka)", tasks, re.M | re.I):
        raise SystemExit("the game runs: nothing drawn")
    (work / "jobs.txt").write_text("\n".join("|".join(map(str, j)) for j in jobs), encoding="utf-8")
    env = dict(os.environ, LARP_PORTRAITS=str(work / "jobs.txt"))
    r = subprocess.run([os.path.abspath(os.environ["LARP_GPU_TEST"]), "preview::launcher_portraits", "--ignored", "--exact", "--nocapture"], env=env, capture_output=True, text=True, errors="replace")
    print(r.stderr[-1500:])
    if r.returncode:
        raise SystemExit(r.stdout[-1500:])


def read(raw):
    b = np.fromfile(raw, np.uint8)
    w, h = b[:8].view(np.uint32)
    a = b[8:].view(np.float32).reshape(h, w, 7)
    return a[..., :3], a[..., 3:6], a[..., 6]


def srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c < 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def wide(mask, r):
    """The mask grown by r pixels, round."""
    if r < 0.5:
        return mask.astype(np.float32)
    im = Image.fromarray((mask * 255).astype(np.uint8))
    n = int(r)
    for i in range(n):
        im = im.filter(ImageFilter.MaxFilter(3)) if i % 3 else Image.fromarray(np.maximum.reduce([np.roll(np.asarray(im), s, a) for s, a in ((1, 0), (-1, 0), (1, 1), (-1, 1))]))
    return np.asarray(im, np.float32) / 255


def ink(raw, high, line=1.0):
    """The raw drawing as a cel: RGBA, `high` tall (drawn twice as tall)."""
    colour, normal, depth = read(raw)
    pad = 24
    colour, normal = (np.pad(x, ((pad, pad), (pad, pad), (0, 0))) for x in (colour, normal))
    depth = np.pad(depth, ((pad, pad), (pad, pad)), constant_values=np.inf)
    there = np.isfinite(depth)
    n = normal / np.maximum(np.linalg.norm(normal, axis=2, keepdims=True), 1e-6)
    n = np.where(there[..., None], n, 0).astype(np.float32)
    # A little rounder than the facets.
    soft = n
    for axis in (0, 1):
        soft = sum(np.roll(soft, i, axis) * g for i, g in zip(range(-4, 5), (0.03, 0.07, 0.12, 0.18, 0.20, 0.18, 0.12, 0.07, 0.03)))
    # The light: from the front, above, the side he looks from. The normal's axes: right, up, to the eye.
    light = np.array([-0.52, 0.62, 0.58], np.float32)
    light /= np.linalg.norm(light)
    lit = soft @ light
    tone = np.clip((lit - 0.12) / 0.05, 0, 1)[..., None]
    c = srgb(colour)
    grey = c.mean(2, keepdims=True)
    c = np.clip(grey + (c - grey) * 1.12, 0, 1)
    dark = c * np.array([0.50, 0.47, 0.60], np.float32)
    out = dark + (c - dark) * tone
    # The rim, on the other side.
    rim = np.clip((soft[..., 0] * 0.9 + soft[..., 1] * 0.25 - 0.70) / 0.06, 0, 1) * np.clip((0.55 - soft[..., 2]) / 0.1, 0, 1)
    out = out + (np.minimum(1, out * 1.35 + 0.22) - out) * rim[..., None]
    # Inked edges: where the depth breaks, where a fold turns.
    d = np.where(there, depth, 0)
    span = np.ptp(depth[there])
    edge = np.zeros(depth.shape, bool)
    fold = np.zeros(depth.shape, bool)
    for s, a in ((2, 0), (2, 1)):
        both = there & np.roll(there, s, a)
        edge |= both & (np.abs(d - np.roll(d, s, a)) > max(0.022, span * 0.022))
        fold |= both & ((n * np.roll(n, s, a)).sum(2) < 0.35)
    lines = np.maximum(wide(edge, 1.4 * line), wide(fold, 0) * 0.55)
    outer = wide(there, 5.5 * line)
    inner = 1 - wide(~there, 1.5 * line)
    paint = np.array([0.045, 0.04, 0.05], np.float32)
    k = (np.maximum(lines, 1 - inner) * there)[..., None]
    rgb = np.where(there[..., None], out + (paint - out) * k, paint)
    a = np.maximum(outer, there)[..., None]
    im = Image.fromarray((np.clip(np.concatenate([rgb * a, a], 2), 0, 1) * 255).astype(np.uint8), "RGBA")
    im = im.crop((0, 0, im.width, im.height - pad))
    # (Premultiplied while it is made smaller: no light edge.)
    size = (round(im.width * high / im.height), high)
    px = np.asarray(im.resize(size, Image.LANCZOS), np.float32)
    al = px[..., 3:]
    px = np.concatenate([np.where(al > 0, px[..., :3] * 255 / np.maximum(al, 1), 0), al], 2)
    return Image.fromarray(np.clip(px, 0, 255).astype(np.uint8), "RGBA")


def narrowed(im):
    """What is empty on both sides taken off, the middle kept."""
    x0, _, x1, _ = im.getbbox()
    half = min(im.width // 2, max(im.width / 2 - x0, x1 - im.width / 2) + 4)
    return im.crop((int(im.width / 2 - half), 0, int(im.width / 2 + half), im.height))


def save(im, path):
    im.quantize(256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.FLOYDSTEINBERG).save(path, optimize=True)


def finish(job):
    root, work, who, look, first = job
    out = root / who / "portraits"
    out.mkdir(exist_ok=True)
    tall = narrowed(ink(work / f"{who}-{look}.raw", TALL, 1.25))
    save(tall, out / f"{look}.png")
    b = ink(work / f"{who}-{look}-bust.raw", BUST_TALL, 0.55)
    x = b.width / 2
    save(b.crop((int(x - BUST_TALL / 2), 0, int(x + BUST_TALL / 2), BUST_TALL)).resize((230, 230), Image.LANCZOS), out / f"{look}-bust.png")
    if first:
        # The list's: closer, wider than tall.
        w, h = BUST_TALL * 0.66, BUST_TALL * 0.40
        top = BUST_TALL * (BUST_OVER.get(who, 0.17) / 0.40 - 0.23)
        save(b.crop((int(x - w / 2), int(top), int(x + w / 2), int(top + h))).resize((248, 150), Image.LANCZOS), out / "face.png")
    return who, look, tall.size, (out / f"{look}.png").stat().st_size


def small(job):
    raw, label = job
    im = ink(raw, 330, 0.7)
    im.thumbnail((330, 330))
    t = Image.new("RGB", (330, 350), (120, 124, 134))
    t.paste(im, ((330 - im.width) // 2, 0), im)
    ImageDraw.Draw(t).text((4, 335), label, fill="white")
    return t


def poses(root, work, names):
    jobs, labels = [], {}
    for who in names:
        look, style = next(iter(LOOKS[who]))[0], STYLE[who]
        clips = [f"{style}_{k}" for k in ("win", "charge_loop", "guard", "taunt", "transform_loop")] + EXTRA.get(who, [])
        for name in clips:
            f = root / who / "anims" / f"{name}.vanm"
            if not f.exists():
                continue
            for ms, yaw in ((0, 25), (500, 25), (1100, -25), (1900, 25)) if "guard" not in name else ((300, 25), (300, -35)):
                out = work / f"pose-{who}-{len(jobs)}"
                jobs.append((out, model(root, who, look), f, ms, yaw, -4, 24, 660, 1))
                labels.setdefault(who, []).append((Path(f"{out}.raw"), f"{name} {ms} {yaw}"))
    draw(jobs, work)
    with ProcessPoolExecutor(8) as p:
        for who, l in labels.items():
            tiles = list(p.map(small, l))
            sheet = Image.new("RGB", (330 * 6, 350 * -(-len(tiles) // 6)))
            for i, t in enumerate(tiles):
                sheet.paste(t, (i % 6 * 330, i // 6 * 350))
            sheet.save(work / f"poses-{who}.png")
    for l in labels.values():
        for raw, _ in l:
            raw.unlink()


def main():
    what, root, work = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
    names = sys.argv[4:] or list(LOOKS)
    work.mkdir(parents=True, exist_ok=True)
    if what == "poses":
        return poses(root, work, names)
    if what == "make":
        jobs = []
        for who in names:
            for look, name, ms, yaw, pitch, covers, over in LOOKS[who]:
                m = model(root, who, look)
                jobs.append((work / f"{who}-{look}", m, clip(root, who, name), ms, yaw, pitch, 24, TALL * 2, covers, over, 0, 1.7))
                bc, bms, byaw = BUST[who]
                jobs.append((work / f"{who}-{look}-bust", m, clip(root, who, BUST_CLIP.get(look, bc)), bms, byaw, 0, 20, BUST_TALL * 2, BUST_COVERS.get(look, 0.40), BUST_OVER.get(look, BUST_OVER.get(who, 0.17)), 1, 1.2))
        draw(jobs, work)
    with ProcessPoolExecutor(6) as p:
        for r in p.map(finish, [(root, work, who, l[0], i == 0) for who in names for i, l in enumerate(LOOKS[who])]):
            print(*r)


if __name__ == "__main__":
    main()
