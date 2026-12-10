"""LOCAL (04/12/2026): a reader for GTA V PC resource files (RSC7: .ydd, .yft, .ytd), data only, for porting an add-on
ped's look to our own models drawn over a hidden character (docs/custom/MOD_MENU_MODEL_SWAP.md). Nothing in the files is
run. Layouts after CodeWalker's public source (Drawable.cs, Texture.cs, Frag.cs, VertexType.cs, RpfFile.cs), legacy
(non-Gen9) PC resources only.

A resource: 16-byte header (magic RSC7, version, system flags, graphics flags), then raw deflate of the system segment
followed by the graphics segment. Pointers: 0x5xxxxxxx = system segment offset, 0x6xxxxxxx = graphics segment offset.
"""
import struct
import zlib

import numpy as np


def seg_size(flags):
    base = 0x200 << (flags & 0xF)
    counts = [(flags >> 4) & 0x1, (flags >> 5) & 0x3, (flags >> 7) & 0xF, (flags >> 11) & 0x3F, (flags >> 17) & 0x7F,
              (flags >> 24) & 0x1, (flags >> 25) & 0x1, (flags >> 26) & 0x1, (flags >> 27) & 0x1]
    return sum(c * (base << (8 - i)) for i, c in enumerate(counts))


class Resource:
    def __init__(self, path):
        raw = open(path, "rb").read()
        magic, self.version, sysf, gfxf = struct.unpack_from("<4sIII", raw, 0)
        if magic != b"RSC7":
            raise ValueError(f"{path}: not an RSC7 resource")
        self.sys_size, self.gfx_size = seg_size(sysf), seg_size(gfxf)
        self.data = zlib.decompress(raw[16:], -15)
        if len(self.data) < self.sys_size:
            raise ValueError(f"{path}: {len(self.data)} bytes, system segment {self.sys_size}")

    def off(self, ptr):
        if ptr == 0:
            return None
        kind = ptr >> 28
        if kind == 5:
            return ptr & 0x0FFFFFFF
        if kind == 6:
            return self.sys_size + (ptr & 0x0FFFFFFF)
        raise ValueError(f"pointer {ptr:#x}")

    def u8(self, o): return self.data[o]
    def u16(self, o): return struct.unpack_from("<H", self.data, o)[0]
    def i16(self, o): return struct.unpack_from("<h", self.data, o)[0]
    def u32(self, o): return struct.unpack_from("<I", self.data, o)[0]
    def u64(self, o): return struct.unpack_from("<Q", self.data, o)[0]
    def f32(self, o, n=1):
        v = struct.unpack_from(f"<{n}f", self.data, o)
        return v[0] if n == 1 else v

    def ptr(self, o):
        return self.off(self.u64(o))

    def string(self, ptr_at):
        o = self.ptr(ptr_at)
        if o is None:
            return None
        end = self.data.index(b"\0", o)
        return self.data[o:end].decode("latin-1")

    def ptr_array(self, o, n):
        return [self.off(self.u64(o + 8 * i)) for i in range(n)]


# Vertex component sizes by type nibble (VertexType.cs).
COMP_SIZE = {0: 0, 1: 4, 2: 4, 3: 8, 4: 0, 5: 8, 6: 12, 7: 16, 8: 4, 9: 4, 10: 4}
SEMANTICS = ["position", "blendweights", "blendindices", "normal", "colour0", "colour1"] + \
            [f"texcoord{i}" for i in range(8)] + ["tangent", "binormal"]


def decode_component(raw, t):
    """raw: (n, size) uint8 -> float array (n, k)."""
    if t == 6:
        return raw.view("<f4").reshape(len(raw), 3).astype(float)
    if t == 5:
        return raw.view("<f4").reshape(len(raw), 2).astype(float)
    if t == 7:
        return raw.view("<f4").reshape(len(raw), 4).astype(float)
    if t == 2:
        return raw.view("<f4").reshape(len(raw), 1).astype(float)
    if t == 1:
        return raw.view("<f2").reshape(len(raw), 2).astype(float)
    if t == 3:
        return raw.view("<f2").reshape(len(raw), 4).astype(float)
    if t in (8, 9):
        return raw.astype(float)
    if t == 10:
        return raw.view(np.int8).astype(float) / 127.0
    raise ValueError(f"component type {t}")


def read_geometry(r, g):
    """One DrawableGeometry -> dict(vertices by semantic, indices, bone_ids)."""
    vb, ib = r.ptr(g + 24), r.ptr(g + 56)
    bone_ids_count = r.u16(g + 114)
    bp = r.ptr(g + 104)
    bone_ids = [r.u16(bp + 2 * i) for i in range(bone_ids_count)] if bp is not None else []
    stride = r.u16(vb + 8)
    count = r.u32(vb + 24)
    data = r.ptr(vb + 16)
    if data is None:
        data = r.ptr(vb + 32)
    decl = r.ptr(vb + 48)
    flags, dstride, types = r.u32(decl), r.u16(decl + 4), r.u64(decl + 8)
    if dstride != stride:
        raise ValueError(f"stride {stride} vs declaration {dstride}")
    raw = np.frombuffer(r.data, dtype=np.uint8, count=stride * count, offset=data).reshape(count, stride)
    out, at = {}, 0
    for k in range(16):
        if not flags & (1 << k):
            continue
        t = (types >> (4 * k)) & 0xF
        size = COMP_SIZE[t]
        out[SEMANTICS[k]] = decode_component(np.ascontiguousarray(raw[:, at:at + size]), t)
        at += size
    if at != stride:
        raise ValueError(f"declaration covers {at} of {stride} bytes (flags {flags:#x} types {types:#x})")
    icount = r.u32(ib + 8)
    idx = np.frombuffer(r.data, dtype="<u2", count=icount, offset=r.ptr(ib + 16)).astype(np.uint32)
    return {"v": out, "idx": idx, "bone_ids": bone_ids, "flags": flags, "types": types}


def read_shaders(r, d):
    """DrawableBase -> list of shaders: (name hash, {param hash: texture name or vector})."""
    sg = r.ptr(d + 16)
    if sg is None:
        return []
    n = r.u16(sg + 24)
    shaders = []
    for s in r.ptr_array(r.ptr(sg + 16), n):
        pp = r.ptr(s)
        pc = r.u8(s + 16)
        name = r.u32(s + 8)
        params = []
        for i in range(pc):
            e = pp + 16 * i
            params.append((r.u8(e), r.u64(e + 8)))
        # Data follows the entries, then the hashes; vectors take 16 bytes each, inside the block.
        vec_bytes = sum(16 * (1 if t == 1 else t) for t, _ in params if t != 0)
        hashes_at = pp + 16 * pc + vec_bytes
        out = {}
        for i, (t, ptr) in enumerate(params):
            h = r.u32(hashes_at + 4 * i)
            if t == 0:
                o = r.off(ptr) if ptr else None
                out[h] = ("tex", r.string(o + 40) if o is not None else None)
            else:
                o = r.off(ptr)
                out[h] = ("vec", r.f32(o, 4) if o is not None else None)
        shaders.append((name, out))
    return shaders


def read_models(r, d):
    """DrawableBase -> high-detail models: list of (geometries, shader ids, skeleton binding)."""
    lst = r.ptr(d + 80)
    if lst is None:
        return []
    ptrs = r.ptr_array(r.ptr(lst), r.u16(lst + 8))
    models = []
    for m in ptrs:
        n = r.u16(m + 16)
        gptrs = r.ptr_array(r.ptr(m + 8), n)
        smap = r.ptr(m + 32)
        sids = [r.u16(smap + 2 * i) for i in range(n)]
        models.append(([read_geometry(r, g) for g in gptrs], sids, r.u32(m + 40)))
    return models


def read_skeleton(r, sk):
    """Skeleton -> list of bones (name, tag, parent, rotation quaternion xyzw, translation)."""
    n = r.u16(sk + 94)
    bp = r.ptr(sk + 32)
    bones = []
    for i in range(n):
        b = bp + 80 * i
        rot = r.f32(b, 4)
        tr = r.f32(b + 16, 3)
        bones.append({"name": r.string(b + 56), "tag": r.u16(b + 68), "parent": r.i16(b + 50), "rot": rot, "tr": tr,
                      "index": r.i16(b + 66)})
    return bones


def drawable_dictionary(path):
    """A .ydd -> list of (hash, drawable offset), and the resource."""
    r = Resource(path)
    n = r.u16(40)
    hp = r.ptr(32)
    hashes = [r.u32(hp + 4 * i) for i in range(n)]
    ds = r.ptr_array(r.ptr(48), r.u16(56))
    return r, list(zip(hashes, ds))


def fragment_skeleton(path):
    r = Resource(path)
    fd = r.ptr(48)
    sk = r.ptr(fd + 24)
    return read_skeleton(r, sk)


TEX_FORMATS = {21: "A8R8G8B8", 22: "X8R8G8B8", 32: "A8B8G8R8", 28: "A8", 50: "L8", 0x31545844: "DXT1",
               0x33545844: "DXT3", 0x35545844: "DXT5", 0x31495441: "ATI1", 0x32495441: "ATI2", 0x20374342: "BC7"}


def texture_dictionary(path):
    """A .ytd -> {name: (format name, width, height, stride, levels, first-level bytes)}."""
    r = Resource(path)
    n = r.u16(48 + 8)
    out = {}
    for t in r.ptr_array(r.ptr(48), n):
        name = r.string(t + 40)
        w, h, stride, fmt, levels = r.u16(t + 80), r.u16(t + 82), r.u16(t + 86), r.u32(t + 88), r.u8(t + 93)
        data = r.ptr(t + 112)
        out[name] = (TEX_FORMATS.get(fmt, hex(fmt)), w, h, stride, levels, bytes(r.data[data:data + stride * h]))
    return out


def decode_texture(fmt, w, h, stride, data):
    """First level -> PIL RGBA image (block formats through a DDS header and Pillow)."""
    from PIL import Image
    import io
    if fmt in ("A8R8G8B8", "X8R8G8B8"):
        a = np.frombuffer(data, np.uint8)[:w * h * 4].reshape(h, w, 4)
        rgba = a[:, :, [2, 1, 0, 3]].copy()
        if fmt == "X8R8G8B8":
            rgba[:, :, 3] = 255
        return Image.fromarray(rgba, "RGBA")
    if fmt == "A8B8G8R8":
        return Image.fromarray(np.frombuffer(data, np.uint8)[:w * h * 4].reshape(h, w, 4).copy(), "RGBA")
    if fmt in ("L8", "A8"):
        a = np.frombuffer(data, np.uint8)[:w * h].reshape(h, w)
        return Image.fromarray(a, "L").convert("RGBA")
    fourcc = {"DXT1": b"DXT1", "DXT3": b"DXT3", "DXT5": b"DXT5", "ATI1": b"ATI1", "ATI2": b"ATI2"}.get(fmt)
    if fourcc is None and fmt != "BC7":
        raise ValueError(f"texture format {fmt}")
    hdr = bytearray(128)
    hdr[0:4] = b"DDS "
    struct.pack_into("<IIIIIII", hdr, 4, 124, 0x1007 | 0x80000, h, w, len(data), 0, 1)
    struct.pack_into("<II", hdr, 76, 32, 0x4)
    if fmt == "BC7":
        hdr[84:88] = b"DX10"
        dx10 = struct.pack("<IIIII", 98, 3, 0, 1, 0)
    else:
        hdr[84:88] = fourcc
        dx10 = b""
    struct.pack_into("<I", hdr, 108, 0x1000)
    im = Image.open(io.BytesIO(bytes(hdr) + dx10 + data))
    im.load()
    return im.convert("RGBA")
