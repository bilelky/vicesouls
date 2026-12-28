"""Draws what `tests/arena.rs` wrote (VS_ARENA_OUT): the runtime's own two test fighters, as plain figures, one chapter a mechanism.
Where each one is, what it does, its gauges and the hits are the runtime's, step by step; only the figures' poses are drawn here.

  VS_ARENA_OUT=arena.txt cargo test -p vicesouls-runtime --test arena the_arena_as_a_file
  python tools/arena_film.py arena.txt arena.mp4 [--sheet arena.png]"""
import argparse
import math
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFont

W, H, OVER = 1280, 720, 2
BLUE, ORANGE, PALE = (88, 166, 255), (255, 160, 70), (150, 200, 255)


def font(n):
    try:
        return ImageFont.truetype("seguisb.ttf", n * OVER)
    except OSError:
        return ImageFont.load_default(n * OVER)


BIG, MID, SMALL = font(30), font(18), font(14)


def chapters(path):
    """[(its name, [(actors, helpers, what is told)])]"""
    out, now = [], ([], [], [])
    for line in open(path, encoding="utf-8"):
        k, *v = line.split()
        if k == "#":
            out.append((" ".join(v), []))
        elif k == "a":
            n = list(map(float, v[1:6]))
            now[0].append({"id": int(v[0]), "at": n[:3], "face": n[3:], "clip": v[6], "s": float(v[7]), "life": float(v[8]), "energy": float(v[9]), "spares": float(v[10]), "guard": float(v[11]), "charge": float(v[12])})
        elif k == "h":
            now[1].append({"what": v[0], "at": [float(v[1]), float(v[2]), 0], "face": [float(v[3]), float(v[4])], "clip": v[5], "s": float(v[6])})
        elif k == ".":
            out[-1][1].append(now)
            now = ([], [], [])
        else:
            now[2].append((k, *v))
    return out


def mix(a, b, t):
    return [x + (y - x) * t for x, y in zip(a, b)]


def pose(clip, s):
    """Where the hands and feet are (ahead, up, side), how far it leans ahead, how low the hips are."""
    run = math.sin(s * 22)
    stand = dict(r=(0.28, 1.15, 0.18), l=(0.34, 1.25, -0.14), fr=(-0.16, 0, 0.14), fl=(0.16, 0, -0.14), lean=0.06, low=0.04)
    reach = max(0.0, 1 - abs(s - 0.1) / 0.14)
    kinds = {
        "one": dict(r=mix((0.1, 1.2, 0.2), (0.78, 1.35, 0.02), reach), lean=0.1 + 0.15 * reach),
        "two": dict(l=mix((0.1, 1.2, -0.2), (0.78, 1.3, 0), reach), lean=0.1 + 0.15 * reach),
        "three": dict(fr=mix((-0.1, 0, 0.1), (0.95, 1.1, 0), max(0.0, 1 - abs(s - 0.24) / 0.16)), lean=-0.15),
        "air_blow": dict(fr=mix((-0.1, 0.1, 0.1), (0.9, 0.7, 0), reach), lean=-0.1),
        "dash": dict(r=(-0.5, 1.1, 0.2), l=(-0.5, 1.15, -0.2), fr=(0.45 * run, 0.1, 0.1), fl=(-0.45 * run, 0.1, -0.1), lean=0.5),
        "runs": dict(r=(-0.35 * run, 1.0, 0.2), l=(0.35 * run, 1.0, -0.2), fr=(0.45 * run, 0.08, 0.1), fl=(-0.45 * run, 0.08, -0.1), lean=0.28),
        "carries": dict(r=(-0.4, 0.75, 0.3), l=(0.1, 1.0, -0.25), fr=(0.5 * run, 0.1, 0.1), fl=(-0.5 * run, 0.1, -0.1), lean=0.42),
        "gathers": dict(r=(0.3, 0.95, 0.2), l=(0.34, 1.1, 0.12), low=0.12, lean=0.14),
        "lays": dict(r=mix((-0.2, 0.9, 0.25), (0.8, 1.2, 0), min(1, s / 0.1)), lean=0.3),
        "signs": dict(r=(0.3, 1.25, 0.03), l=(0.3, 1.22, -0.03), lean=0.0),
        "guard": dict(r=(0.3, 1.42, 0.08), l=(0.32, 1.36, -0.08), low=0.1),
        "opened": dict(r=(-0.2, 1.1, 0.5), l=(-0.2, 1.05, -0.5), lean=-0.3),
        "hurt": dict(r=(0.1, 1.0, 0.35), l=(0.1, 1.0, -0.35), lean=-0.28),
        "sent": dict(r=(0.5, 1.3, 0.3), l=(0.5, 1.25, -0.3), fr=(0.5, 0.5, 0.1), fl=(0.45, 0.4, -0.1), lean=-0.8),
        "leap": dict(fr=(-0.1, 0.35, 0.1), fl=(0.2, 0.45, -0.1)), "leaps_again": dict(fr=(-0.2, 0.4, 0.1), fl=(0.25, 0.6, -0.1), lean=0.3),
        "falls": dict(r=(0.1, 1.6, 0.4), l=(0.1, 1.6, -0.4)), "lands": dict(low=0.3, lean=0.25), "brakes": dict(low=0.14, lean=-0.1),
        "awakens": dict(r=(-0.15, 0.85, 0.5), l=(-0.15, 0.85, -0.5), low=0.1, lean=-0.05), "swaps": dict(low=0.1),
    }
    return stand | kinds.get(clip, {})


class View:
    """From the side and a little above; it keeps everybody in."""

    def __init__(self, ys):
        self.mid, self.wide, self.up = 0, 0, 0
        self.goes(ys, 0, 1)
        self.lo, self.hi = int(min(ys)) - 14, int(max(ys)) + 14

    def goes(self, ys, high, share=0.07):
        self.mid += ((min(ys) + max(ys)) / 2 - self.mid) * share
        self.wide += (max(7.0, max(ys) - min(ys) + 4.0, high * 3 + 6) - self.wide) * share
        self.up += (high * 0.5 - self.up) * share
        self.back = self.wide * 0.95

    def of(self, p):
        # The camera stands at x = back, 2.6 m up, and looks at the middle, 1 m up.
        dx, dy, dz = self.back - p[0], p[1] - self.mid, p[2] - 2.6 - self.up
        tip = math.atan2(1.6, self.back)
        deep = dx * math.cos(tip) - dz * math.sin(tip)
        up = dx * math.sin(tip) + dz * math.cos(tip)
        f = W * OVER * 0.95 / max(0.5, deep)
        return W * OVER / 2 + dy * f, H * OVER * 0.56 - up * f, f


def bar(d, x, y, w, share, colour, h=10, right=False):
    d.rounded_rectangle([x, y, x + w, y + h], h // 2, fill=(45, 52, 66))
    n = w * min(1, max(0, share))
    if n > h:
        d.rounded_rectangle([x + w - n if right else x, y, x + w if right else x + n, y + h], h // 2, fill=colour)


def draw(title, view, actors, helpers, sparks, word, n):
    im = Image.new("RGB", (W * OVER, H * OVER), (17, 20, 28))
    d = ImageDraw.Draw(im)
    lo, hi = view.lo, view.hi
    for i in range(lo, hi + 1):
        d.line([view.of((-6, i, 0))[:2], view.of((3, i, 0))[:2]], fill=(38, 45, 60), width=OVER)
    for i in range(-6, 4):
        d.line([view.of((i, lo, 0))[:2], view.of((i, hi, 0))[:2]], fill=(38, 45, 60), width=OVER)

    def figure(a, colour):
        x, y, z = a["at"]
        fx, fy = a["face"]
        l = math.hypot(fx, fy) or 1
        fx, fy = fx / l, fy / l
        clip, s = a["clip"], a["s"]
        if clip in ("vanishes", "appears"):
            r = 0.25 + s * 2.2
            for k in range(6):
                px, py, f = view.of((x + r * math.cos(k + s), y + r * math.sin(k * 1.05) * 0.7, 0.5 + 0.28 * k * 0.8))
                g = 0.3 * f * max(0.15, 1 - s * 3)
                d.ellipse([px - g, py - g, px + g, py + g], fill=(120, 128, 145))
            return
        p = pose(clip, s)
        lying = clip in ("lies", "ko", "rises")

        def to(q):
            ahead, up, side = q
            if lying:
                t = min(1, s / 0.33) if clip == "rises" else 0
                ahead, up = ahead + (-up + 0.9) * (1 - t), up * t + (0.15 + abs(ahead) * 0.2) * (1 - t)
            return view.of((x + fx * ahead - fy * side, y + fy * ahead + fx * side, z + up))

        low, lean = p["low"], p["lean"]
        hips, neck = (0, 0.92 - low, 0), (lean * 0.55, 1.46 - low - abs(lean) * 0.12, 0)
        head = (lean * 0.8, 1.66 - low - abs(lean) * 0.2, 0)
        shade = tuple(int(c * 0.62) for c in colour)
        sx, sy, f = view.of((x, y, 0))
        d.ellipse([sx - 0.32 * f, sy - 0.07 * f, sx + 0.32 * f, sy + 0.07 * f], fill=(10, 12, 17))

        def limb(a0, b0, bend, thick, c):
            m = [(u + v) / 2 for u, v in zip(a0, b0)]
            m[0] += bend
            q = [to(a0), to(m), to(b0)]
            w = int(thick * q[0][2])
            d.line([k[:2] for k in q], fill=c, width=w, joint="curve")
            for k in q:
                d.ellipse([k[0] - w / 2, k[1] - w / 2, k[0] + w / 2, k[1] + w / 2], fill=c)
        down = -low * 0.4
        limb((neck[0], neck[1] - 0.06, -0.18), (p["l"][0], p["l"][1] + down, p["l"][2]), -0.1, 0.1, shade)
        limb((0, hips[1], -0.09), p["fl"], 0.1, 0.13, shade)
        limb((0, hips[1], 0.09), p["fr"], 0.1, 0.13, colour)
        limb(hips, neck, 0, 0.26, colour)
        limb((neck[0], neck[1] - 0.06, 0.18), (p["r"][0], p["r"][1] + down, p["r"][2]), -0.1, 0.1, colour)
        hx, hy, f = to(head)
        d.ellipse([hx - 0.13 * f, hy - 0.15 * f, hx + 0.13 * f, hy + 0.15 * f], fill=colour)
        if clip in ("gathers", "carries") or clip == "lays" and s < 0.25:
            ox, oy, f = to((p["r"][0] + 0.14, p["r"][1] + 0.04, p["r"][2]))
            g = (0.07 + 0.16 * a.get("charge", 1)) * f * (1 + 0.08 * math.sin(n * 1.3))
            for k, c in ((1.5, (50, 96, 150)), (1, (120, 190, 255)), (0.55, (235, 246, 255))):
                d.ellipse([ox - g * k, oy - g * k, ox + g * k, oy + g * k], fill=c)
        if clip == "awakens":
            for k in range(3):
                g = (0.7 + 0.25 * k + 0.1 * math.sin(n * 0.5 + k)) * f
                d.ellipse([sx - g, sy - g * 0.22, sx + g, sy + g * 0.22], outline=(255, 205, 90), width=3 * OVER)

    def beast(h):
        x, y, _ = h["at"]
        s, clip = h["s"], h["clip"]
        size = 2.2 * (min(1, s / 0.6) if clip == "hound_rises" else max(0.05, 1 - s / 0.5) if clip == "hound_leaves" else 1)
        a = h["face"][1] or 1
        way = a / abs(a)
        fall = 0.5 * max(0, 1 - abs(s - 0.33) / 0.2) if clip == "hound_strikes" else 0

        def block(y0, y1, z0, z1, c):
            q = [view.of((x, y + way * u * size, v * size))[:2] for u, v in ((y0, z0), (y1, z0), (y1, z1), (y0, z1))]
            d.polygon(q, fill=c)
        c, dark = (170, 140, 220), (110, 88, 150)
        for k in (-0.5, 0.35):
            block(k, k + 0.16, 0, 0.6, dark)
        block(-0.6, 0.6, 0.5, 0.95, c)
        block(0.5, 1.0, 0.75 - fall, 1.2 - fall, c)
        block(0.62, 0.7, 1.2 - fall, 1.38 - fall, c)
        if clip == "hound_strikes" and 0.3 < s < 0.6:
            sx, sy, f = view.of((x, y, 0))
            g = 4.0 * f * min(1, (s - 0.3) / 0.12)
            d.ellipse([sx - g, sy - g * 0.2, sx + g, sy + g * 0.2], outline=(225, 205, 255), width=4 * OVER)

    for h in helpers:
        beast(h) if h["what"] == "hound" else figure(h, PALE)
    for a in actors:
        figure(a, BLUE if a["id"] == 1 else ORANGE)
    for (x, y, z), age, said in sparks:
        px, py, f = view.of((x, y, z + 1.2))
        for k in range(8):
            t = k * math.pi / 4 + 0.3
            d.line([px + math.cos(t) * f * 0.12, py + math.sin(t) * f * 0.12, px + math.cos(t) * f * (0.2 + age * 0.03), py + math.sin(t) * f * (0.2 + age * 0.03)], fill=(255, 240, 190), width=3 * OVER)
        d.text((px, py - f * 0.55 - age * 2 * OVER), said, font=MID, fill=(255, 240, 190), anchor="mm")
    for a in actors:
        left = a["id"] == 1
        w, x = 380 * OVER, 40 * OVER if left else (W - 420) * OVER
        colour = BLUE if left else ORANGE
        d.text((x if left else x + w, 92 * OVER), "FIGHTER " + ("A" if left else "B"), font=SMALL, fill=colour, anchor="lm" if left else "rm")
        bar(d, x, 106 * OVER, w, a["life"], (110, 220, 130) if a["life"] > 0.4 else (255, 110, 100), 12 * OVER, not left)
        bar(d, x, 126 * OVER, w, a["energy"], (90, 190, 255), 9 * OVER, not left)
        bar(d, x, 141 * OVER, w, a["guard"], (225, 230, 240) if a["guard"] > 0.3 else (255, 110, 100), 4 * OVER, not left)
        d.text((x if left else x + w, 162 * OVER), "CHAKRA   GUARD   SUBSTITUTION", font=SMALL, fill=(130, 140, 160), anchor="lm" if left else "rm")
        for k in range(4):
            cx = (x + (14 + 26 * k) * OVER) if left else x + w - (14 + 26 * k) * OVER
            g = 8 * OVER
            d.ellipse([cx - g, 178 * OVER, cx + g, 178 * OVER + 2 * g], outline=(130, 140, 160), width=2 * OVER, fill=(120, 225, 190) if a["spares"] >= k + 1 else None)
    d.text((W * OVER / 2, 40 * OVER), title, font=BIG, fill=(240, 243, 250), anchor="mm")
    d.text((W * OVER / 2, (H - 26) * OVER), "ViceSoulsRuntime: figures de test. Positions, coups et jauges calculés par le moteur à 60 images/s.", font=SMALL, fill=(130, 140, 160), anchor="mm")
    if word:
        d.text((W * OVER / 2, (H - 78) * OVER), word, font=MID, fill=(255, 205, 90), anchor="mm")
    return im.resize((W, H), Image.LANCZOS)


SAID = {256: "PLUS DE SUBSTITUTION", 512: "REFUSÉ : PAS ENCORE SOUS 40 % DE VIE"}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("told")
    ap.add_argument("out")
    ap.add_argument("--sheet")
    ap.add_argument("--slow", type=int, default=1, help="each step this many pictures")
    a = ap.parse_args()
    pipe = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", "60", "-i", "-", "-c:v", "libx264", "-crf", "19", "-pix_fmt", "yuv420p", a.out], stdin=subprocess.PIPE)
    kept = []
    for name, steps in chapters(a.told):
        seen = lambda s: [p["at"][1] for p in (*s[0], *s[1])]  # noqa: E731
        view, sparks, word, until, best = View(seen(steps[0])), [], "", 0, None
        for n, (actors, helpers, told) in enumerate(steps):
            view.goes(seen((actors, helpers)), max(x["at"][2] for x in actors))
            sparks = [(p, g + 1, t) for p, g, t in sparks if g < 16]
            for t in told:
                if t[0] == "hit":
                    who = next((x for x in actors if x["id"] + 100 == int(t[1])), None)
                    if who:
                        sparks.append((who["at"], 0, "GUARD" if int(t[3]) & 2 else f"{float(t[2]):.0f}"))
                    if int(t[3]) & 32:
                        word, until = "GARDE BRISÉE", n + 80
                elif t[0] == "blink":
                    word, until = "SUBSTITUTION : UN STOCK DE MOINS", n + 45
                elif t[0] == "form":
                    word, until = f"ÉVEIL : FORME « {t[2].upper()} »", n + 90
                elif t[0] == "no":
                    word, until = SAID.get(int(t[2]), "REFUSÉ"), n + 45
            im = draw(name, view, actors, helpers, sparks, word if n < until else "", n)
            if sparks and sparks[-1][1] == 3 or best is None and n == len(steps) // 2:
                best = im
            for _ in range(a.slow):
                pipe.stdin.write(im.tobytes())
        kept.append(best)
    pipe.stdin.close()
    if pipe.wait():
        sys.exit("ffmpeg")
    if a.sheet:
        sheet = Image.new("RGB", (3 * 640, (len(kept) + 2) // 3 * 360))
        for i, im in enumerate(kept):
            sheet.paste(im.resize((640, 360)), (i % 3 * 640, i // 3 * 360))
        sheet.save(a.sheet)


if __name__ == "__main__":
    main()
