"""LOCAL (06/12/2026): turn a GTA San Andreas ped (RenderWare .dff clump + .txd textures, PC D3D9) into a .vmdl
(version 2) for our own models drawn over a hidden character (docs/custom/MOD_MENU_MODEL_SWAP.md), the same file and
atlas as scripts/import-gta5-ped.py writes: the same JOINTS and SEGMENTS (pelvis, chest, ..., l_f42), the same tiles.
The files are read as data only (run it with python -I; nothing in them is executed).

What is read:
- the clump's frame list: each frame's matrix, parent and name (0x253F2FE), its HAnim PLG (0x11E: the bone ids, and
  on the root the hierarchy whose order the skin's bone indices follow);
- the geometry list: vertices, normals, texture coordinates, triangles, material list and texture names, the skin PLG
  (0x116: four bone indices and weights per vertex, each bone's inverse bind matrix);
- the .txd: DXT1/3/5 and 32-bit textures (decoded through a DDS header).

San Andreas' skeleton (32 bones, one finger joint and a tip per hand, no thumb) is mapped onto ours:
- the body's joints are the SA bones of the same role (Spine1 stands for SKEL_Spine3, the chest), but SKEL_Neck_1,
  moved up the spine to where the reference skeleton has it relative to the shoulders (SA's Neck bone is at the base of
  the neck: drawn on the game's skeleton, the shoulders and trapezius rose over the arms, the head sunk in them);
- the virtual joints of the head and hands (10 cm along a GTA V bone's local axes, read in the game) are rebuilt from
  each bone's anatomical directions (up the head, its front; along the hand, the palm's normal), because SA's local
  axes are not GTA V's (--ref <a .vmdl of import-gta5-ped.py> takes those directions from a GTA V skeleton);
- the hand is brought to the reference's size (SA's is 1.4 times as long); SA's "Finger" and "Finger01" carry the
  four fingers together and the thumb is skinned on the hand: each finger and the thumb get three bones of their own,
  fitted to the mesh (fit_fingers: the fingers sorted across the hand, their middle lines and tips; the thumb out of
  the palm), the hand's bindings then smoothed over the mesh's edges (smooth_hand). The joints are in GTA V's sense
  (Finger20 the knuckle; the game's skeleton is moved to it by darner_modmenu::scene::fingers_from_title).

Usage: python -I scripts/import-sa-dff.py <model.dff> <textures.txd> <out path without extension>
           [--ref ref.vmdl] [--tile N] [--neck-shorter M (0.02)] [--dump]
Writes <out>.vmdl, <out>-atlas.png, <out>.png (front and side) and <out>-face.png (the head, front and side).
"""
import importlib.util
import io
import os
import struct
import sys

import numpy as np
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("import_gta5_ped", os.path.join(HERE, "import-gta5-ped.py"))
gta5 = importlib.util.module_from_spec(spec)
sys.path.insert(0, HERE)
spec.loader.exec_module(gta5)
JOINTS, SEGMENTS, J, S = gta5.JOINTS, gta5.SEGMENTS, gta5.J, gta5.S

# ---------------------------------------------------------------------------------------------------------------- RW

CLUMP, STRUCT, STRING, EXTENSION, TEXTURE, MATERIAL, MATERIAL_LIST = 0x10, 0x1, 0x2, 0x3, 0x6, 0x7, 0x8
FRAME_LIST, GEOMETRY, GEOMETRY_LIST, ATOMIC = 0xE, 0xF, 0x1A, 0x14
HANIM, SKIN, BIN_MESH, FRAME_NAME = 0x11E, 0x116, 0x50E, 0x253F2FE
TEX_DICTIONARY, TEX_NATIVE = 0x16, 0x15


def chunks(buf, off, end):
    """The chunks between off and end: (type, body offset, body size, version)."""
    while off + 12 <= end:
        t, size, ver = struct.unpack_from("<III", buf, off)
        body = off + 12
        if body + size > end:
            raise ValueError(f"chunk {t:#x} at {off} runs past its parent")
        yield t, body, size, ver
        off = body + size


def child(buf, body, size, kind):
    return [(b, s) for t, b, s, _ in chunks(buf, body, body + size) if t == kind]


def read_frames(buf, body, size):
    """Frame list: per frame its 3x3 matrix (rows right, up, at), position, parent, name, HAnim bone id, and the
    HAnim hierarchy (bone id, index, type) found on the root bone."""
    (sb, _), = child(buf, body, size, STRUCT)
    n = struct.unpack_from("<I", buf, sb)[0]
    frames = []
    for i in range(n):
        v = struct.unpack_from("<12fiI", buf, sb + 4 + i * 56)
        frames.append({"rot": np.array(v[0:9]).reshape(3, 3), "pos": np.array(v[9:12]), "parent": v[12],
                       "name": f"frame{i}", "bone": None})
    exts = child(buf, body, size, EXTENSION)
    hierarchy = None
    for i, (eb, es) in enumerate(exts[:n]):
        for t, b, s, _ in chunks(buf, eb, eb + es):
            if t == FRAME_NAME:
                frames[i]["name"] = buf[b:b + s].split(b"\0")[0].decode("latin1").strip()
            elif t == HANIM:
                _, bone_id, count = struct.unpack_from("<iii", buf, b)
                frames[i]["bone"] = bone_id
                if count > 0:
                    hierarchy = [struct.unpack_from("<iii", buf, b + 20 + k * 12) for k in range(count)]
    return frames, hierarchy


def world(frames):
    """Each frame's world matrix (rows: right, up, at) and position (frames listed parents first)."""
    for f in frames:
        p = f["parent"]
        if p < 0:
            f["wrot"], f["wpos"] = f["rot"], f["pos"]
        else:
            q = frames[p]
            f["wrot"] = f["rot"] @ q["wrot"]
            f["wpos"] = q["wpos"] + f["pos"] @ q["wrot"]


def read_materials(buf, body, size):
    """Each material's texture name (None: untextured) and colour."""
    (sb, _), = child(buf, body, size, STRUCT)
    n = struct.unpack_from("<I", buf, sb)[0]
    refs = struct.unpack_from(f"<{n}i", buf, sb + 4)
    mats = []
    for mb, ms in child(buf, body, size, MATERIAL):
        (msb, _), = child(buf, mb, ms, STRUCT)
        colour = tuple(buf[msb + 4:msb + 8])
        textured = struct.unpack_from("<i", buf, msb + 12)[0]
        name = None
        if textured:
            (tb, ts), = child(buf, mb, ms, TEXTURE)
            strings = child(buf, tb, ts, STRING)
            name = buf[strings[0][0]:strings[0][0] + strings[0][1]].split(b"\0")[0].decode("latin1")
        mats.append((name, colour))
    # A reference of -1 is the next material written; any other repeats an earlier one.
    out, fresh = [], iter(mats)
    for r in refs:
        out.append(next(fresh) if r < 0 else out[r])
    return out


def read_geometry(buf, body, size):
    (sb, ss), = child(buf, body, size, STRUCT)
    flags, n_uv, native, n_tri, n_vert, n_morph = struct.unpack_from("<HBBiii", buf, sb)
    if native:
        raise ValueError("native (platform) geometry is not read")
    if n_uv == 0:
        n_uv = 2 if flags & 0x80 else 1 if flags & 0x4 else 0
    p = sb + 16
    colours = None
    if flags & 0x8:
        colours = np.frombuffer(buf, np.uint8, n_vert * 4, p).reshape(-1, 4)
        p += n_vert * 4
    uvs = []
    for _ in range(n_uv):
        uvs.append(np.frombuffer(buf, np.float32, n_vert * 2, p).reshape(-1, 2).copy())
        p += n_vert * 8
    tris = np.frombuffer(buf, np.uint16, n_tri * 4, p).reshape(-1, 4).astype(np.int64)
    p += n_tri * 8
    p += 16  # bounding sphere
    has_v, has_n = struct.unpack_from("<II", buf, p)
    p += 8
    pos = np.frombuffer(buf, np.float32, n_vert * 3, p).reshape(-1, 3).copy() if has_v else None
    p += n_vert * 12 if has_v else 0
    nor = np.frombuffer(buf, np.float32, n_vert * 3, p).reshape(-1, 3).copy() if has_n else None
    (mb, ms), = child(buf, body, size, MATERIAL_LIST)
    mats = read_materials(buf, mb, ms)
    skin, mesh = None, None
    for eb, es in child(buf, body, size, EXTENSION):
        for t, b, s, _ in chunks(buf, eb, eb + es):
            if t == SKIN:
                n_bones, n_used, max_w = buf[b], buf[b + 1], buf[b + 2]
                q = b + 4 + n_used
                ids = np.frombuffer(buf, np.uint8, n_vert * 4, q).reshape(-1, 4).astype(int)
                q += n_vert * 4
                wts = np.frombuffer(buf, np.float32, n_vert * 4, q).reshape(-1, 4).copy()
                q += n_vert * 16
                # Each inverse bind matrix is 16 floats, preceded by a 4-byte marker in files whose matrices are
                # interleaved with it (older exporters): told apart by the size left.
                left = b + s - q
                marked = left >= n_bones * 68
                inv = []
                for k in range(n_bones):
                    if marked:
                        q += 4
                    inv.append(np.frombuffer(buf, np.float32, 16, q).reshape(4, 4).copy())
                    q += 64
                skin = {"ids": ids, "wts": wts, "inv": inv, "max_w": max_w}
            elif t == BIN_MESH:
                strip, n_split, _ = struct.unpack_from("<III", buf, b)
                q = b + 12
                mesh = []
                for _ in range(n_split):
                    n_idx, mat = struct.unpack_from("<II", buf, q)
                    q += 8
                    mesh.append((strip, mat, np.frombuffer(buf, np.uint32, n_idx, q).astype(np.int64)))
                    q += n_idx * 4
    # Triangles: the bin mesh (split by material, what the game draws) when there is one: the struct's material ids
    # are all 0 in some exporters' files (Gojo.dff); else the struct's (v2, v1, material, v3).
    if not mesh:
        tri, tri_mat = tris[:, [1, 0, 3]], tris[:, 2]
    else:
        tl, ml = [], []
        for strip, mat, ix in mesh or []:
            if strip:
                for k in range(len(ix) - 2):
                    a, b_, c = ix[k], ix[k + 1], ix[k + 2]
                    if a == b_ or b_ == c or a == c:
                        continue
                    tl.append((a, b_, c) if k % 2 == 0 else (b_, a, c))
                    ml.append(mat)
            else:
                for k in range(0, len(ix) - 2, 3):
                    tl.append(tuple(ix[k:k + 3]))
                    ml.append(mat)
        tri, tri_mat = np.array(tl, dtype=np.int64), np.array(ml, dtype=np.int64)
    return {"pos": pos, "nor": nor, "uv": uvs[0] if uvs else np.zeros((n_vert, 2), np.float32), "colours": colours,
            "tri": tri, "tri_mat": tri_mat, "mats": mats, "skin": skin, "flags": flags}


# SA peds' vertices and bind bones lie in the skin's space: x up, y front, z the left side (the Root bone turns it
# upright in the game). Rows of TO_TITLE take it to the title's frame: x right, y front, z up.
TO_TITLE = np.array([[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]])


def read_dff(path):
    buf = open(path, "rb").read()
    (cb, cs), = [(b, s) for t, b, s, _ in chunks(buf, 0, len(buf)) if t == CLUMP][:1]
    (fb, fs), = child(buf, cb, cs, FRAME_LIST)
    frames, hierarchy = read_frames(buf, fb, fs)
    (gb, gs), = child(buf, cb, cs, GEOMETRY_LIST)
    geos = [read_geometry(buf, b, s) for b, s in child(buf, gb, gs, GEOMETRY)]
    atomics = []
    for ab, as_ in child(buf, cb, cs, ATOMIC):
        (sb, _), = child(buf, ab, as_, STRUCT)
        atomics.append(struct.unpack_from("<ii", buf, sb))
    world(frames)
    for f in frames:
        f["wpos"] = TO_TITLE @ f["wpos"]
    for g in geos:
        g["pos"] = g["pos"] @ TO_TITLE.T
        if g["nor"] is not None:
            g["nor"] = g["nor"] @ TO_TITLE.T
    return frames, hierarchy, geos, atomics


# --------------------------------------------------------------------------------------------------------------- TXD

def dds(fourcc, w, h, data):
    hdr = struct.pack("<4sIIIIIII44xII4sIIIIIIIIII", b"DDS ", 124, 0x1007, h, w, len(data), 0, 1,
                      32, 4, fourcc, 0, 0, 0, 0, 0, 0x1000, 0, 0, 0, 0)
    return Image.open(io.BytesIO(hdr + data))


def read_txd(path):
    """Every texture of a RenderWare texture dictionary (PC D3D9 natives): name -> RGBA image (the first level)."""
    buf = open(path, "rb").read()
    out = {}

    def walk(off, end):
        for t, body, size, _ in chunks(buf, off, end):
            if t == TEX_DICTIONARY:
                walk(body, body + size)
            elif t == TEX_NATIVE:
                (p, _), = child(buf, body, size, STRUCT)
                name = buf[p + 8:p + 40].split(b"\0")[0].decode("latin1")
                _, d3d = struct.unpack_from("<II", buf, p + 72)
                w, h, depth, _, _, _ = struct.unpack_from("<HHBBBB", buf, p + 80)
                lsize = struct.unpack_from("<I", buf, p + 88)[0]
                data = buf[p + 92:p + 92 + lsize]
                fc = struct.pack("<I", d3d)
                img = None
                if fc in (b"DXT1", b"DXT3", b"DXT5"):
                    img = dds(fc, w, h, data).convert("RGBA")
                elif depth == 32:
                    img = Image.frombytes("RGBA", (w, h), data[:w * h * 4], "raw", "BGRA")
                if img is not None:
                    out[name.lower()] = img
    walk(0, len(buf))
    return out


# ----------------------------------------------------------------------------------------------------------- mapping

# The SA bone each of our body joints stands on (frame names, as SA's exporter writes them, spaces trimmed).
SA_JOINT = {
    "SKEL_Pelvis": "Pelvis", "SKEL_Spine3": "Spine1", "SKEL_Neck_1": "Neck", "SKEL_Head": "Head",
    "SKEL_R_UpperArm": "R UpperArm", "SKEL_R_Forearm": "R ForeArm", "SKEL_R_Hand": "R Hand",
    "SKEL_L_UpperArm": "L UpperArm", "SKEL_L_Forearm": "L ForeArm", "SKEL_L_Hand": "L Hand",
    "SKEL_R_Thigh": "R Thigh", "SKEL_R_Calf": "R Calf", "SKEL_R_Foot": "R Foot", "SKEL_R_Toe0": "R Toe0",
    "SKEL_L_Thigh": "L Thigh", "SKEL_L_Calf": "L Calf", "SKEL_L_Foot": "L Foot", "SKEL_L_Toe0": "L Toe0",
}
# The segment each SA bone's vertices follow (a bone not listed takes its nearest listed ancestor's).
SA_OWNER = {
    "Root": "pelvis", "Pelvis": "pelvis", "Spine": "pelvis", "Belly": "pelvis", "Spine1": "chest",
    "L breast": "chest", "R breast": "chest", "Neck": "neck", "Head": "skull", "Jaw": "skull",
    "L Brow": "skull", "R Brow": "skull", "Bip01 L Clavicle": "chest", "Bip01 R Clavicle": "chest",
    "R UpperArm": "r_upperarm", "R ForeArm": "r_forearm", "R Hand": "r_hand", "R Finger": "r_f20", "R Finger01": "r_f21",
    "L UpperArm": "l_upperarm", "L ForeArm": "l_forearm", "L Hand": "l_hand", "L Finger": "l_f20", "L Finger01": "l_f21",
    "R Thigh": "r_thigh", "R Calf": "r_calf", "R Foot": "r_foot", "R Toe0": "r_foot",
    "L Thigh": "l_thigh", "L Calf": "l_calf", "L Foot": "l_foot", "L Toe0": "l_foot",
}


def unit(v):
    return v / max(np.linalg.norm(v), 1e-9)


def anatomy(joints, side=None):
    """Orthonormal anatomical frames (columns) in a model's space, from its body joints: the head's (up the neck, the
    body's front) and each hand's (along the hand toward the middle finger, the palm's normal side made orthogonal)."""
    right = unit(joints[J["SKEL_R_UpperArm"]] - joints[J["SKEL_L_UpperArm"]])
    up_body = unit(joints[J["SKEL_Neck_1"]] - joints[J["SKEL_Pelvis"]])
    front = unit(np.cross(up_body, right))  # z up, x right -> y front (right-handed)
    out = {}
    up = unit(joints[J["SKEL_Head"]] - joints[J["SKEL_Neck_1"]])
    f = unit(front - up * np.dot(front, up))
    out["SKEL_Head"] = np.c_[up, f, np.cross(up, f)]
    for s in "RL":
        hand = joints[J[f"SKEL_{s}_Hand"]]
        along = unit(joints[J[f"SKEL_{s}_Finger20"]] - hand)
        # The hand's flat side: from the little finger's base to the index's, made orthogonal (across the knuckles).
        acr = joints[J[f"SKEL_{s}_Finger10"]] - joints[J[f"SKEL_{s}_Finger40"]]
        acr = unit(acr - along * np.dot(acr, along))
        out[f"SKEL_{s}_Hand"] = np.c_[along, acr, np.cross(along, acr)]
    return out


def read_vmdl_joints(path):
    b = open(path, "rb").read()
    n = struct.unpack_from("<I", b, 8)[0]
    return np.array([struct.unpack_from("<3f", b, 24 + k * 16 + 4) for k in range(n)])


def read_vmdl_mesh(path):
    """A .vmdl's bind positions and each vertex's main segment."""
    b = open(path, "rb").read()
    n, ns, nv = struct.unpack_from("<III", b, 8)
    raw = np.frombuffer(b, np.uint8, nv * 44, 24 + n * 16 + 4 * ns).reshape(-1, 44)
    return raw[:, :12].copy().view(np.float32).reshape(-1, 3), main_segment(raw[:, 28:32])


def main_segment(bind):
    bind = bind.astype(int)
    return np.where(bind[:, 2] >= bind[:, 3], bind[:, 0], bind[:, 1])


def chin_under_head(joints, pos, seg):
    """How far under the head joint the chin lies, along the head's up: the lowest skull vertex in front of the joint,
    within 1.5 cm of the face's middle."""
    fr = anatomy(joints)["SKEL_Head"]
    up, front, side = fr[:, 0], fr[:, 1], fr[:, 2]
    rel = pos - joints[J["SKEL_Head"]]
    m = (seg == S["skull"]) & (np.abs(rel @ side) < 0.015) & (rel @ front > 0)
    return -(rel[m] @ up).min()


def main():
    args = sys.argv[1:]
    tile_size, ref, dump, neck_shorter = 1024, None, False, 0.02
    if "--neck-shorter" in args:
        k = args.index("--neck-shorter")
        neck_shorter = float(args[k + 1])
        del args[k:k + 2]
    if "--tile" in args:
        k = args.index("--tile")
        tile_size = int(args[k + 1])
        del args[k:k + 2]
    if "--ref" in args:
        k = args.index("--ref")
        ref = args[k + 1]
        del args[k:k + 2]
    if "--dump" in args:
        args.remove("--dump")
        dump = True
    dff, txd, out = args
    frames, hierarchy, geos, atomics = read_dff(dff)
    by_name = {f["name"]: i for i, f in enumerate(frames)}
    if dump:
        for i, f in enumerate(frames):
            r = f["wrot"]
            print(f"{i:2d} {f['name']:18s} parent {f['parent']:3d} bone {f['bone']} pos {np.round(f['wpos'], 3)} "
                  f"right {np.round(r[0], 2)} up {np.round(r[1], 2)} at {np.round(r[2], 2)}")
        print("hierarchy", hierarchy)
        for g in geos:
            print("geometry", len(g["pos"]), "vertices", len(g["tri"]), "triangles, flags", hex(g["flags"]),
                  "materials", g["mats"], "skin", None if g["skin"] is None else (len(g["skin"]["inv"]), g["skin"]["max_w"]))
        print("atomics", atomics)
    # Skin bone index -> frame: the HAnim hierarchy's order, each entry's bone id matched to a frame's.
    frame_of_bone = {f["bone"]: i for i, f in enumerate(frames) if f["bone"] is not None}
    skin_frames = [frame_of_bone[b[0]] for b in hierarchy] if hierarchy else list(range(len(frames)))

    # Bind positions: the world positions of the frames (checked against the skin's inverse matrices below).
    def at(name):
        return frames[by_name[name]]["wpos"]
    joints = np.zeros((len(JOINTS), 3))
    for ours, sa in SA_JOINT.items():
        joints[J[ours]] = at(sa)
    # The middle finger: SA's finger joint, its second joint, and a third half way on to its tip.
    # The other fingers and the virtual joints, from the reference skeleton (GTA V axes), placed in each SA bone's
    # anatomical frame and scaled by the bone's size.
    if ref is None:
        ref = os.path.join(os.path.dirname(out), "gojo-realiste.vmdl")
    rj = read_vmdl_joints(ref)
    if len(rj) != len(JOINTS):
        raise SystemExit(f"{ref}: {len(rj)} joints, expected {len(JOINTS)}")
    ra = anatomy(rj)
    # The hands (06/12, the player in the game: "probleme avec ses doigts"; a folded glove, the fingers like claws).
    # SA's palm, 15 cm to the knuckles (1.4 times a GTA V hand) and drawn rigid, reached 17 cm past the wrist: the hand
    # (palm, thumb, fingers) is brought about the wrist to the reference's size, its knuckles at the reference's
    # distance. SA's "Finger" (the knuckle) is Finger20 as in GTA V (the game's skeleton, whose Finger20 is the palm's
    # base, is moved down a bone by darner_modmenu::scene::fingers_from_title); every finger and the thumb get their
    # own bones in fit_fingers, once the vertices are scaled.
    hand_scale, sa_knuckle = {}, {}
    for s in "RL":
        hand = joints[J[f"SKEL_{s}_Hand"]]
        f0, f1 = at(f"{s} Finger"), at(f"{s} Finger01")
        k = np.linalg.norm(rj[J[f"SKEL_{s}_Finger20"]] - rj[J[f"SKEL_{s}_Hand"]]) / np.linalg.norm(f0 - hand)
        hand_scale[s] = k
        f0, f1 = hand + (f0 - hand) * k, hand + (f1 - hand) * k
        sa_knuckle[s] = f0
        joints[J[f"SKEL_{s}_Finger20"]] = f0
        joints[J[f"SKEL_{s}_Finger21"]] = f1
        joints[J[f"SKEL_{s}_Finger22"]] = f1 + (f1 - f0) * 0.5
        joints[J[f"SKEL_{s}_Finger2_Tip"]] = gta5_tip(joints, s, 2)
        print(f"SKEL_{s}_Hand: brought to {k:.3f} of its size (knuckles {np.linalg.norm(f0 - hand):.3f} m from the wrist)")
    # The neck joint (06/12, the player: "il y a un problème avec ses épaules et ses trapèzes"): SA's Neck bone sits at
    # the base of the neck, 3 cm over the shoulder joints, where GTA V's SKEL_Neck_1 sits 7 to 11 cm over them. Drawn
    # on the game's skeleton the chest segment (Spine3 -> Neck_1) was then stretched by 1.22 and the collar, the
    # trapezius and the shoulder tops ended 7 cm over the arms' joints, the head sunk in them. Neck_1 is moved up along
    # the spine so that the shoulders lie at the same fraction of the chest segment as on the reference skeleton.
    neck_moved_from = joints[J["SKEL_Neck_1"]].copy()
    joints[J["SKEL_Neck_1"]] = neck_like_reference(joints, rj)
    sa_frames = sa_anatomy(joints, frames, by_name, ra, rj)
    scale_head = np.linalg.norm(joints[J["SKEL_Head"]] - joints[J["SKEL_Neck_1"]]) / \
        np.linalg.norm(rj[J["SKEL_Head"]] - rj[J["SKEL_Neck_1"]])
    def place_from_reference():
        for i, name in enumerate(JOINTS):
            bone = name.partition("+")[0]
            if "+" in name:
                local = ra[bone].T @ (rj[i] - rj[J[bone]])
                joints[i] = joints[J[bone]] + sa_frames[bone] @ local
            elif "_Finger" in name:
                s = name[5]
                hand = f"SKEL_{s}_Hand"
                # Knuckle to knuckle (the middle finger's), then fitted to the mesh by fit_fingers.
                scale = np.linalg.norm(sa_knuckle[s] - joints[J[hand]]) / \
                    np.linalg.norm(rj[J[f"SKEL_{s}_Finger20"]] - rj[J[hand]])
                local = ra[hand].T @ (rj[i] - rj[J[hand]])
                joints[i] = joints[J[hand]] + sa_frames[hand] @ local * scale
    place_from_reference()
    if dump:
        print("head scale (SA / reference)", round(scale_head, 3))
    print(f"SKEL_Neck_1 moved from {np.round(neck_moved_from, 3)} to {np.round(joints[J['SKEL_Neck_1']], 3)} "
          f"(shoulders at {shoulder_fraction(joints)[0]:.3f} of the chest, reference {shoulder_fraction(rj)[0]:.3f})")

    # Segment of every SA frame.
    seg_of_frame = []
    for f in frames:
        k = f
        while k["name"] not in SA_OWNER and k["parent"] >= 0:
            k = frames[k["parent"]]
        seg_of_frame.append(S[SA_OWNER.get(k["name"], "pelvis")])
    seg_of_frame = np.array(seg_of_frame)

    textures = read_txd(txd)
    tiles, tile_of_tex = [], {}
    pos, nor, col, bind, uvs, tiles_of, idx_all = [], [], [], [], [], [], []
    base_v = 0
    for gi, g in enumerate(geos):
        n = len(g["pos"])
        skin = g["skin"]
        if skin is None:
            raise SystemExit(f"geometry {gi} has no skin")
        # Check the bind positions against the skin's inverse matrices (row vectors, translation in the last row).
        for ours in ("SKEL_Head", "SKEL_R_Hand", "SKEL_L_Foot"):
            fi = by_name[SA_JOINT[ours]]
            k = skin_frames.index(fi)
            inv = skin["inv"][k].copy()
            inv[:, 3] = (0, 0, 0, 1)  # written as zeros by SA's exporters
            m = TO_TITLE @ np.linalg.inv(inv)[3, :3]
            if np.linalg.norm(m - frames[fi]["wpos"]) > 0.01:
                print(f"  note: {ours} bind {np.round(m, 3)} vs frame {np.round(frames[fi]['wpos'], 3)}")
        acc = np.zeros((n, len(SEGMENTS)))
        for k in range(4):
            fr = np.array(skin_frames)[np.clip(skin["ids"][:, k], 0, len(skin_frames) - 1)]
            np.add.at(acc, (np.arange(n), seg_of_frame[fr]), skin["wts"][:, k])
        order = np.argsort(-acc, axis=1)
        s0, s1 = order[:, 0], order[:, 1]
        a0, a1 = acc[np.arange(n), s0], acc[np.arange(n), s1]
        s1 = np.where(a1 > 0, s1, s0)
        w0 = np.clip(np.round(a0 / np.maximum(a0 + a1, 1e-9) * 255), 0, 255).astype(int)
        # Per material: its tile (one per texture), and the vertices' sampled colour.
        vtile = np.full(n, 255, dtype=np.uint8)
        vcol = np.full((n, 3), 200, dtype=np.uint8)
        uv = g["uv"]
        for mi, (tex, colour) in enumerate(g["mats"]):
            used = np.unique(g["tri"][g["tri_mat"] == mi])
            if not len(used):
                continue
            img = textures.get((tex or "").lower())
            if img is None:
                vcol[used] = colour[:3]
                print(f"  material {mi}: texture {tex} missing, colour {colour}")
                continue
            if tex.lower() not in tile_of_tex:
                tile_of_tex[tex.lower()] = len(tiles)
                tiles.append(img.resize((tile_size, tile_size), Image.LANCZOS))
            vtile[used] = tile_of_tex[tex.lower()]
            arr = np.asarray(img)
            tw, th = img.size
            u = np.clip((uv[used, 0] % 1.0) * (tw - 1), 0, tw - 1).astype(int)
            v = np.clip((uv[used, 1] % 1.0) * (th - 1), 0, th - 1).astype(int)
            vcol[used] = arr[v, u, :3]
            print(f"  material {mi}: {tex} {img.size[0]}x{img.size[1]}, {int((g['tri_mat'] == mi).sum())} triangles")
        pos.append(g["pos"])
        nm = g["nor"] if g["nor"] is not None else np.zeros((n, 3))
        nor.append(nm / np.maximum(np.linalg.norm(nm, axis=1, keepdims=True), 1e-9))
        col.append(np.c_[vcol, np.full(n, 255)].astype(np.uint8))
        bind.append(np.c_[s0, s1, w0, 255 - w0].astype(np.uint8))
        uvs.append(uv.astype(np.float32))
        tiles_of.append(vtile)
        idx_all.append(g["tri"].reshape(-1) + base_v)
        base_v += n
    pos, nor, col, bind = np.vstack(pos).astype(np.float32), np.vstack(nor).astype(np.float32), np.vstack(col), np.vstack(bind)
    # The hands at the reference's size (see above), about the wrist, then a bone chain for every finger and the thumb.
    for s in "RL":
        m = np.isin(main_segment(bind), [S[f"{s.lower()}_hand"], S[f"{s.lower()}_f20"], S[f"{s.lower()}_f21"]])
        hand = joints[J[f"SKEL_{s}_Hand"]]
        pos[m] = hand + (pos[m] - hand) * hand_scale[s]
        fit_fingers(joints, pos, bind, s, sa_knuckle[s])
    idx = np.concatenate(idx_all).astype(np.uint32)
    for s in "RL":
        smooth_hand(bind, idx, pos, s)
    uvs, tiles_of = np.vstack(uvs), np.concatenate(tiles_of)

    ref_pos, ref_seg = read_vmdl_mesh(ref)

    # The head joint (06/12, the player after the neck joint moved up: "son cou est beaucoup trop long [...] la même
    # taille de cou que Gojo sans bandeau et Gojo avec bandeau"). SA's Head bone sits lower in the head than GTA V's
    # SKEL_Head: the skull, drawn rigid on the game's head joint, rode 2 cm high and the neck, stretched by 1.45, showed
    # long. The head joint (and its virtual joints) is moved up the neck so that the chin lies as far under it as on the
    # reference: the chin then sits at the reference's height over the shoulders, the neck less stretched.
    # Then --neck-shorter more (0.02 m by default; the player in the game, after that: "cou encore trop grand"): the
    # reference's chin, and the Fortnite looks', hide under a high collar where the T-shirt's low one left 3 cm of neck
    # bare under the chin and over the nape; 2 cm less leave 1 cm.
    chin_ref = chin_under_head(rj, ref_pos, ref_seg)
    chin_sa = chin_under_head(joints, pos, main_segment(bind))
    lift = max(chin_ref - chin_sa, 0.0) + neck_shorter
    if lift > 0:
        up = unit(joints[J["SKEL_Head"]] - joints[J["SKEL_Neck_1"]])
        for i, name in enumerate(JOINTS):
            if name.partition("+")[0] == "SKEL_Head":
                joints[i] = joints[i] + up * lift
    print(f"SKEL_Head moved up {lift:+.3f} m (chin {chin_sa:.3f} under the head joint, reference {chin_ref:.3f}, "
          f"neck shorter by {neck_shorter:.3f})")
    cols = max(1, int(np.ceil(np.sqrt(len(tiles)))))
    rows = max(1, int(np.ceil(len(tiles) / cols)))
    atlas = Image.new("RGBA", (cols * tile_size, rows * tile_size), (255, 255, 255, 255))
    for k, t in enumerate(tiles):
        atlas.paste(t, ((k % cols) * tile_size, (k // cols) * tile_size))
    with open(out + ".vmdl", "wb") as f:
        f.write(struct.pack("<4sIIIII", b"VMDL", 2, len(JOINTS), len(SEGMENTS), len(pos), len(idx)))
        for n_, q in zip(JOINTS, joints):
            f.write(struct.pack("<I3f", gta5.joaat(n_), *q))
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
    face(out + "-face.png", pos, col, joints, idx)
    for n_, q in zip(JOINTS, joints):
        print(f"{n_:22s} {q[0]:+.3f} {q[1]:+.3f} {q[2]:+.3f}")
    counts = np.bincount(bind[:, 0], minlength=len(SEGMENTS))
    print("vertices", len(pos), "triangles", len(idx) // 3, "atlas", len(tiles), "tiles", cols, "x", rows, "of", tile_size,
          "per segment", {SEGMENTS[i][0]: int(c) for i, c in enumerate(counts) if c})


def shoulder_fraction(j):
    """How far along the chest segment (Spine3 -> Neck_1) the shoulder joints' middle lies, and the segment's axis."""
    spine, neck = j[J["SKEL_Spine3"]], j[J["SKEL_Neck_1"]]
    shoulders = (j[J["SKEL_R_UpperArm"]] + j[J["SKEL_L_UpperArm"]]) / 2
    axis = unit(neck - spine)
    return np.dot(shoulders - spine, axis) / np.linalg.norm(neck - spine), axis


def neck_like_reference(joints, rj):
    """SKEL_Neck_1 moved along SA's spine (Spine1 -> Neck) so that the shoulders lie at the reference's fraction of the
    chest segment, kept under the head joint."""
    f_ref, _ = shoulder_fraction(rj)
    spine = joints[J["SKEL_Spine3"]]
    _, axis = shoulder_fraction(joints)
    shoulders = (joints[J["SKEL_R_UpperArm"]] + joints[J["SKEL_L_UpperArm"]]) / 2
    along = np.dot(shoulders - spine, axis) / f_ref
    head = np.dot(joints[J["SKEL_Head"]] - spine, axis)
    return spine + axis * min(along, head - 0.03)


def gta5_tip(joints, s, f):
    last, before = joints[J[f"SKEL_{s}_Finger{f}2"]], joints[J[f"SKEL_{s}_Finger{f}1"]]
    d = last - before
    return last + d / max(np.linalg.norm(d), 1e-6) * gta5.VIRTUAL_METRES


def chain_param(pts, chain):
    """Each point's distance along the polyline `chain` (from its first joint) at its nearest point on it, and how far
    from it it lies; the first segment runs on backwards, the last forwards."""
    best_t, best_d, start = np.zeros(len(pts)), np.full(len(pts), np.inf), 0.0
    for k, (a, b) in enumerate(zip(chain[:-1], chain[1:])):
        L = max(np.linalg.norm(b - a), 1e-6)
        u = (b - a) / L
        t = (pts - a) @ u
        t = np.clip(t, -np.inf if k == 0 else 0.0, np.inf if k == len(chain) - 2 else L)
        d = np.linalg.norm(pts - (a + np.outer(t, u)), axis=1)
        m = d < best_d
        best_t[m], best_d[m] = start + t[m], d[m]
        start += L
    return best_t, best_d


def chain_bind(t, bounds, segs, widths):
    """Bindings (main, other, main weight, other weight) along a chain: segs[k] from bounds[k - 1] to bounds[k], blended
    with the next one over widths[k] each side of bounds[k]."""
    k = np.searchsorted(np.asarray(bounds), t)
    first = np.asarray(segs)[k]
    second, w_second = first.copy(), np.zeros(len(t))
    for j, (b, w) in enumerate(zip(bounds, widths)):
        near = np.abs(t - b) < w
        a = np.clip((t[near] - b + w) / (2 * w), 0.0, 1.0)  # the weight of segs[j + 1]
        first[near], second[near], w_second[near] = segs[j], segs[j + 1], a
    swap = w_second > 0.5
    main = np.where(swap, second, first)
    other = np.where(swap, first, second)
    w_main = np.round(np.maximum(w_second, 1 - w_second) * 255).astype(int)
    return np.c_[main, other, w_main, 255 - w_main]


def fit_fingers(joints, pos, bind, s, knuckle):
    """Every finger and the thumb of hand `s` on bones of their own (06/12, the player: "trouve des solutions pour avoir
    les doigts [...] bien pliables et contrôlables, par exemple dans le domain expansion quand gojo croise l'index et le
    majeur"). SA has one bone for the four fingers together and none for the thumb, which is skinned on the hand: the
    fingers curled as one and never crossed, the thumb never moved. SA's mesh has the four fingers apart and the thumb
    out of the palm, so:
    - the fingers' vertices past the knuckles are sorted by how far across the hand they lie (four clusters started
      from the reference's knuckles), each finger's middle line fitted (across and through the hand, against the
      distance along it), its tip the farthest 1 % of its vertices; its three joints are put on that line, the knuckle
      as far along as the reference's (relative to the middle finger's, which is SA's), the other two at the reference's
      bone lengths brought to the finger's length (the last bone taken 4 mm longer than the second, to the fingertip);
    - the thumb's vertices are those standing out of the palm on its side (more than 1.5 cm, from the thumb's base joint to
      3 cm past the knuckles); its line is their main axis, its tip their
      farthest 1 %, its base joint (inside the palm) the reference's, the other two set back from the tip by the
      reference's lengths, scaled by where the reference's second joint falls on the line (0.75 to 1.3);
    - each vertex goes to the bone of its finger it lies along, blended with the next one near a joint (1.2 cm at the
      knuckle with the hand, 6 then 5 mm further), the thumb's first bone with the hand by how far out of the palm or
      how near that bone (the palm's vertices too: the thenar and the web to the index turn with it in part)."""
    sl = s.lower()
    hand = joints[J[f"SKEL_{s}_Hand"]]
    along = unit(knuckle - hand)
    acr = joints[J[f"SKEL_{s}_Finger10"]] - joints[J[f"SKEL_{s}_Finger40"]]
    acr = unit(acr - along * np.dot(acr, along))
    F = np.c_[along, acr, np.cross(along, acr)]
    seg = main_segment(bind)
    sa_fingers = [S[f"{sl}_f20"], S[f"{sl}_f21"]]
    region = np.isin(seg, [S[f"{sl}_hand"]] + sa_fingers)
    rel = (pos - hand) @ F
    placed = {(f, k): (joints[J[f"SKEL_{s}_Finger{f}{k}"]] - hand) @ F for f in range(5) for k in range(3)}
    world = lambda r: hand + F @ r
    hand_seg = S[f"{sl}_hand"]
    # SA's finger bones (read as the middle finger's first two) go to the hand wherever a vertex is not refitted.
    old = bind.copy()
    for slot in (0, 1):
        m = region & np.isin(old[:, slot], sa_fingers)
        old[m, slot] = hand_seg

    # The thumb: out of the palm on its side (the reference's thumb tells which side is the palm's).
    palm_side = np.sign(placed[0, 2][2]) or -1.0
    k_mid = np.dot(knuckle - hand, along)
    knuckles_at = {f: k_mid + placed[f, 0][0] - placed[2, 0][0] for f in range(1, 5)}
    k_min = min(knuckles_at.values())
    out_of_palm = palm_side * rel[:, 2]
    # Short of 3 cm past the knuckles (the fingers, straight in the bind pose, stay within 1.2 cm of the palm's plane).
    thumb = region & (out_of_palm > 0.015) & (rel[:, 0] < k_mid + 0.03) & (rel[:, 0] > placed[0, 0][0])
    core = rel[thumb & (out_of_palm > 0.03)]
    c = core.mean(0)
    u = np.linalg.svd(core - c, full_matrices=False)[2][0]
    if np.dot(u, c - placed[0, 0]) < 0:
        u = -u
    t_tip = np.percentile((rel[thumb] - c) @ u, 99)
    l12 = np.linalg.norm(placed[0, 2] - placed[0, 1])
    l2t = l12 + 0.004
    kt = float(np.clip((t_tip - (placed[0, 1] - c) @ u) / (l12 + l2t), 0.75, 1.3))
    t1, t2 = c + u * (t_tip - kt * (l12 + l2t)), c + u * (t_tip - kt * l2t)
    chain = [placed[0, 0], t1, t2, t2 + u * 0.1]
    tt, _ = chain_param(rel[thumb], chain)
    b1 = np.linalg.norm(t1 - placed[0, 0])
    b2 = b1 + np.linalg.norm(t2 - t1)
    tb = chain_bind(tt, [0.0, b1, b2], [hand_seg, S[f"{sl}_f00"], S[f"{sl}_f01"], S[f"{sl}_f02"]], [1e-4, 0.006, 0.005])
    # Its first bone (the thenar, the web to the index) with the hand, by how far out of the palm (none at 1.2 cm, all
    # at 2.7) or how near the bone (all within 1.2 cm, none past 3), whichever more.
    def near_first_bone(r):
        d = r - placed[0, 0]
        seg_ = t1 - placed[0, 0]
        k = np.clip(d @ seg_ / max(seg_ @ seg_, 1e-9), 0.0, 1.0)
        return np.clip((0.03 - np.linalg.norm(d - np.outer(k, seg_), axis=1)) / 0.018, 0.0, 1.0)
    first = (tb[:, 0] == S[f"{sl}_f00"]) & (tb[:, 1] == S[f"{sl}_f00"])
    w = np.maximum(np.clip((out_of_palm[thumb][first] - 0.012) / 0.015, 0.0, 1.0), near_first_bone(rel[thumb][first]))
    wm = np.round(np.maximum(w, 1 - w) * 255).astype(int)
    tb[first] = np.c_[np.where(w >= 0.5, S[f"{sl}_f00"], hand_seg), np.where(w >= 0.5, hand_seg, S[f"{sl}_f00"]), wm, 255 - wm]
    bind[thumb] = tb
    joints[J[f"SKEL_{s}_Finger01"]], joints[J[f"SKEL_{s}_Finger02"]] = world(t1), world(t2)
    joints[J[f"SKEL_{s}_Finger0_Tip"]] = gta5_tip(joints, s, 0)
    print(f"SKEL_{s} thumb: {int(thumb.sum())} vertices to {rel[thumb, 0].max():.3f} m along, bones {b1:.3f} {b2 - b1:.3f} {l2t * kt:.3f} m (scale {kt:.2f})")

    # The four fingers.
    distal = region & ~thumb & (rel[:, 0] > k_mid + 0.03)
    q = rel[distal]
    centres = np.array([placed[f, 0][1] for f in range(1, 5)])
    for _ in range(30):
        lab = np.argmin(np.abs(q[:, 1][:, None] - centres[None]), axis=1)
        centres = np.array([q[lab == k, 1].mean() if (lab == k).any() else centres[k] for k in range(4)])
    lines = []
    for k in range(4):
        p = q[lab == k]
        if len(p) < 20:
            raise SystemExit(f"SKEL_{s}_Finger{k + 1}: {len(p)} vertices past the knuckles, too few to fit")
        A = np.c_[np.ones(len(p)), p[:, 0]]
        lines.append((np.linalg.lstsq(A, p[:, 1], rcond=None)[0], np.linalg.lstsq(A, p[:, 2], rcond=None)[0]))
        f = k + 1
        tip = np.percentile(p[:, 0], 99)
        l1 = np.linalg.norm(placed[f, 1] - placed[f, 0])
        l2 = np.linalg.norm(placed[f, 2] - placed[f, 1])
        l3 = l2 + 0.004
        a0 = knuckles_at[f]
        sc = (tip - a0) / (l1 + l2 + l3)
        for j, a in enumerate((a0, a0 + sc * l1, a0 + sc * (l1 + l2))):
            ac, nc = lines[k]
            joints[J[f"SKEL_{s}_Finger{f}{j}"]] = world(np.array([a, ac[0] + ac[1] * a, nc[0] + nc[1] * a]))
        joints[J[f"SKEL_{s}_Finger{f}_Tip"]] = gta5_tip(joints, s, f)
        print(f"SKEL_{s}_Finger{f}: {len(p)} vertices past the knuckles, knuckle {a0:.3f} m along, tip {tip:.3f}, "
              f"bones {sc * l1:.3f} {sc * l2:.3f} {sc * l3:.3f} m (scale {sc:.2f})")
    # Every vertex near the knuckles or past them (not the thumb's) on the finger whose line is nearest.
    near = region & ~thumb & (rel[:, 0] > k_min - 0.015)
    r = rel[near]
    off = np.stack([np.abs(r[:, 1] - (lines[k][0][0] + lines[k][0][1] * r[:, 0])) for k in range(4)], 1)
    which = np.argmin(off, 1)
    nb = np.zeros((len(r), 4), dtype=int)
    for k in range(4):
        m = which == k
        f = k + 1
        bounds = [np.dot(joints[J[f"SKEL_{s}_Finger{f}{j}"]] - hand, along) for j in range(3)]
        nb[m] = chain_bind(r[m, 0], bounds, [hand_seg] + [S[f"{sl}_f{f}{j}"] for j in range(3)], [0.012, 0.006, 0.005])
    # The palm's vertices short of the knuckles keep the hand (and the forearm, where they had it).
    on_hand = (nb[:, 0] == hand_seg) & (nb[:, 1] == hand_seg)
    nb[on_hand] = old[near][on_hand]
    bind[near] = nb
    rest = region & ~thumb & ~near
    bind[rest] = old[rest]
    # The palm's vertices on the hand alone near the thumb's first bone follow it in part (the same nearness).
    alone = region & ~thumb & (bind[:, 0] == hand_seg) & ((bind[:, 1] == hand_seg) | (bind[:, 3] == 0))
    w = near_first_bone(rel[alone])
    wm = np.round(np.maximum(w, 1 - w) * 255).astype(int)
    bind[alone] = np.c_[np.where(w >= 0.5, S[f"{sl}_f00"], hand_seg), np.where(w >= 0.5, hand_seg, S[f"{sl}_f00"]), wm, 255 - wm]
    print(f"  {int((w > 0).sum())} palm vertices follow the thumb's first bone in part")
    for f in range(1, 5):
        print(f"  finger {f}: {int((np.isin(bind[:, 0], [S[f'{sl}_f{f}{j}'] for j in range(3)])).sum())} vertices")


def smooth_hand(bind, idx, pos, s, rounds=4):
    """The bindings of hand `s` (its hand's, fingers' and thumb's vertices) smoothed over the mesh's edges: `rounds`
    times each vertex's weights half its own, half its neighbours' mean (the neighbours off the hand held), then its two
    heaviest kept; vertices at the same place (the texture's seams) get the same weights, else the seams opened as white
    lines at the knuckles. Bones set apart by fit_fingers met at an edge with nothing shared (the thumb's second bone
    and the palm, its first and the forearm): such triangles tore when the thumb turned."""
    sl = s.lower()
    own = [S[f"{sl}_hand"]] + [S[f"{sl}_f{f}{k}"] for f in range(5) for k in range(3)]
    n = len(bind)
    W = np.zeros((n, len(SEGMENTS)))
    np.add.at(W, (np.arange(n), bind[:, 0].astype(int)), bind[:, 2] / 255.0)
    np.add.at(W, (np.arange(n), bind[:, 1].astype(int)), bind[:, 3] / 255.0)
    moving = np.isin(main_segment(bind), own)
    tri = idx.reshape(-1, 3)
    edges = np.concatenate([tri[:, [0, 1]], tri[:, [1, 2]], tri[:, [2, 0]]])
    edges = np.concatenate([edges, edges[:, ::-1]])
    edges = edges[moving[edges[:, 0]]]
    count = np.bincount(edges[:, 0], minlength=n).astype(float)
    has = moving & (count > 0)
    # Vertices at the same place (to 0.1 mm), one group each.
    rows_all = np.where(moving)[0]
    _, group = np.unique(np.round(pos[rows_all] / 1e-4).astype(np.int64), axis=0, return_inverse=True)
    group = group.reshape(-1)
    def weld():
        sums = np.zeros((group.max() + 1, W.shape[1]))
        np.add.at(sums, group, W[rows_all])
        W[rows_all] = sums[group] / np.bincount(group)[group][:, None]
    weld()
    for _ in range(rounds):
        acc = np.zeros_like(W)
        np.add.at(acc, edges[:, 0], W[edges[:, 1]])
        W[has] = 0.5 * W[has] + 0.5 * acc[has] / count[has, None]
        weld()
    top = np.argsort(-W[has], axis=1)[:, :2]
    rows = np.where(has)[0]
    a, b = W[rows, top[:, 0]], W[rows, top[:, 1]]
    b2 = np.where(b > 1e-3, top[:, 1], top[:, 0])
    w0 = np.clip(np.round(a / np.maximum(a + b, 1e-9) * 255), 0, 255).astype(int)
    changed = int((bind[rows, 0] != top[:, 0]).sum())
    bind[rows] = np.c_[top[:, 0], b2, w0, 255 - w0]
    print(f"SKEL_{s}_Hand: bindings smoothed over {len(rows)} vertices ({changed} changed bone)")


def sa_anatomy(joints, frames, by_name, ra, rj):
    """The SA skeleton's anatomical frames, as `anatomy` makes them, without index or little finger: the head's from
    the body joints; each hand's "across" from the reference's, expressed against the hand's direction and the
    forearm's (which both skeletons have), so the palm faces the same way relative to the arm."""
    right = unit(joints[J["SKEL_R_UpperArm"]] - joints[J["SKEL_L_UpperArm"]])
    up_body = unit(joints[J["SKEL_Neck_1"]] - joints[J["SKEL_Pelvis"]])
    front = unit(np.cross(up_body, right))
    out = {}
    up = unit(joints[J["SKEL_Head"]] - joints[J["SKEL_Neck_1"]])
    f = unit(front - up * np.dot(front, up))
    out["SKEL_Head"] = np.c_[up, f, np.cross(up, f)]
    for s in "RL":
        hand = f"SKEL_{s}_Hand"

        def arm_frame(jj):
            along = unit(jj[J[f"SKEL_{s}_Finger20"]] - jj[J[hand]])
            fore = unit(jj[J[hand]] - jj[J[f"SKEL_{s}_Forearm"]])
            # Second axis: the body's up made orthogonal to the hand (the bind poses hold the arms out to the side).
            upb = unit(jj[J["SKEL_Neck_1"]] - jj[J["SKEL_Pelvis"]])
            b = unit(upb - along * np.dot(upb, along))
            return np.c_[along, b, np.cross(along, b)], fore
        ref_arm, _ = arm_frame(rj)
        sa_arm, _ = arm_frame(joints)
        # The reference's anatomical hand frame in its arm frame, carried to SA's arm frame.
        out[hand] = sa_arm @ (ref_arm.T @ ra[hand])
    return out


def preview(path, pos, col, joints, idx):
    """Front (x, z, seen from the front: the model's right on the left) and side (y, z) views, flat-shaded."""
    size, scale = 700, 300.0
    im = Image.new("RGB", (size * 2, size), (20, 20, 26))
    dr = ImageDraw.Draw(im)
    tri = idx.reshape(-1, 3)
    mid = (joints[J["SKEL_Head"]][2] + joints[J["SKEL_R_Foot"]][2]) / 2
    for view, (ax, depth, sign, flip) in enumerate(((0, 1, -1, -1), (1, 0, -1, 1))):
        ox, oz = size * view + size // 2, size // 2
        dz = pos[tri, depth].mean(1) * sign
        for t in tri[np.argsort(-dz)]:
            pts = [(ox + pos[k, ax] * scale * flip, oz - (pos[k, 2] - mid) * scale) for k in t]
            c = col[t].mean(0).astype(int)
            dr.polygon(pts, fill=(int(c[0]), int(c[1]), int(c[2])))
        for q in joints:
            x, z = ox + q[ax] * scale * flip, oz - (q[2] - mid) * scale
            dr.line((x - 3, z, x + 3, z), fill=(255, 0, 0))
            dr.line((x, z - 3, x, z + 3), fill=(255, 0, 0))
    im.save(path)


def face(path, pos, col, joints, idx):
    """The head from the front (+y, the model's facing) and from its right, as scripts/ped-face-preview.py draws it."""
    size, scale = 700, 1500.0
    im = Image.new("RGB", (size * 2, size), (20, 20, 26))
    dr = ImageDraw.Draw(im)
    tri = idx.reshape(-1, 3)
    head = joints[J["SKEL_Head"]]
    for view, (ax, depth, sign, flip) in enumerate(((0, 1, -1, -1), (1, 0, -1, 1))):
        ox, oz = size * view + size // 2, size // 2
        dz = pos[tri, depth].mean(1) * sign
        for t in tri[np.argsort(-dz)]:
            pts = [(ox + (pos[k, ax] - head[ax]) * scale * flip, oz - (pos[k, 2] - head[2] - 0.06) * scale) for k in t]
            c = col[t].mean(0).astype(int)
            dr.polygon(pts, fill=(int(c[0]), int(c[1]), int(c[2])))
    im.save(path)


if __name__ == "__main__":
    main()
