"""Draws a .vmdl (version 2: atlas textures) from the front, in its bind pose, as the launcher's preview of a look.

Usage: python -I tools/vmdl-portrait.py <model.vmdl> <out.png> [--width 360] [--height 600] [--side front|back]
Plain numpy rasterizer: depth buffer, the atlas texel under each pixel (cut-outs under alpha 0.5 left out), lit by the
normal (a light from the front, above), 3x3 supersampling. Needs numpy and Pillow.
"""
import struct, sys
import numpy as np
from PIL import Image

def load(p):
    b = open(p, "rb").read()
    assert b[:4] == b"VMDL", "not a .vmdl"
    version, n, ns, nv, ni = struct.unpack_from("<IIIII", b, 4)
    stride = 44 if version == 2 else 32
    at = 24 + n * 16 + ns * 4
    raw = np.frombuffer(b, np.uint8, nv * stride, at).reshape(-1, stride)
    at += nv * stride
    pos = raw[:, :12].copy().view(np.float32).reshape(-1, 3).astype(np.float64)
    nor = raw[:, 12:24].copy().view(np.float32).reshape(-1, 3).astype(np.float64)
    col = raw[:, 24:28].astype(np.float64) / 255
    idx = np.frombuffer(b, np.uint32, ni, at).reshape(-1, 3)
    at += ni * 4
    uv = tile = atlas = None
    if version == 2:
        uv = raw[:, 32:40].copy().view(np.float32).reshape(-1, 2).astype(np.float64)
        tile = raw[:, 40].astype(int)
        t, c, r = struct.unpack_from("<III", b, at)
        atlas = (t, c, r, np.frombuffer(b, np.uint8, t * c * t * r * 4, at + 12).reshape(t * r, t * c, 4))
    return pos, nor, col, idx, uv, tile, atlas

def render(path, out, width=360, height=600, side="front", ss=3):
    pos, nor, col, idx, uv, tile, atlas = load(path)
    # Z up; the model faces -Y or +Y: "front" looks at its face.
    lo, hi = pos.min(0), pos.max(0)
    centre = (lo + hi) / 2
    # The face side is where the toes point: the feet (the lowest 6 %) reach further from the ankles that way.
    feet = pos[pos[:, 2] < lo[2] + 0.06 * (hi[2] - lo[2])]
    shins = pos[(pos[:, 2] > lo[2] + 0.10 * (hi[2] - lo[2])) & (pos[:, 2] < lo[2] + 0.20 * (hi[2] - lo[2]))]
    reach = feet[:, 1] - shins[:, 1].mean()
    facing = 1.0 if reach.max() > -reach.min() else -1.0
    if side == "back":
        facing = -facing
    W, H = width * ss, height * ss
    span = max((hi[2] - lo[2]) / (H * 0.94), (hi[0] - lo[0]) / (W * 0.94))
    # Looking along -facing*Y: screen x = model x (mirrored when looking from -Y), screen y down = -z.
    sx = (pos[:, 0] - centre[0]) * (-facing) / span + W / 2
    sy = (centre[2] - pos[:, 2]) / span + H / 2
    depth = pos[:, 1] * facing          # larger = nearer the camera
    zbuf = np.full((H, W), -np.inf)
    img = np.zeros((H, W, 4))
    light = np.array([0.3 * -facing, facing * 0.8, 0.55]); light /= np.linalg.norm(light)
    for a, b_, c in idx:
        xs, ys = sx[[a, b_, c]], sy[[a, b_, c]]
        x0, x1 = int(max(0, np.floor(xs.min()))), int(min(W - 1, np.ceil(xs.max())))
        y0, y1 = int(max(0, np.floor(ys.min()))), int(min(H - 1, np.ceil(ys.max())))
        if x0 > x1 or y0 > y1:
            continue
        den = (ys[1] - ys[2]) * (xs[0] - xs[2]) + (xs[2] - xs[1]) * (ys[0] - ys[2])
        if abs(den) < 1e-12:
            continue
        gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
        w0 = ((ys[1] - ys[2]) * (gx - xs[2]) + (xs[2] - xs[1]) * (gy - ys[2])) / den
        w1 = ((ys[2] - ys[0]) * (gx - xs[2]) + (xs[0] - xs[2]) * (gy - ys[2])) / den
        w2 = 1 - w0 - w1
        inside = (w0 >= 0) & (w1 >= 0) & (w2 >= 0)
        if not inside.any():
            continue
        d = w0 * depth[a] + w1 * depth[b_] + w2 * depth[c]
        sub = zbuf[y0:y1 + 1, x0:x1 + 1]
        keep = inside & (d > sub)
        if not keep.any():
            continue
        n = w0[..., None] * nor[a] + w1[..., None] * nor[b_] + w2[..., None] * nor[c]
        n /= np.linalg.norm(n, axis=-1, keepdims=True) + 1e-9
        shade = 0.45 + 0.65 * np.clip(np.abs(n @ light), 0, 1)
        if atlas is not None and tile[a] != 255:
            t, cols, rows, tex = atlas
            u = w0 * uv[a, 0] + w1 * uv[b_, 0] + w2 * uv[c, 0]
            v = w0 * uv[a, 1] + w1 * uv[b_, 1] + w2 * uv[c, 1]
            tx0, ty0 = (tile[a] % cols) * t, (tile[a] // cols) * t
            px = (tx0 + np.clip(u - np.floor(u), 0, 0.9999) * t).astype(int)
            py = (ty0 + np.clip(v - np.floor(v), 0, 0.9999) * t).astype(int)
            texel = tex[py, px].astype(np.float64) / 255
            keep &= texel[..., 3] >= 0.5
            rgb = texel[..., :3]
        else:
            rgb = np.broadcast_to(col[a, :3], gx.shape + (3,))
        sub[keep] = d[keep]
        patch = img[y0:y1 + 1, x0:x1 + 1]
        patch[keep, :3] = np.clip(rgb[keep] * shade[keep][:, None], 0, 1)
        patch[keep, 3] = 1
    small = img.reshape(height, ss, width, ss, 4).mean((1, 3))
    Image.fromarray((small * 255).astype(np.uint8), "RGBA").save(out)

if __name__ == "__main__":
    a = sys.argv[1:]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    render(a[0], a[1], int(opt("--width", 360)), int(opt("--height", 600)), opt("--side", "front"))
