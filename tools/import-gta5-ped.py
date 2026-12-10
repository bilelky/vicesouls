"""LOCAL (04/12/2026): turn a GTA V PC add-on ped (.ydd drawables, .ytd textures, .yft skeleton) into a .vmdl (version 2)
for our own models drawn over a hidden character (docs/custom/MOD_MENU_MODEL_SWAP.md). The files are read as data only
(scripts/rsc7.py). Unlike scripts/prepare-model.py, nothing is guessed from the geometry: the joints' bind positions come
from the ped's skeleton, and each vertex keeps its own skinning, each bone folded onto the segment of the bone it hangs
from (facial bones on the skull, roll bones on their limb), the two heaviest segments kept. Since 04/12 the skull and
both hands are segments of their own, turned by virtual joints along their bones' local axes, and so is each finger bone.

Usage: python scripts/import-gta5-ped.py <folder> <base name> <out path without extension> [--parts a,b,...] [--tile N]
  --parts: the drawables to keep, by name (head_000_r, uppr_000_u, ...) or hash; default: every one, but only the first
           of each component (head, uppr, lowr, feet, hand, ...).
Writes <out>.vmdl, <out>-atlas.png, <out>.png (front and side preview coloured by texture).
"""
import os
import sys

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rsc7  # noqa: E402


JOINTS = [
    "SKEL_Pelvis", "SKEL_Spine3", "SKEL_Neck_1", "SKEL_Head",
    "SKEL_R_UpperArm", "SKEL_R_Forearm", "SKEL_R_Hand",
    "SKEL_L_UpperArm", "SKEL_L_Forearm", "SKEL_L_Hand",
    "SKEL_R_Thigh", "SKEL_R_Calf", "SKEL_R_Foot", "SKEL_R_Toe0",
    "SKEL_L_Thigh", "SKEL_L_Calf", "SKEL_L_Foot", "SKEL_L_Toe0",
    # Virtual joints (04/12): 10 cm along a local axis of the head or a hand (victory_modmenu::scene::virtual_joint),
    # read in the game with GET_PED_BONE_COORDS; the same axes on both skeletons (session 2026-12-04_00-37-06_gojo-sonde).
    "SKEL_Head+Y", "SKEL_Head+Z", "SKEL_R_Hand+X", "SKEL_R_Hand+Y", "SKEL_L_Hand+X", "SKEL_L_Hand+Y",
    # The fingers (04/12), thumb to little finger, three joints and a tip each (victory_modmenu::scene::is_tip): the
    # tip 10 cm on from the last joint along the last two, as the game adapter makes it.
] + [f"SKEL_{s}_Finger{f}{k}" for s in "RL" for f in range(5) for k in ("0", "1", "2", "_Tip")]
VIRTUAL_METRES = 0.1
J = {n: i for i, n in enumerate(JOINTS)}
HIPS, SHOULDERS, OWN, ACROSS_HAND, ALONG_PALM = 0, 1, 2, 3, 4
# (name, start, end, secondary, the joint of an OWN secondary): OWN takes the frame's y from the start to that joint, so
# the skull and the hands turn with their own bone.
SEGMENTS = [
    ("pelvis", "SKEL_Pelvis", "SKEL_Spine3", HIPS, None),
    ("chest", "SKEL_Spine3", "SKEL_Neck_1", SHOULDERS, None),
    ("neck", "SKEL_Neck_1", "SKEL_Head", SHOULDERS, None),
    ("r_upperarm", "SKEL_R_UpperArm", "SKEL_R_Forearm", SHOULDERS, None),
    ("r_forearm", "SKEL_R_Forearm", "SKEL_R_Hand", SHOULDERS, None),
    ("l_upperarm", "SKEL_L_UpperArm", "SKEL_L_Forearm", SHOULDERS, None),
    ("l_forearm", "SKEL_L_Forearm", "SKEL_L_Hand", SHOULDERS, None),
    ("r_thigh", "SKEL_R_Thigh", "SKEL_R_Calf", HIPS, None),
    ("r_calf", "SKEL_R_Calf", "SKEL_R_Foot", HIPS, None),
    ("r_foot", "SKEL_R_Foot", "SKEL_R_Toe0", HIPS, None),
    ("l_thigh", "SKEL_L_Thigh", "SKEL_L_Calf", HIPS, None),
    ("l_calf", "SKEL_L_Calf", "SKEL_L_Foot", HIPS, None),
    ("l_foot", "SKEL_L_Foot", "SKEL_L_Toe0", HIPS, None),
    ("skull", "SKEL_Head", "SKEL_Head+Y", OWN, "SKEL_Head+Z"),
    ("r_hand", "SKEL_R_Hand", "SKEL_R_Hand+X", OWN, "SKEL_R_Hand+Y"),
    ("l_hand", "SKEL_L_Hand", "SKEL_L_Hand+X", OWN, "SKEL_L_Hand+Y"),
] + [
    # Each finger's three bones (04/12): turned about the finger by the hand's own frame (skinned::frames secondaries 3
    # and 4: across the hand for the fingers, along the palm for the thumb), from the hand's "along" joint.
    (f"{s.lower()}_f{f}{k}", f"SKEL_{s}_Finger{f}{k}", f"SKEL_{s}_Finger{f}{k + 1}" if k < 2 else f"SKEL_{s}_Finger{f}_Tip",
     ALONG_PALM if f == 0 else ACROSS_HAND, f"SKEL_{s}_Hand+X")
    for s in "RL" for f in range(5) for k in range(3)
]
S = {s[0]: i for i, s in enumerate(SEGMENTS)}
# The bone that starts a segment's influence; any other bone takes the segment of its nearest listed ancestor.
OWNER = {
    "SKEL_ROOT": "pelvis", "SKEL_Pelvis": "pelvis", "SKEL_Spine_Root": "pelvis", "SKEL_Spine0": "pelvis",
    "SKEL_Spine1": "pelvis", "SKEL_Spine2": "chest", "SKEL_Spine3": "chest", "SKEL_Neck_1": "neck", "RB_Neck_1": "neck",
    "SKEL_Head": "skull", "SKEL_R_Clavicle": "chest", "SKEL_L_Clavicle": "chest",
    "SKEL_R_UpperArm": "r_upperarm", "SKEL_R_Forearm": "r_forearm", "SKEL_R_Hand": "r_hand",
    "SKEL_L_UpperArm": "l_upperarm", "SKEL_L_Forearm": "l_forearm", "SKEL_L_Hand": "l_hand",
    "SKEL_R_Thigh": "r_thigh", "SKEL_R_Calf": "r_calf", "SKEL_R_Foot": "r_foot", "SKEL_R_Toe0": "r_foot",
    "SKEL_L_Thigh": "l_thigh", "SKEL_L_Calf": "l_calf", "SKEL_L_Foot": "l_foot", "SKEL_L_Toe0": "l_foot",
    # Roll bones hang from the joint above but turn with the limb below it.
    "RB_R_ForeArmRoll": "r_forearm", "RB_L_ForeArmRoll": "l_forearm", "RB_R_ArmRoll": "r_upperarm",
    "RB_L_ArmRoll": "l_upperarm", "RB_R_ThighRoll": "r_thigh", "RB_L_ThighRoll": "l_thigh",
    "MH_R_Elbow": "r_forearm", "MH_L_Elbow": "l_forearm", "MH_R_Knee": "r_calf", "MH_L_Knee": "l_calf",
}
OWNER.update({f"SKEL_{s}_Finger{f}{k}": f"{s.lower()}_f{f}{k}" for s in "RL" for f in range(5) for k in range(3)})
COMPONENTS = ["head", "berd", "hair", "uppr", "lowr", "hand", "feet", "teef", "accs", "task", "decl", "jbib"]


def joaat(name):
    h = 0
    for c in name.lower().encode():
        h = (h + c) & 0xFFFFFFFF
        h = (h + (h << 10)) & 0xFFFFFFFF
        h ^= h >> 6
    h = (h + (h << 3)) & 0xFFFFFFFF
    h ^= h >> 11
    return (h + (h << 15)) & 0xFFFFFFFF


KNOWN = {joaat(f"{c}_{i:03d}_{s}"): f"{c}_{i:03d}_{s}" for c in COMPONENTS for i in range(16) for s in "ru"}


def quat_matrix(q):
    x, y, z, w = q
    return np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
                     [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
                     [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])


def world_transforms(bones):
    """Bind rotations and positions of every bone (bones listed parents first)."""
    rot, pos = [None] * len(bones), [None] * len(bones)
    for i, b in enumerate(bones):
        r, t = quat_matrix(b["rot"]), np.array(b["tr"])
        p = b["parent"]
        if p < 0:
            rot[i], pos[i] = r, t
        else:
            rot[i], pos[i] = rot[p] @ r, pos[p] + rot[p] @ t
    return rot, np.array(pos)


def joint_position(name, names, rot, pos):
    """A joint of JOINTS in the bind pose: its bone's position, or for a virtual joint the point along its local axis,
    or for a fingertip the point 10 cm on from the finger's last joint along its last two."""
    if name.endswith("_Tip"):
        last, before = pos[names[name[:-4] + "2"]], pos[names[name[:-4] + "1"]]
        d = last - before
        return last + d / max(np.linalg.norm(d), 1e-6) * VIRTUAL_METRES
    bone, _, axis = name.partition("+")
    i = names[bone]
    if not axis:
        return pos[i]
    return pos[i] + rot[i][:, "XYZ".index(axis)] * VIRTUAL_METRES


def segment_of(bones):
    out = []
    for b in bones:
        k = b
        while k["name"] not in OWNER and k["parent"] >= 0:
            k = bones[k["parent"]]
        out.append(S[OWNER.get(k["name"], "pelvis")])
    return np.array(out)


def main():
    args = sys.argv[1:]
    parts, tile_size = None, 1024
    while "--parts" in args or "--tile" in args:
        for flag in ("--parts", "--tile"):
            if flag in args:
                k = args.index(flag)
                if flag == "--parts":
                    parts = args[k + 1].split(",")
                else:
                    tile_size = int(args[k + 1])
                del args[k:k + 2]
    folder, base, out = args
    r, drawables = rsc7.drawable_dictionary(os.path.join(folder, base + ".ydd"))
    bones = rsc7.fragment_skeleton(os.path.join(folder, base + ".yft"))
    textures = rsc7.texture_dictionary(os.path.join(folder, base + ".ytd"))
    names = {b["name"]: i for i, b in enumerate(bones)}
    wrot, wpos = world_transforms(bones)
    seg = segment_of(bones)
    joints = np.array([joint_position(n, names, wrot, wpos) for n in JOINTS])
    chosen, seen = [], set()
    for h, d in drawables:
        name = KNOWN.get(h, f"{h:08x}")
        comp = name.split("_")[0]
        if parts is not None:
            if name in parts or f"{h:08x}" in parts:
                chosen.append((name, d))
        elif comp not in seen:
            seen.add(comp)
            chosen.append((name, d))
    print("drawables:", ", ".join(KNOWN.get(h, f"{h:08x}") for h, _ in drawables), "| kept:", ", ".join(n for n, _ in chosen))
    tiles, tile_of_tex = [], {}
    pos, nor, col, bind, uvs, tiles_of, idx_all = [], [], [], [], [], [], []
    base_v = 0
    for name, d in chosen:
        shaders = rsc7.read_shaders(r, d)
        for geos, sids, _ in rsc7.read_models(r, d):
            for g, sid in zip(geos, sids):
                v = g["v"]
                n = len(v["position"])
                diff = shaders[sid][1].get(0xF1FE2B71, ("tex", None))[1] if sid < len(shaders) else None
                tile, img = 255, None
                if diff in textures:
                    if diff not in tile_of_tex:
                        fmt, w, h_, stride, _, data = textures[diff]
                        img = rsc7.decode_texture(fmt, w, h_, stride, data)
                        tile_of_tex[diff] = (len(tiles), img)
                        tiles.append(img.resize((tile_size, tile_size), Image.LANCZOS))
                    tile, img = tile_of_tex[diff]
                uv = v.get("texcoord0", np.zeros((n, 2)))
                if img is not None:
                    arr = np.asarray(img)
                    tw, th = img.size
                    u = np.clip((uv[:, 0] % 1.0) * (tw - 1), 0, tw - 1).astype(int)
                    vv = np.clip((uv[:, 1] % 1.0) * (th - 1), 0, th - 1).astype(int)
                    c = arr[vv, u, :3]
                else:
                    c = np.full((n, 3), 200)
                # Skinning: blend weights and indices are both 4-byte colours, in the same component order.
                wts = v["blendweights"] / 255.0
                ids = v["blendindices"].astype(int)
                bone_ids = np.array(g["bone_ids"]) if g["bone_ids"] else np.arange(len(bones))
                acc = np.zeros((n, len(SEGMENTS)))
                for k in range(4):
                    b = bone_ids[np.clip(ids[:, k], 0, len(bone_ids) - 1)]
                    np.add.at(acc, (np.arange(n), seg[np.clip(b, 0, len(bones) - 1)]), wts[:, k])
                order = np.argsort(-acc, axis=1)
                s0, s1 = order[:, 0], order[:, 1]
                a0 = acc[np.arange(n), s0]
                a1 = acc[np.arange(n), s1]
                s1 = np.where(a1 > 0, s1, s0)
                w0 = np.clip(np.round(a0 / np.maximum(a0 + a1, 1e-9) * 255), 0, 255).astype(int)
                pos.append(v["position"])
                nm = v.get("normal", np.zeros((n, 3)))
                nor.append(nm / np.maximum(np.linalg.norm(nm, axis=1, keepdims=True), 1e-9))
                col.append(np.c_[c, np.full(n, 255)].astype(np.uint8))
                bind.append(np.c_[s0, s1, w0, 255 - w0].astype(np.uint8))
                uvs.append(uv.astype(np.float32))
                tiles_of.append(np.full(n, tile, dtype=np.uint8))
                idx_all.append(g["idx"] + base_v)
                base_v += n
                print(f"  {name}: {n} vertices, {len(g['idx']) // 3} triangles, texture {diff}")
    pos, nor, col, bind = np.vstack(pos).astype(np.float32), np.vstack(nor).astype(np.float32), np.vstack(col), np.vstack(bind)
    # GTA V peds are bound facing -y with their right hand at -x: turned half a turn about z into the title's frame
    # (facing +y, right at +x), as scripts/prepare-model.py writes it (frames come from joints, so only the preview cares).
    pos[:, :2] *= -1
    nor[:, :2] *= -1
    joints = joints.copy()
    joints[:, :2] *= -1
    idx = np.concatenate(idx_all).astype(np.uint32)
    uvs, tiles_of = np.vstack(uvs), np.concatenate(tiles_of)
    cols = max(1, int(np.ceil(np.sqrt(len(tiles)))))
    rows = max(1, int(np.ceil(len(tiles) / cols)))
    atlas = Image.new("RGBA", (cols * tile_size, rows * tile_size), (255, 255, 255, 255))
    for k, t in enumerate(tiles):
        atlas.paste(t, ((k % cols) * tile_size, (k // cols) * tile_size))
    import struct
    with open(out + ".vmdl", "wb") as f:
        f.write(struct.pack("<4sIIIII", b"VMDL", 2, len(JOINTS), len(SEGMENTS), len(pos), len(idx)))
        for n_, q in zip(JOINTS, joints):
            f.write(struct.pack("<I3f", joaat(n_), *q))
        for _, a, b, sec, other in SEGMENTS:
            f.write(struct.pack("<4B", J[a], J[b], sec, J[other] if other else 0))
        vert = np.zeros(len(pos), dtype=[("p", "<f4", 3), ("n", "<f4", 3), ("c", "u1", 4), ("b", "u1", 4),
                                         ("uv", "<f4", 2), ("t", "u1", 4)])
        vert["p"], vert["n"], vert["c"], vert["b"], vert["uv"] = pos, nor, col, bind, uvs
        vert["t"][:, 0] = tiles_of
        f.write(vert.tobytes())
        f.write(idx.tobytes())
        f.write(struct.pack("<III", tile_size, cols, rows))
        f.write(np.asarray(atlas, dtype=np.uint8).tobytes())
    atlas.save(out + "-atlas.png")
    preview(out + ".png", pos, col, joints, idx)
    for n_, q in zip(JOINTS, joints):
        print(f"{n_:16s} {q[0]:+.3f} {q[1]:+.3f} {q[2]:+.3f}")
    counts = np.bincount(bind[:, 0], minlength=len(SEGMENTS))
    print("vertices", len(pos), "triangles", len(idx) // 3, "atlas", len(tiles), "tiles", cols, "x", rows, "of", tile_size,
          "per segment", {SEGMENTS[i][0]: int(c) for i, c in enumerate(counts)})


def preview(path, pos, col, joints, idx):
    """Front (x, z) and side (y, z) views, flat-shaded triangles in their sampled colours, far ones first."""
    size, scale = 700, 300.0
    im = Image.new("RGB", (size * 2, size), (20, 20, 26))
    dr = ImageDraw.Draw(im)
    tri = idx.reshape(-1, 3)
    mid = (joints[J["SKEL_Head"]][2] + joints[J["SKEL_R_Foot"]][2]) / 2
    for view, (ax, depth, sign) in enumerate(((0, 1, 1), (1, 0, -1))):
        ox, oz = size * view + size // 2, size // 2
        dz = pos[tri, depth].mean(1) * sign
        for t in tri[np.argsort(-dz)]:
            pts = [(ox + pos[k, ax] * scale * (1 if view == 0 else 1), oz - (pos[k, 2] - mid) * scale) for k in t]
            c = col[t].mean(0).astype(int)
            dr.polygon(pts, fill=(int(c[0]), int(c[1]), int(c[2])))
        for q in joints:
            x, z = ox + q[ax] * scale, oz - (q[2] - mid) * scale
            dr.line((x - 4, z, x + 4, z), fill=(255, 0, 0))
            dr.line((x, z - 4, x, z + 4), fill=(255, 0, 0))
    im.save(path)


if __name__ == "__main__":
    main()
