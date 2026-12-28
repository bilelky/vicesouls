//! LOCAL (`LARP_MOD_MODELS=1` with `LARP_MOD_MODEL=<file.vmdl>`, off by default): the player's model drawn *in*
//! the title's scene, step D of docs/custom/MOD_MENU_MODEL_SWAP.md, where the title hands its picture to its upscaling
//! (DLSS records there instead, `crate::streamline::evaluate`). There the title's colour (linear HDR, render size),
//! depth (reversed) and motion vectors are whole and nothing after them is drawn yet, so the model:
//! - is hidden by what stands in front of it (it tests and writes the title's depth);
//! - goes through the title's upscaling, tone mapping, bloom and grading, under its interface;
//! - writes its own motion vectors (previous position minus current, render pixels), so the upscaling does not smear it;
//! - is lit from the scene's own brightness (the log-average luminance of 64 points of the colour, read from a copy),
//!   times a light from above; its colour comes from the model's atlas, texel by texel (bilinear), its cut-outs
//!   (hair, lashes: alpha under one half) left out.
//!
//! When it drew within [`RECENT`], the drawing over the presented picture (`crate::skinned`) is not done.
//! Off: nothing is made, nothing is recorded. On: one pipeline per set of formats, made at the first upscaling with a
//! skeleton; per upscaling a copy of the colour (8 bytes a pixel), 64 loads a vertex, one draw a guard.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};

use crate::host::{Host, HostList};
use crate::skinned::{FIRE_BYTES, GLOW_STRIDE, MODEL_STRIDE, Posed, Shared, VERTEX_BYTES, Vmdl, actor_rows, fire_of, frames, shaded, views, with_frame};

/// LOCAL (Vodka, 10/12/2026): the upscaling as `crate::dlss::dispatch` reads it from the title's FidelityFX dispatch
/// (Darner had it from its Streamline path): its colour, depth and motion vectors, and the camera's figures used here.
pub(crate) const COLOUR: usize = 0;
pub(crate) const DEPTH: usize = 1;
pub(crate) const MOTION: usize = 2;

/// The upscaling's camera: the jitter as the title gives it (render pixels, not negated for DLSS), the render size, the
/// planes as the title names them (the far one first when its depth is inverted) and the context's creation flags.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Camera {
    pub(crate) jitter: [f32; 2],
    pub(crate) render: [u32; 2],
    pub(crate) near: f32,
    pub(crate) far: f32,
    pub(crate) flags: u32,
}

impl Camera {
    /// FidelityFX's `FFX_UPSCALE_ENABLE_DEPTH_INVERTED` (bit 3).
    fn depth_inverted(&self) -> bool {
        self.flags & (1 << 3) != 0
    }
}

/// An upscaling of the title's: its colour, depth and motion vectors ([`COLOUR`], [`DEPTH`], [`MOTION`]) and camera.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Upscale {
    pub(crate) resources: [crate::object::This; 3],
    pub(crate) camera: Camera,
}

/// A new upscaling's number ([`choose`] then [`draw`]).
pub(crate) fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed) + 1
}

/// Whether the player's model may be drawn in the title's scene (`LARP_MOD_MODELS=1` with `LARP_MOD_MODEL`): the
/// title's list must then rebind its state after the dispatch ([`draw`] sets its own).
pub(crate) fn active() -> bool {
    wanted()
}

/// How long after a drawing in the scene the drawing over the presented picture stays off.
const RECENT: Duration = Duration::from_millis(250);
/// Most guards drawn at once, most glowing spheres (GOJO SATORU's techniques), and how many upscalings' constants are
/// kept (lists in the air).
const MOST_GUARDS: usize = 8;
// 12 before the burnt patches (up to 24 of them after the techniques' own glows, 04/12); 36 until the Domain's head
// burst threw some 80 drops and bits (05/12 night; 8 x 104 x 6 400 bytes of constants, 5.3 MB); 320 for GOKU's
// particles (12/12: the San Andreas effects engine keeps up to 200 of them, larp-modmenu fx.rs).
const MOST_ORBS: usize = 320;
/// The draws of one recording at most: the characters, the glows, the rigid models (24) and the bodies of ours.
const MOST_EXTRAS: usize = MOST_PROPS + larp_modmenu::scene::PUPPETS;
/// The rigid models: SUKUNA's, and what the two who fight throw.
const MOST_PROPS: usize = 24;
/// The tile a glowing sphere's vertices carry: drawn emissive, in the colour its draw gives (bone row 3).
const GLOW_TILE: u8 = 254;
const SLOTS: usize = 8;
/// Room for one picture's constants: the characters and the rigid models, whole, then the glows.
const MOST_MODELS: usize = MOST_GUARDS + MOST_EXTRAS;
const SLOT_BYTES: usize = MOST_MODELS * MODEL_STRIDE + MOST_ORBS * GLOW_STRIDE;

const RENDER_TARGET: u32 = 0x4;
const DEPTH_WRITE: u32 = 0x10;
const COPY_DEST: u32 = 0x400;
const SHADER_READ: u32 = 0x40 | 0x80;

const SOURCE: &str = r#"
#define RS "RootFlags(ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT), CBV(b0), SRV(t0), SRV(t1)"
cbuffer Draw : register(b0) {
    row_major float4x4 clip;       // relative to this camera -> clip (title's depth range)
    row_major float4x4 prev_clip;  // relative to the previous camera -> clip, the previous upscaling
    float4 jitter;                 // xy: the title's jitter as a clip offset; zw: render size
    float4 look;                   // x: light scale, y: tile size, z: atlas columns (+ 4096 x its rows: smaller sizes follow it), w: has an atlas (2: cel shaded)
    float4 copied;                 // x: row pitch of the colour's copy, yz: its size, w: has a copy
    // Eight a segment: its three rows now, its three rows at the picture before, its bind axis (unit) with its origin's
    // position along it, and its fitting (x: how much the part between its two joints is stretched, y: its bind length,
    // 0: none).
    float4 segments[1536];
};
// The rows of a glow (five, over the first two segments).
#define ROW(i) segments[(i) / 3 * 8 + (i) % 3]
ByteAddressBuffer atlas : register(t0);
ByteAddressBuffer scene : register(t1);
struct I {
    float3 p : POSITION; float3 n : NORMAL; float4 c : COLOR; uint2 s : BLENDINDICES; float2 w : BLENDWEIGHT;
    float2 uv : TEXCOORD;
    // x: the picture; of a cel shaded model, y: its ramp + 1 (255: z is the picture it shows away from the light), z: the
    // tile the ramps are in, w: 1 where four segments carry it, and above that bit the tile of its edge light + 1.
    uint4 tile : TILE;
    // The second buffer (KURAMA's coat, 18/12): where the point falls on the picture of the flames that eat its edge (the
    // first cell's units), and x: that picture's tile + 1 (0: none), y and z: its columns and rows of cells, w: how many
    // of the title's frames each cell stays.
    float2 uv1 : TEXCOORD1; uint4 fire : FIRE;
    uint copy : SV_InstanceID;     // 1: the outline of a cel shaded model
};
struct V {
    float4 at : SV_Position; float3 n : NORMAL; float4 c : COLOR; float2 uv : TEXCOORD0;
    float3 now : TEXCOORD1; float3 before : TEXCOORD2; float3 rel : TEXCOORD3;
    nointerpolation uint4 tile : TILE; nointerpolation float lum : LUMINANCE; nointerpolation float4 glow : GLOW;
    float3 obj : TEXCOORD4; nointerpolation uint line_ : LINE;
    float2 uv1 : TEXCOORD5; nointerpolation uint4 fire : FIRE;
};
float3 place_now(uint s, float4 p) { s *= 8; return float3(dot(segments[s], p), dot(segments[s + 1], p), dot(segments[s + 2], p)); }
float3 place_before(uint s, float4 p) { s *= 8; return float3(dot(segments[s + 3], p), dot(segments[s + 4], p), dot(segments[s + 5], p)); }
// A bind-pose point fitted to the skeleton drawn on (segment s): the part between the segment's joints stretched
// along it to the drawn length, what lies past its end joint (a skull, a collar, a hand) moved as a whole.
float3 bend(uint s, float3 p) {
    float4 axis = segments[s * 8 + 6], fit = segments[s * 8 + 7];
    if (fit.y <= 0) return p;
    float u = dot(axis.xyz, p) - axis.w;
    float du = u <= 0 ? 0 : min(u, fit.y) * (fit.x - 1);
    return p + axis.xyz * du;
}
float3 skin_now(I i, float4 p) {
    if ((i.tile.w & 1) == 1) {
        // Four segments: the last two and their weights are in the colour's place (such a body has nodes of its own, never
        // stretched).
        uint4 more = (uint4)(i.c * 255 + 0.5);
        return place_now(i.s.x, p) * i.w.x + place_now(i.s.y, p) * i.w.y + place_now(more.x, p) * i.c.z + place_now(more.y, p) * i.c.w;
    }
    if (p.w == 0) return place_now(i.s.x, p) * i.w.x + place_now(i.s.y, p) * i.w.y;
    return place_now(i.s.x, float4(bend(i.s.x, p.xyz), 1)) * i.w.x + place_now(i.s.y, float4(bend(i.s.y, p.xyz), 1)) * i.w.y;
}
float3 skin_before(I i, float4 p) {
    if ((i.tile.w & 1) == 1) {
        uint4 more = (uint4)(i.c * 255 + 0.5);
        return place_before(i.s.x, p) * i.w.x + place_before(i.s.y, p) * i.w.y + place_before(more.x, p) * i.c.z + place_before(more.y, p) * i.c.w;
    }
    return place_before(i.s.x, float4(bend(i.s.x, p.xyz), 1)) * i.w.x + place_before(i.s.y, float4(bend(i.s.y, p.xyz), 1)) * i.w.y;
}
// The log-average luminance of 8 x 8 points of the title's colour (pre-exposed, linear).
float scene_luminance() {
    if (copied.w == 0) return 0.25;
    float sum = 0;
    [loop] for (uint y = 0; y < 8; y++) {
        [loop] for (uint x = 0; x < 8; x++) {
            uint px = (x * 2 + 1) * (uint)copied.y / 16, py = (y * 2 + 1) * (uint)copied.z / 16;
            uint2 raw = scene.Load2(py * (uint)copied.x + px * 8);
            float3 c = float3(f16tof32(raw.x), f16tof32(raw.x >> 16), f16tof32(raw.y));
            sum += log(max(dot(c, float3(0.2126, 0.7152, 0.0722)), 1e-4));
        }
    }
    return exp(sum / 64);
}
[RootSignature(RS)]
V vs(I i) {
    float3 p = skin_now(i, float4(i.p, 1));
    float3 q = skin_before(i, float4(i.p, 1));
    float4 now = mul(clip, float4(p, 1));
    float4 before = mul(prev_clip, float4(q, 1));
    V v;
    v.at = now + float4(jitter.xy * now.w, 0, 0);
    v.n = skin_now(i, float4(i.n, 0));
    v.c = (i.tile.w & 1) == 1 ? float4(1, 1, 1, 1) : i.c;
    v.uv = i.uv;
    v.uv1 = i.uv1;
    v.fire = i.fire;
    v.now = now.xyw;
    v.before = before.xyw;
    v.tile = i.tile;
    v.lum = scene_luminance();
    v.rel = p;
    v.glow = i.tile.x == 254 ? ROW(3) : float4(0, 0, 0, 0);
    v.obj = i.p;
    // A glow (not a ring): its whole shell at the depth of its centre, so that what stands behind its middle does not
    // cut its halo (the camera inside it: the shell's own depth).
    if (i.tile.x == 254 && (ROW(4).x < 2.5 || (ROW(4).x > 8.5 && ROW(4).x < 12.5))) {
        float4 cc = mul(clip, float4(ROW(0).w, ROW(1).w, ROW(2).w, 1));
        if (cc.w > 0.2) v.at.z = saturate(cc.z / cc.w) * v.at.w;
    }
    v.line_ = i.copy;
    if (i.copy == 1) {
        // The outline (GOKU's own models of BT3, 12/12): the model again, spread by a line of the source's picture (448
        // of them) along its normals, 2.5 cm further: seen past its edges only, outside and where a limb passes before the
        // body. (There, a pass over the picture darkens the pixels beside the model's edges.)
        float3 far_ = p + normalize(p) * 0.025;
        float4 behind = mul(clip, float4(far_, 1));
        float4 out_ = mul(clip, float4(p + normalize(v.n) * 0.01, 1));
        float2 way = (out_.xy / out_.w - now.xy / now.w) * jitter.zw;
        float len = length(way);
        float wide = max(jitter.w / 448.0, 1.0);
        if (len > 1e-5) v.at.xy += way / len * wide * 2.0 / jitter.zw * v.at.w;
        v.at.z = behind.z / behind.w * v.at.w;
    }
    return v;
}
float4 texel(uint2 at) {
    uint width = ((uint)look.y & 4095) * ((uint)look.z & 4095);
    uint w = atlas.Load((at.y * width + at.x) * 4);
    return float4(w & 255, (w >> 8) & 255, (w >> 16) & 255, w >> 24) / 255.0;
}
// Bilinear, wrapping inside the tile.
uint2 tile_size() {
    uint wide = (uint)look.y & 4095, high = (uint)look.y >> 12;
    return uint2(wide, high == 0 ? wide : high);
}
float4 sample_tile(float2 uv, uint tile) {
    uint2 size = tile_size();
    uint columns = ((uint)look.z & 4095);
    uint2 origin = uint2(tile % columns, tile / columns) * size;
    float2 f = frac(uv) * size - 0.5;
    float2 lo = floor(f);
    float2 t = f - lo;
    uint2 a = (uint2)(((int2)lo + (int2)size) % (int2)size);
    uint2 b = (a + 1) % size;
    float4 top = lerp(texel(origin + uint2(a.x, a.y)), texel(origin + uint2(b.x, a.y)), t.x);
    float4 bottom = lerp(texel(origin + uint2(a.x, b.y)), texel(origin + uint2(b.x, b.y)), t.x);
    return lerp(top, bottom, t.y);
}
// One of the atlas's sizes (0: its own), bilinear.
float4 sample_level(float2 uv, uint tile, uint level) {
    uint2 size = tile_size();
    uint columns = (uint)look.z & 4095, rows = (uint)look.z >> 12;
    uint start = 0;
    [loop] for (uint k = 0; k < level; k++) { start += size.x * columns * size.y * rows; size /= 2; }
    uint width = size.x * columns;
    uint2 origin = uint2(tile % columns, tile / columns) * size;
    float2 f = frac(uv) * size - 0.5;
    float2 lo = floor(f);
    float2 t = f - lo;
    uint2 a = (uint2)(((int2)lo + (int2)size) % (int2)size);
    uint2 b = (a + 1) % size;
    uint4 at = start + uint4((origin.y + a.y) * width + origin.x + a.x, (origin.y + a.y) * width + origin.x + b.x,
                             (origin.y + b.y) * width + origin.x + a.x, (origin.y + b.y) * width + origin.x + b.x);
    float4 c[4];
    [unroll] for (uint i = 0; i < 4; i++) {
        uint w = atlas.Load(at[i] * 4);
        c[i] = float4(w & 255, (w >> 8) & 255, (w >> 16) & 255, w >> 24) / 255.0;
    }
    return lerp(lerp(c[0], c[1], t.x), lerp(c[2], c[3], t.x), t.y);
}
// The picture as a pixel sees it (14/12: GOJO and SUKUNA twinkled, read at the atlas's own size whatever the distance): `dx`
// and `dy`, how far the coordinates go from a pixel to the next. Up to four reads along the longer way (a face seen from its
// side), each between the two sizes nearest to a pixel.
float4 sample_seen(float2 uv, uint tile, float2 dx, float2 dy) {
    if (((uint)look.z >> 12) == 0) return sample_tile(uv, tile);
    uint2 size = tile_size();
    float2 px = dx * size, py = dy * size;
    float lx = length(px), ly = length(py);
    float longer = max(lx, ly), shorter = max(min(lx, ly), 1e-3);
    float taps = clamp(ceil(longer / shorter - 0.2), 1, 4);
    uint last = 0;
    [loop] while (last < 11 && (size.x & 1) == 0 && (size.y & 1) == 0 && min(size.x, size.y) >= 32) { size /= 2; last++; }
    // A quarter of a size sharper than the pixel: the upscaler puts several pictures together.
    float level = clamp(log2(max(longer / taps, shorter)) - 0.25, 0, (float)last);
    uint low = (uint)level;
    float2 way = lx >= ly ? dx : dy;
    float4 sum = 0;
    [loop] for (float i = 0; i < taps; i++) {
        float2 at = uv + way * ((i + 0.5) / taps - 0.5);
        sum += lerp(sample_level(at, tile, low), sample_level(at, tile, min(low + 1, last)), level - low);
    }
    return sum / taps;
}
struct O { float4 colour : SV_Target0; float4 motion : SV_Target1; };
// How lit a cel shaded model is, all over: what the others are where the sun falls on them from the front.
#define CEL_LIGHT 0.7
// How much more a body of chakra shines (KURAMA in the player's video, 18/12: 245, 255, 204 where his picture is 232, 216,
// 152, while GAI beside him shows 0.9 of his own). 1.6 took ours from 211, 204, 162 to 228, 223, 193 (film l33-kurama-b):
// his red, the surest of the three (his forest greens the others), asked for 1.17 more.
#define CHAKRA_GLOW 1.9
// Where the falloff of a body of chakra is read down: its material's number (0.4 on 12 of KURAMA's 14 meshes, 0.45 on his
// jacket; what the game does with it is not established). Read down by how lit the point is (our light stands by the
// camera), the band covered most of him (film l33, 18/12); the game's has a few pixels, more on the side of its sun.
#define RIM_ROW 0.4
// How much of its falloff's orange a body of chakra's band is, against the lit body under it, and how much that orange
// shines. The player's video (18/12, without the game's display): no pixel of KURAMA's band bluer than 40 goes under it,
// its heart 227, 126, 68, where the picture's orange is 216, 102, 35; ours, laid whole and shining with the body,
// 233, 142, 22 at its heart and 44 % of it under 40.
#define RIM_MIX 0.85
#define RIM_GLOW 1.3
// How much the orange between the cells of the coat's flames darkens it (their picture: 222, 113, 49). Laid whole, its hem
// was pure orange, blue under 40 (5.4 pixels for each hundred of his body); the game's is pale, none under 40.
#define FLAME_MIX 0.5
// Value noise and its sum over octaves, for the glows' torn edges and moving insides.
float hash31(float3 p) { p = frac(p * 0.3183099 + 0.1); p *= 17.0; return frac(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float vnoise(float3 x) {
    float3 i = floor(x), f = frac(x);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(lerp(hash31(i), hash31(i + float3(1, 0, 0)), f.x), lerp(hash31(i + float3(0, 1, 0)), hash31(i + float3(1, 1, 0)), f.x), f.y),
                lerp(lerp(hash31(i + float3(0, 0, 1)), hash31(i + float3(1, 0, 1)), f.x), lerp(hash31(i + float3(0, 1, 1)), hash31(i + float3(1, 1, 1)), f.x), f.y), f.z);
}
float fbm(float3 x) {
    float a = 0.5, s = 0;
    [unroll] for (int k = 0; k < 4; k++) { s += a * vnoise(x); x = x * 2.03 + 17.1; a *= 0.5; }
    return s;
}
// How far the ray from the camera (at 0, unit `d`) passes from the segment a..b (the closest points of the two).
float ray_seg(float3 d, float3 a, float3 b) {
    float3 ab = b - a;
    float A = dot(ab, ab), B = dot(ab, d), C = dot(a, d), D = dot(a, ab);
    float den = A - B * B;
    float s = den > 1e-6 ? saturate((B * C - D) / den) : 0;
    float3 q = a + ab * s;
    return length(q - d * max(dot(q, d), 0));
}
// The angle between two angles, in -pi..pi.
float wrap(float a) { return a - 6.2831853 * floor(a / 6.2831853 + 0.5); }
// Twinkling points on a grid of `cells` over `q`, about `share` of the cells lit.
float sparks(float3 q, float cells, float share, float tm) {
    float3 g = q * cells;
    float3 cell = floor(g);
    float h = hash31(cell);
    float d = length(frac(g) - 0.5);
    float twinkle = 0.5 + 0.5 * sin(tm * (6 + 10 * h) + h * 40);
    return step(1 - share, h) * pow(saturate(1 - d * 2.2), 3) * twinkle;
}
// GOJO SATORU's techniques after the anime (the player's pictures and the Hollow Purple clip, 04/12): each glow is
// worked out per pixel from where the pixel's ray passes its centre (`d`: that distance over the radius; `ang`: the
// angle round the centre as seen from the camera; `q`: the point of the ball's near face, turning with time), and
// blended over the scene: light added (premultiplied: the alpha only darkens, the red's black ring).
// Looks (ROW(4).x): 0 BLUE, 1 RED, 2 PURPLE, 3 RING, 4 VOID, 5 FLASH, 6 STREAKS, 7 SCORCH, 8 LINES, 9 BARRIER, 10 BOLTS,
// 11 ARC, 13 STOP;
// ROW(4).y the seconds, ROW(4).z the radius in metres, ROW(4).w a look's own value.
// How deep the title's picture is there (its own depth, reversed). Here none is read: nothing nearer than the far plane.
float seen_depth(float2 at) { return 0; }
// How much of a ball of light about `centre`, seen `t` along the ray, is before what the title has there.
float before_it(float2 at, float t, float deep) { return 1; }
// The title's colour there, from its copy.
float3 title_at(float2 p) {
    int2 at = clamp(int2(p), 0, int2(copied.yz) - 1);
    uint2 raw = scene.Load2((uint)at.y * (uint)copied.x + (uint)at.x * 8);
    return max(float3(f16tof32(raw.x), f16tof32(raw.x >> 16), f16tof32(raw.y)), 0);
}
// A colour of a world where time stands still: drained, cold, a little harder, as bright as it was.
float3 drained(float3 c, float mean) {
    float grey = dot(c, float3(0.2126, 0.7152, 0.0722));
    return pow(max(grey / mean, 1e-5), 1.12) * mean * float3(0.82, 0.96, 1.92);
}
// The same colour turned round about the middle brightness of the picture, as a negative has it.
float3 turned_round(float3 c, float mean) {
    float middle = mean * 1.4;
    return min(middle * middle / max(c, middle * 0.06), middle * 8);
}
// STOP (15/12): time stopped. What it has reached (a ball about whom it leaves, told by how far each point of the picture is)
// is drained of its colours, and nearer than another those are turned round; its bubble swells out of him and comes back, seen by its rim and by the
// line it draws on the ground and the walls, what is behind its edge bent. The eye is always in the shell this is drawn on:
// each point of the picture once.
O stopped(V v) {
    float3 centre = float3(ROW(0).w, ROW(1).w, ROW(2).w), dir = normalize(v.rel), ahead = clip[3].xyz;
    float ball = v.glow.r, front = v.glow.g, inner = v.glow.b, still = saturate(v.glow.a);
    float mean = max(v.lum, 1e-4), tm = ROW(4).y;
    // How far the title's own surface is along the ray: its depth is clip[2] over the distance ahead.
    float deep = clip[2].w / max(seen_depth(v.at.xy) - dot(clip[2].xyz, ahead), 1e-9);
    float far_ = min(deep / max(dot(dir, ahead), 1e-3), 2e4);
    float from = length(dir * far_ - centre);
    float rim = 0;
    float2 bend_ = 0;
    if (ball > 0.05) {
        float m = dot(centre, dir), near2 = dot(centre, centre) - m * m, h2 = ball * ball - near2;
        if (h2 > 0) {
            float h = sqrt(h2);
            [unroll] for (int k = 0; k < 2; k++) {
                float t = k == 0 ? m - h : m + h;
                if (t <= 0 || t >= far_) continue;
                float3 n = (dir * t - centre) / ball;
                float edge = pow(1 - abs(dot(n, dir)), 3);
                float torn = 0.55 + 0.9 * fbm(n * 5.0 + float3(0, 0, tm * 2.5));
                rim += edge * torn * 1.5 + 0.05 * torn;
                bend_ += float2(dot(n, normalize(clip[0].xyz)), -dot(n, normalize(clip[1].xyz))) * edge;
            }
        } else if (m > 0) {
            rim += exp(-(sqrt(near2) - ball) / (0.02 * ball + 0.02)) * 0.8 * step(m, far_);
        }
        rim += exp(-pow((from - ball) / (0.10 + 0.014 * ball), 2)) * 1.6;
    }
    // (The sky is as far as the last houses: it goes with them.)
    float there = min(from, 160.0);
    float reached = front <= 0 ? 0 : smoothstep(front * 1.01 + 0.1, front * 0.97, there);
    float turned = inner <= 0 ? 0 : smoothstep(inner * 1.01 + 0.1, inner * 0.97, there);
    float3 light = float3(0.66, 0.52, 1.0) * rim * 5.0 * mean;
    O g;
    g.motion = 0;
    if (copied.w == 0) {
        // The title's picture cannot be read: what is there taken in part (past the whole: turned round), cold light added.
        float part = reached * lerp(0.45 * still, 1.5, turned);
        g.colour = float4(light + reached * mean * lerp(float3(0.05, 0.08, 0.3) * still, float3(1.7, 1.6, 1.9), turned), part);
        return g;
    }
    float2 half_ = jitter.zw * 0.5, p = (v.at.xy - half_) / half_.y;
    float swell = ROW(4).w * saturate(1 - dot(p, p) * 0.45);
    float3 c = title_at(half_ + p * (1 - swell) * half_.y + bend_ * half_.y * 0.09);
    c = lerp(c, drained(c, mean), 0.86 * still * reached);
    c = exp(lerp(log(max(c, 1e-6)), log(turned_round(c, mean)), turned * reached));
    g.colour = float4(c + light, 1);
    return g;
}
O glow(V v) {
    if (ROW(4).x > 12.5) return stopped(v);
    float kind = ROW(4).x, tm = ROW(4).y, radius = max(ROW(4).z, 1e-3);
    float3 centre = float3(ROW(0).w, ROW(1).w, ROW(2).w);
    float3 dir = normalize(v.rel);
    float3 col = v.glow.rgb;
    float3 light = 0;
    float dark = 0, cover = 0;
    if (kind > 11.5) {
        // SPRITE (SUKUNA, 11/12): a picture of the sprite sheet (bound in the atlas's place for the glows; its table:
        // offset, width and height of each) on the square across the axis through the centre, `radius` from the
        // centre to the end of its longer side. Where the view ray meets that plane.
        float t0 = dot(centre, dir);
        if (length(v.rel) < t0) discard;
        float3 n = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
        float3 eu = normalize(float3(ROW(0).x, ROW(1).x, ROW(2).x));
        float3 ev = normalize(float3(ROW(0).y, ROW(1).y, ROW(2).y));
        float dn = dot(dir, n);
        if (abs(dn) < 1e-4) discard;
        float t = dot(centre, n) / dn;
        if (t <= 0) discard;
        float3 local = dir * t - centre;
        uint id = (uint)ROW(4).w;
        if (id >= atlas.Load(8)) discard;
        uint base = atlas.Load(12 + id * 8), wh = atlas.Load(16 + id * 8);
        uint w = wh & 0xFFFF, h = wh >> 16;
        float longer = (float)max(w, h);
        float2 uv = float2(dot(local, eu), dot(local, ev)) / radius * float2(longer / w, longer / h);
        if (abs(uv.x) > 1 || abs(uv.y) > 1) discard;
        float2 f = float2(uv.x * 0.5 + 0.5, 0.5 - uv.y * 0.5) * float2(w, h) - 0.5;
        int2 lo = (int2)floor(f);
        float2 fr = f - floor(f);
        float4 s = 0;
        [unroll] for (int k = 0; k < 4; k++) {
            int2 at = clamp(lo + int2(k & 1, k >> 1), int2(0, 0), int2((int)w - 1, (int)h - 1));
            uint px = atlas.Load(base + ((uint)at.y * w + (uint)at.x) * 4);
            float4 c4 = float4(px & 255, (px >> 8) & 255, (px >> 16) & 255, px >> 24) / 255.0;
            s += c4 * ((k & 1) ? fr.x : 1 - fr.x) * ((k >> 1) ? fr.y : 1 - fr.y);
        }
        if (tm > 1.5) {
            // Drawn as the light it is (`scene::ORB_HOT`): a ball, that the ground takes little by little; and what is all
            // round the eye is a thinner veil.
            tm -= 2;
            float far_ = length(centre);
            s.a *= before_it(v.at.xy, t, min(radius * 0.8, far_ * 0.75) * sqrt(max(1 - dot(local, local) / (radius * radius), 0.09)));
            s.a *= lerp(0.45, 1, saturate(far_ / radius - 0.4));
        }
        light = s.rgb * col * s.a;
        dark = tm > 0.5 ? s.a : 0;
    } else if (kind > 10.5) {
        // ARC: one free bolt of lightning (06/12, the player: "je ne veux pas que ce soit un cercle, je veux vraiment
        // que ce soit des éclairs libres, rouges et noirs et rouges"): a jagged line in space from the centre minus the
        // axis times the radius to the centre plus it, bent across its way by noise (most in its middle), a branch off
        // it; drawn up to `b` of its length (0 to 1), its shape changed 12 times a second (and gone for some of them).
        // Colour r its red, g over 0.5 a red-hot core (else black at the core in a red glow); own value its seed.
        float t = dot(centre, dir);
        if (length(v.rel) < t) discard;
        float3 axis = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
        float3 e1 = normalize(cross(axis, abs(axis.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0)));
        float3 e2 = cross(axis, e1);
        float grow = saturate(col.b);
        float seed = ROW(4).w * 37.0;
        float tick = floor(tm * 12.0);
        float on = step(0.12, hash31(float3(seed, tick, 2)));
        float wide = 0.006 + 0.004 * radius;
        float core = 0, halo_ = 0;
        float3 prev = centre - axis * radius;
        float sb = 0.25 + 0.4 * hash31(float3(seed, tick, 4));
        float3 fork = prev;
        [loop] for (int k = 1; k <= 18; k++) {
            float s = k / 18.0;
            if (s > grow + 0.03) break;
            float env = sin(3.14159265 * s);
            float n1 = (vnoise(float3(s * 6.0, seed, tick)) - 0.5) + 0.4 * (vnoise(float3(s * 19.0, seed + 5.0, tick)) - 0.5);
            float n2 = (vnoise(float3(s * 6.0, seed + 9.0, tick)) - 0.5) + 0.4 * (vnoise(float3(s * 19.0, seed + 13.0, tick)) - 0.5);
            float3 p = centre + axis * radius * (2 * s - 1) + (e1 * n1 + e2 * n2) * radius * 0.6 * env;
            if (abs(s - sb) < 0.5 / 18.0) fork = p;
            float dd = ray_seg(dir, prev, p);
            float w = wide * (1.0 - 0.55 * s);
            float aa = fwidth(dd) * 0.8;
            core = max(core, smoothstep(w + aa, w * 0.3, dd));
            halo_ = max(halo_, exp(-pow(dd / (w * 5.0), 2)));
            prev = p;
        }
        // The branch, from its fork, turned off to a side, a third as long.
        if (grow > sb) {
            float3 bdir = normalize(axis + (e1 * (hash31(float3(seed, tick, 6)) - 0.5) + e2 * (hash31(float3(seed, tick, 8)) - 0.5)) * 2.2);
            float3 bq = fork;
            float reach = radius * 0.75 * saturate((grow - sb) / 0.3);
            float3 b1 = cross(bdir, e2);
            [loop] for (int j = 1; j <= 8; j++) {
                float s = j / 8.0;
                float jag = vnoise(float3(s * 9.0, seed + 21.0, tick)) - 0.5;
                float3 p = fork + bdir * reach * s + b1 * jag * reach * 0.5 * sin(3.14159265 * s);
                float dd = ray_seg(dir, bq, p);
                float w = wide * 0.6 * (1.0 - 0.6 * s);
                float aa = fwidth(dd) * 0.8;
                core = max(core, smoothstep(w + aa, w * 0.3, dd));
                halo_ = max(halo_, 0.8 * exp(-pow(dd / (w * 5.0), 2)));
                bq = p;
            }
        }
        core *= on;
        halo_ *= on;
        float3 red = float3(col.r, col.r * 0.03, col.r * 0.05);
        if (col.g > 0.5) {
            light = red * (core * 2.6 + halo_ * 1.3) + float3(1, 0.55, 0.55) * core * 0.7;
            dark = 0;
        } else {
            light = red * halo_ * 1.7 * (1 - core);
            dark = core * 0.97;
        }
        cover = saturate(core + halo_ * 0.5);
    } else if (kind > 9.5) {
        // BOLTS: the BLACK FLASH (05/12 night, the player's picture): jagged lightning thrown out from the blow, each
        // with a branch, black at its core in a red glow, a red flash at the heart; face on (the shell's far side, as
        // the glows). Colour r and g the red, b how far out the bolts have come (0 to 1); they change every 1/12 s.
        float t = dot(centre, dir);
        if (length(v.rel) < t) discard;
        float3 p = dir * max(t, 0) - centre;
        float d = length(p) / radius;
        if (d > 1.0) discard;
        float3 n = normalize(-centre);
        float3 e1 = normalize(cross(abs(n.z) < 0.95 ? float3(0, 0, 1) : float3(1, 0, 0), n));
        float3 e2 = cross(n, e1);
        float2 pl = float2(dot(p, e1), dot(p, e2)) / radius;
        float grow = saturate(col.b);
        float3 red = float3(col.r, col.g, col.g);
        float tick = floor(tm * 12.0);
        float core = 0, halo_ = 0;
        [unroll] for (int k = 0; k < 9; k++) {
            float base = (k + 0.8 * hash31(float3(k, tick, 3))) * 0.6981317;
            float reach = (0.55 + 0.45 * hash31(float3(k, tick, 5))) * grow;
            float2 u = float2(cos(base), sin(base)), w = float2(-u.y, u.x);
            float s = dot(pl, u);
            float jag = (vnoise(float3(s * 7.0, k * 3.7, tick)) - 0.5) * 0.5 + (vnoise(float3(s * 21.0, k * 5.3, tick)) - 0.5) * 0.16;
            float across = abs(dot(pl, w) - jag * s);
            float along = step(0.0, s) * smoothstep(reach, reach * 0.8, s);
            float wide = 0.016 * (1.0 - 0.7 * saturate(s / max(reach, 1e-3))) + 0.004;
            float aa = fwidth(across) * 0.8;
            core = max(core, along * smoothstep(wide + aa, wide * 0.4, across));
            halo_ += along * exp(-pow(across / (wide * 5.0), 2));
            // Its branch, from a third to two thirds along it, turned off to a side.
            float sb = (0.3 + 0.35 * hash31(float3(k, tick, 11))) * reach;
            float jb = (vnoise(float3(sb * 7.0, k * 3.7, tick)) - 0.5) * 0.5;
            float2 bo = u * sb + w * (jb * sb);
            float ba = base + (hash31(float3(k, tick, 13)) - 0.5) * 1.6;
            float2 bu = float2(cos(ba), sin(ba)), bw = float2(-bu.y, bu.x);
            float2 q = pl - bo;
            float s2 = dot(q, bu);
            float j2 = (vnoise(float3(s2 * 11.0, k * 7.1, tick)) - 0.5) * 0.35;
            float across2 = abs(dot(q, bw) - j2 * s2);
            float reach2 = 0.4 * reach;
            float along2 = step(0.0, s2) * smoothstep(reach2, reach2 * 0.7, s2);
            float wide2 = wide * 0.6;
            core = max(core, along2 * smoothstep(wide2 + aa, wide2 * 0.4, across2));
            halo_ += along2 * exp(-pow(across2 / (wide2 * 5.0), 2)) * 0.7;
        }
        float flash = exp(-pow(d / (0.12 + 0.25 * grow), 2));
        float rim = exp(-pow((d - grow * 0.9) / 0.06, 2)) * 0.35 * grow;
        light = red * (saturate(halo_) * 1.6 * (1 - core) + flash * 1.8 + rim);
        dark = saturate(core * 0.97 + flash * 0.2);
        cover = saturate(core + halo_ * 0.5 + flash);
    } else if (kind > 8.5) {
        // BARRIER: INFINI GOJO's aura (the player, 04/12: "une sorte de barrière, barrière aura", no blue): a clear
        // shell round the player seen by its rim, a slow shimmer on it; a blow makes a ring run out over it from where
        // it came (its axis, column 2; ROW(4).w how fresh the blow is, 1 just struck).
        float t = dot(centre, dir);
        if (length(v.rel) < t) discard;
        float3 p = dir * max(t, 0) - centre;
        float d = length(p) / radius;
        if (d > 1.12) discard;
        float z = sqrt(saturate(1 - d * d));
        // The near face's point and its normal (where the ray enters the shell).
        float3 n = (dir * (max(t, 0) - z * radius) - centre) / radius;
        float rim = pow(saturate(1 - z), 3) * step(d, 1.0) + exp(-pow((d - 1.0) / 0.025, 2)) * 0.9;
        float shimmer = 0.55 + 0.45 * fbm(n * 4.0 + float3(0, 0, tm * 0.5));
        float3 axis = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
        float fresh = saturate(ROW(4).w);
        float ang = acos(clamp(dot(n, axis), -1, 1));
        float ripple = fresh * exp(-pow((ang - (1 - fresh) * 1.9) / 0.16, 2)) * step(d, 1.0);
        float glint = fresh * exp(-ang * 3.0) * step(d, 1.0) * 0.6;
        light = col * (rim * shimmer * 1.3 + 0.06 * shimmer * step(d, 1.0)) + lerp(col, 1, 0.6) * (ripple * 1.8 + glint);
        cover = saturate(rim * 0.5 + ripple);
    } else if (kind > 7.5) {
        // LINES: TELEPORTATION's black strokes (the player's picture, 04/12: "des traits noirs verticaux"), on the
        // character (the player, 04/12 evening: "pas sur l'écran, mais sur le personnage"): an upright shell round its
        // body (column 2: its axis times its half height), brush strokes hanging over it from above its head, thick at
        // their root and pointed at their tip, coming down as it blinks and drawn back up after; both faces drawn at
        // their own depth, so the body hides those behind it. Colour r how far they came down (0 to 1), g a seed.
        // Since the player's second look (04/12 night: "en forme d'œuf… fais-moi juste des traits noirs, une sorte de
        // carré, les lignes ne doivent pas être parallèles, une plus grande, une plus petite"): straight strokes standing
        // on the four sides of an upright box round the body (half its width: half the shell's radius; its height two
        // thirds of the shell's), each a little tilted, of its own length, height and thickness, pointed at both ends.
        // The shell, round the box, is only the canvas: the pixel's ray is cut with the box, its near side drawn by the
        // shell's near face and its far side by its far face (the body hides it).
        float3 c2 = float3(ROW(0).z, ROW(1).z, ROW(2).z);
        float tall = max(length(c2), 1e-3);
        float3 axis = c2 / tall;
        float come = saturate(col.r), seed = col.g * 97.0;
        float half_w = radius * 0.5, half_h = tall * 0.67;
        // The box turned by the seed about its axis (each blink its own).
        float turn = seed * 0.37;
        float3 f1 = normalize(cross(axis, abs(axis.z) < 0.98 ? float3(0, 0, 1) : float3(1, 0, 0)));
        float3 f2 = cross(axis, f1);
        float3 e1 = f1 * cos(turn) + f2 * sin(turn);
        float3 e2 = cross(axis, e1);
        // The ray (from the camera, at 0) in the box's frame; the slabs.
        float3 o = -float3(dot(centre, e1), dot(centre, e2), dot(centre, axis));
        float3 d = float3(dot(dir, e1), dot(dir, e2), dot(dir, axis));
        float3 inv = 1.0 / (abs(d) > 1e-5 ? d : float3(1e-5, 1e-5, 1e-5));
        float3 ext = float3(half_w, half_w, half_h);
        float3 ta = (-ext - o) * inv, tb = (ext - o) * inv;
        float3 lo = min(ta, tb), hi = max(ta, tb);
        float tn = max(max(lo.x, lo.y), lo.z), tf = min(min(hi.x, hi.y), hi.z);
        if (tf <= max(tn, 0)) discard;
        bool near_side = length(v.rel) < 0.5 * (tn + tf);
        float th = near_side ? tn : tf;
        if (th <= 0) discard;
        float3 q = o + d * th;
        // Which side (x or y) and where along it (-1 to 1); the top and bottom (z) have none.
        float ax = abs(q.x) / half_w, ay = abs(q.y) / half_w;
        if (abs(q.z) / half_h > max(ax, ay) + 1e-3) discard;
        bool on_x = ax > ay;
        float side = on_x ? (q.x > 0 ? 0 : 1) : (q.y > 0 ? 2 : 3);
        float u = (on_x ? q.y : q.x) / half_w;
        float z = q.z / half_h;
        float ink = 0;
        [unroll] for (int k = 0; k < 6; k++) {
            float h1 = hash31(float3(k, side, seed)), h2 = hash31(float3(k, side + 7, seed)), h3 = hash31(float3(k, side + 13, seed));
            float h4 = hash31(float3(k, side + 29, seed));
            if (h4 < 0.15) continue;
            // Its root (near the top, some lower), its length (some long, some short), its tilt, its thickness.
            float x0 = -0.92 + 1.84 * (k + 0.2 + 0.6 * h1) / 6.0;
            float top = 0.55 + 0.45 * h2;
            float len = (0.45 + 1.35 * h3 * h3) * come;
            float tilt = (h4 - 0.57) * 0.55;
            // Thin, all of them as the thinnest were (the player, 04/12 night: "les traits de téléportation, c'est les
            // plus fins"; 0.04 to 0.12 before).
            float wide = 0.024 + 0.014 * h2 * h1;
            // Along the stroke from its root (0) to its tip (1), and how far across it.
            float s = (top - z) / max(len, 1e-3);
            float xc = x0 + tilt * (top - z);
            float across = abs(u - xc);
            float taper = pow(saturate(s * 6.0), 0.5) * pow(saturate(1 - s), 0.6);
            float aa = fwidth(u) * 0.8;
            float w = wide * taper;
            ink = max(ink, step(0.0, s) * step(s, 1.0) * smoothstep(w + aa, w - aa, across));
        }
        if (ink <= 0) discard;
        dark = ink;
        cover = ink;
    } else if (kind > 6.5) {
        // SCORCH: a burnt patch on the ground where a technique burst (the player, 04/12): where the ray crosses its
        // plane (its axis, column 2), a ragged dark disc, blacker at the heart, a few embers glowing in it.
        float3 axis = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
        float across = dot(dir, axis);
        if (abs(across) < 1e-3) discard;
        float hit = dot(centre, axis) / across;
        // The shell's near face only (its top, over the ground: its far face lies under it and failed the depth test,
        // no patch was ever seen, gojo-test37); once per pixel, both faces being drawn.
        if (hit <= 0 || length(v.rel) > hit + 1e-3) discard;
        float3 p = dir * hit - centre;
        float rr = length(p) / radius;
        float3 e1 = normalize(cross(axis, abs(axis.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0)));
        float2 pl = float2(dot(p, e1), dot(p, cross(axis, e1))) / radius;
        float rag = 0.75 + 0.45 * fbm(float3(pl * 2.2, 11.0));
        float patch = smoothstep(rag, rag * 0.45, rr);
        float soot = 0.55 + 0.45 * fbm(float3(pl * 7.0, 3.0));
        // Embers: small round dots in a few cells (square tiles read as stickers, gojo-test39), dying out in ~20 s.
        float2 cell = pl * 11.0;
        float lit = step(0.95, hash31(float3(floor(cell), 5)));
        float dot_ = smoothstep(0.22, 0.04, length(frac(cell) - 0.5));
        float embers = lit * dot_ * patch * (0.6 + 0.4 * sin(tm * 3.0 + pl.x * 20.0)) * exp(-tm / 8.0);
        light = col * embers * 0.8;
        dark = patch * soot * 0.9;
        cover = patch;
    } else if (kind > 3.5) {
        // VOID and FLASH, seen from inside: the shell's far side only, what lies beyond it covered. Seen from outside
        // (06/12: the 1205 video's sphere seen from afar, and the small drops): its near face, covering what is in it.
        float t = dot(centre, dir);
        bool outside = length(centre) > radius;
        if (outside ? length(v.rel) > t : length(v.rel) < t) discard;
        if (kind > 5.5) {
            // STREAKS: black, lines of red, blue and white running out from the axis (column 2), as through a tunnel.
            float3 axis = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
            float3 e1 = normalize(cross(axis, abs(axis.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0)));
            float3 e2 = cross(axis, e1);
            float a = (atan2(dot(dir, e2), dot(dir, e1)) + 3.14159265) * 38.0;
            float off = acos(clamp(dot(dir, axis), -1, 1));
            float h = hash31(float3(floor(a), 1, 5));
            float flow = frac(h * 7.0 - tm * (1.5 + 2.0 * h) + off * 1.5);
            float streak = step(0.5, h) * smoothstep(0.06, 0.3, off) * (0.35 + 0.65 * flow) * exp(-pow((frac(a) - 0.5) / 0.14, 2));
            // The cold lines blue, or the colour given when it is not white (06/12: the 1205 video's purple tunnel).
            float3 cold = all(col > 0.99) ? float3(0.12, 0.3, 1) : col;
            float3 c = h > 0.85 ? float3(1, 1, 1) : (h > 0.68 ? float3(1, 0.08, 0.12) : cold);
            light = c * streak * 2.2;
            // All covered (06/12: 7 % of the world let through before, brightened as the title raises the picture's
            // brightness in the dark).
            dark = 1.0;
        } else if (kind > 4.5) {
            // FLASH: the view washed with its colour (white; black darkens it to nearly nothing).
            light = col * 2.2;
            dark = lerp(1.0, 0.75, saturate(max(col.r, max(col.g, col.b))));
        } else {
            // VOID (the Unlimited Void of the GTA V Gojo mod's video, 04/12): black space, stars, white ink clouds
            // drifting, an eclipse along the axis (column 2): a black disc in a bright, coloured ring.
            float3 axis = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
            float stars = sparks(dir, 70, 0.07, tm) + 0.6 * sparks(dir * 1.7 + 3.1, 140, 0.05, tm * 1.3);
            float ink = fbm(dir * 2.6 + float3(0, 0, tm * 0.04));
            float clouds = smoothstep(0.56, 0.6, ink) * smoothstep(-0.35, 0.1, dir.z);
            float c = acos(clamp(dot(dir, axis), -1, 1));
            // The eclipse's size (radians): its own value when given (06/12: the black hole of the 1205 video), 0.15.
            float er = ROW(4).w > 0.01 ? ROW(4).w : 0.15;
            float disc = smoothstep(er + 0.005, er - 0.005, c);
            float corona = exp(-pow((c - er - 0.01) / (0.012 * er / 0.15), 2)) * 2.0 + exp(-max(c - er - 0.01, 0) * 9 * 0.15 / er) * 0.6 * step(er, c);
            float3 rim = lerp(float3(0.35, 0.6, 1.0), float3(1.0, 0.35, 0.5), 0.5 + 0.5 * sin(atan2(dot(dir, cross(axis, float3(0, 0, 1))), dir.z) * 2 + tm));
            // Black between the stars (06/12, the player: "il y a du bleu avec les étoiles, je veux que tu mettes ça en
            // noir"): no navy of its own, and nothing of the world let through (1.5 % before, brightened in the dark).
            light = float3(1, 1, 1) * stars * 1.4 * (1 - disc) + float3(0.92, 0.95, 1) * clouds * 0.8 * (1 - disc)
                  + rim * corona * (1 - disc);
            dark = 1.0;
        }
    } else if (kind > 2.5) {
        // RING: where the ray crosses the ring's plane (its axis, column 2), a thin torn band at the radius.
        float3 axis = normalize(float3(ROW(0).z, ROW(1).z, ROW(2).z));
        float across = dot(dir, axis);
        if (abs(across) < 1e-3) discard;
        float hit = dot(centre, axis) / across;
        if (hit <= 0 || length(v.rel) < hit - 1e-3) discard;
        float3 p = dir * hit - centre;
        float rr = length(p) / radius;
        float3 e1 = normalize(cross(axis, abs(axis.z) < 0.9 ? float3(0, 0, 1) : float3(1, 0, 0)));
        float ang = atan2(dot(p, cross(axis, e1)), dot(p, e1));
        float torn = 0.45 + 0.55 * vnoise(float3(cos(ang) * 6, sin(ang) * 6, tm * 3));
        float band = exp(-pow((rr - 1) / 0.035, 2)) * torn;
        float wash = exp(-pow((rr - 0.9) / 0.2, 2)) * 0.12 * step(rr, 1.0);
        light = col * (band * 1.6 + wash) + float3(1, 1, 1) * pow(band, 3) * 0.5;
        cover = saturate(band);
    } else {
        // Keep the shell's far side only: one layer whatever the winding, also with the camera inside it.
        float t = dot(centre, dir);
        if (length(v.rel) < t) discard;
        float3 p = dir * max(t, 0) - centre;
        float d = length(p) / radius;
        float3 n = normalize(-centre);
        float3 e1 = normalize(cross(abs(n.z) < 0.95 ? float3(0, 0, 1) : float3(1, 0, 0), n));
        float3 e2 = cross(n, e1);
        float2 pl = float2(dot(p, e1), dot(p, e2)) / radius;
        float ang = atan2(pl.y, pl.x);
        float z = sqrt(saturate(1 - d * d));
        float spin = tm * 0.9;
        float3 q = float3(pl.x * cos(spin) - z * sin(spin), pl.y, pl.x * sin(spin) + z * cos(spin));
        float2 ring = float2(cos(ang), sin(ang));
        if (kind < 0.5) {
            // BLUE: a white-hot heart, a cyan ball with a torn, flaming edge, glinting specks inside, the air
            // streaking into it.
            float edge = 0.82 + 0.34 * fbm(float3(ring * 2.5, tm * 1.7));
            float flames = fbm(float3(ring * 4.0, d * 2.5 - tm * 3.0));
            float body = smoothstep(edge, edge - 0.3, d);
            float tongue = smoothstep(edge + 0.45 * flames, edge - 0.05, d) * (1 - body) * pow(flames, 1.5) * 2.2;
            float inside = fbm(q * 3.2 + float3(0, 0, tm * 0.8));
            float core = exp(-pow(d / 0.3, 2) * 2.5);
            float pull = pow(saturate(0.5 + 0.5 * sin(ang * 23 + 3 * vnoise(float3(ring * 3, 0)))), 24)
                       * smoothstep(2.0, 1.15, d) * smoothstep(0.95, 1.2, d) * (0.5 + 0.5 * sin(d * 9 + tm * 14));
            float halo = exp(-max(d - 0.75, 0) * 2.8) * 0.3;
            light = float3(0.85, 0.95, 1) * core * 2.4
                  + col * (body * (0.8 + 1.8 * inside * inside) + tongue + halo + pull * 0.6)
                  + lerp(col, 1, 0.5) * sparks(q, 9, 0.12, tm) * body * 2.2;
            // The scene behind dimmed a little: the cyan stays cyan over a bright sky instead of going pale.
            dark = body * 0.35 * (1 - core);
            cover = body;
        } else if (kind < 1.5) {
            // RED: small and fierce: a white heart, a crimson ball, a black band round it, a bright rim, rays and
            // sparks thrown out, red threads coiling round.
            float core = exp(-pow(d / 0.26, 2) * 2.2);
            float body = smoothstep(0.78, 0.5, d);
            float band = exp(-pow((d - 0.86) / 0.07, 2));
            float rim = exp(-pow((d - 1.0) / 0.05, 2)) * (0.6 + 0.4 * vnoise(float3(ring * 8, tm * 5)));
            float a = vnoise(float3(ring * 11, tm * 2.5));
            float rays = pow(a, 5) * exp(-max(d - 0.95, 0) * 1.4) * step(0.95, d) * 2.5;
            float2 cell = float2(ang * 3.183 * 5, d * 5 - tm * 4);
            float h = hash31(float3(floor(cell), 3));
            float bits = step(0.85, h) * pow(saturate(1 - length(frac(cell) - 0.5) * 2.5), 2) * smoothstep(3.0, 1.0, d) * step(1.0, d);
            float coil = pow(saturate(0.5 + 0.5 * sin(3 * ang + 7 * log(max(d, 0.05)) - tm * 7)), 40) * smoothstep(2.6, 1.3, d) * step(1.05, d);
            // Kept low: a bright red goes orange then yellow through the title's tone mapping (gojo-anime, 04/12).
            light = float3(1, 0.75, 0.75) * core * 2.2 + col * (body * 1.1 + rim * 1.6 + rays * 0.8 + bits * 1.6 + coil * 1.0)
                  + col * exp(-max(d - 0.9, 0) * 2.0) * 0.2;
            dark = max(band * 0.85, body * 0.4) * (1 - core);
            cover = max(body, band);
        } else {
            // PURPLE: big: a blinding heart, a violet ball with torn edges, magenta spiral arms turning, lightning
            // jumping out of it.
            float edge = 0.86 + 0.24 * fbm(float3(ring * 2.0, tm * 2.2));
            float body = smoothstep(edge, edge - 0.35, d);
            float arms = pow(saturate(0.5 + 0.5 * sin(2 * ang + 5.5 * log(max(d, 0.04)) - tm * 6 + 2.5 * fbm(q * 2))), 3);
            float core = exp(-pow(d / 0.3, 2) * 2.0);
            float bolts = 0;
            float tick = floor(tm * 9);
            [unroll] for (int k = 0; k < 4; k++) {
                float base = hash31(float3(k, tick, 7)) * 6.2831853;
                float bend = (vnoise(float3(d * 4.5, k * 3.1, tick)) - 0.5) * 1.1;
                float off = wrap(ang - base - bend) * d * radius;
                float reach = 1.3 + 1.0 * hash31(float3(k, tick, 9));
                bolts += exp(-pow(off / 0.025, 2)) * step(0.75, d) * smoothstep(reach, reach - 0.3, d);
            }
            float halo = exp(-max(d - 0.8, 0) * 2.0) * 0.25;
            float3 magenta = float3(col.r * 1.3, col.g * 0.5, col.b);
            // The first flight (radius 2.4 m, 3 m off) was a pale pink wall: a smaller heart, the violet kept deep and
            // the scene behind darkened so the swirl reads.
            light = float3(1, 0.92, 1) * core * 2.4 + col * body * 0.8 + magenta * arms * body * 1.6 + col * halo
                  + lerp(col, 1, 0.6) * bolts * 2.2 + lerp(col, 1, 0.4) * sparks(q, 8, 0.1, tm) * body * 1.8;
            dark = body * 0.55 * (1 - core);
            cover = body;
        }
    }
    float strength = v.glow.a;
    // The tunnel's lines lit within bounds (06/12): the world all covered, the title raises the picture's brightness
    // and the scene read behind grows brighter, the lines with it.
    float lum = (kind > 5.5 && kind < 6.5) ? clamp(v.lum, 0.05, 0.3) : v.lum;
    float scale = strength * max(lum, 0.02) * look.x * 2.0;
    O g;
    g.colour = float4(light * scale, saturate(dark * min(strength, 1)));
    float2 gn = v.now.xy / v.now.z, gb = v.before.xy / v.before.z;
    g.motion = float4((gb - gn) * float2(0.5, -0.5) * jitter.zw, 0, saturate(cover * min(strength, 1)));
    return g;
}
// A character whom the stopped time holds has the world's colours (`copied.w` past 1: half of how far they are
// drained, and twice the 63rds of how far they are turned round).
float3 of_its_time(float3 c, float lum) {
    if (copied.w <= 1) return c;
    float mean = max(lum, 1e-4), both = (copied.w - 1) * 0.5, turned = floor(both) / 63;
    c = lerp(c, drained(c, mean), 0.86 * saturate(frac(both) * 4));
    return exp(lerp(log(max(c, mean * 0.02)), log(turned_round(c, mean)), saturate(turned)));
}
[RootSignature(RS)]
O ps(V v) {
    float2 uv_dx = ddx(v.uv), uv_dy = ddy(v.uv);
    float2 fire_dx = ddx(v.uv1), fire_dy = ddy(v.uv1);
    if (v.tile.x == 254) return glow(v);
    // A real branch (11/12, SUKUNA's kimono): `?:` reads both sides, and tile 255 (a material without a texture, on a
    // model that has an atlas) then read far past the atlas buffer: the device was removed.
    float4 base = float4(v.c.rgb, 1);
    if (look.w != 0 && v.tile.x != 255) base = sample_seen(v.uv, v.tile.x, uv_dx, uv_dy);
    if (base.a < 0.5) discard;
    // The flames that eat the hem of KURAMA's coat (18/12, `3nrt_fire01`, the player's video): a picture of cells, one a
    // title's frame (the frame in `segments[7].z`), each white where the coat is kept, clear where it is not and orange
    // between. Where the cell is clear the coat is not drawn (its outline neither); elsewhere its colour darkens it.
    float3 flame = 1;
    if (v.fire.x != 0 && look.w != 0) {
        uint across = max(v.fire.y, 1), cells = max(v.fire.y * v.fire.z, 1);
        uint step = ((uint)segments[7].z / max(v.fire.w, 1)) % cells;
        float2 cell = float2(step % across, step / across) / float2(across, max(v.fire.z, 1));
        float4 f = sample_seen(v.uv1 + cell, v.fire.x - 1, fire_dx, fire_dy);
        if (f.a < 0.5) discard;
        flame = lerp(1, f.rgb, FLAME_MIX);
    }
    if (look.w > 1.5 && v.tile.y != 0) {
        // Cel shaded as the source does: its ramp for this picture, read by how the point faces a light that stands by
        // the camera, to its right, is taken from the picture's own colour.
        float3 centre = float3(ROW(0).w, ROW(1).w, ROW(2).w);
        float3 lamp = normalize(normalize(-centre) + 0.7 * normalize(clip[0].xyz));
        float turned_ = saturate(0.5 + 0.5 * dot(normalize(v.n), lamp));
        if (v.tile.y == 255) {
            // The Storm games and those made as them: one picture in the light, another out of it, a hard edge between.
            base.rgb = lerp(sample_seen(v.uv, v.tile.z, uv_dx, uv_dy).rgb, base.rgb, smoothstep(0.47, 0.50, turned_));
        } else {
            uint columns = (uint)look.z & 4095;
            uint2 at = uint2(v.tile.z % columns, v.tile.z / columns) * tile_size() + uint2((uint)(turned_ * 255), v.tile.y - 1);
            base.rgb = saturate(base.rgb - texel(at).rgb);
        }
        // The chakra of the Storm games (KURAMA, SIX PATHS, the fox, KURAMA LINK; 18/12): a body whose edges its falloff
        // picture lights (the tile `tile.w >> 1` less one), read across by how the point faces the eye (0: its edge) and
        // down at RIM_ROW. Its orange is where the first is less than the second: a band along the edges, as the player's
        // video shows KURAMA. His outline is that orange, no dark line; and such a body shines of itself (CHAKRA_GLOW).
        base.rgb *= flame;
        uint rim = v.tile.w >> 1;
        float shine = 1;
        // The band's orange and how much of it is laid over the lit body (RIM_MIX, RIM_GLOW).
        float4 band = 0;
        if (rim != 0) {
            float2 at = v.line_ == 1 ? float2(0, 1) : float2(abs(dot(normalize(v.n), normalize(-v.rel))), RIM_ROW);
            float4 f = sample_tile(clamp(at, 0.02, 0.98), rim - 1);
            // His outline too: the game draws no line of a colour of its own round him.
            band = float4(f.rgb, (v.line_ == 1 ? 1 : f.a) * RIM_MIX);
            shine = CHAKRA_GLOW;
        } else if (v.line_ == 1) base.rgb = saturate(base.rgb - 0.78);
        float3 lit = lerp(pow(base.rgb, 2.2) * shine, pow(band.rgb, 2.2) * RIM_GLOW, band.a) * CEL_LIGHT;
        O c;
        c.colour = float4(of_its_time(lit * v.lum * look.x, v.lum), 1);
        float2 here = v.now.xy / v.now.z, then_ = v.before.xy / v.before.z;
        c.motion = float4((then_ - here) * float2(0.5, -0.5) * jitter.zw, 0, 1);
        return c;
    }
    float3 albedo = pow(saturate(base.rgb * flame), 2.2);
    float3 n = normalize(v.n);
    float sun = saturate(dot(n, normalize(float3(0.3, -0.25, 0.92))));
    float sky = 0.5 + 0.5 * n.z;
    float light = 0.25 + 0.2 * sky + 0.6 * sun;
    O o;
    o.colour = float4(of_its_time(albedo * light * v.lum * look.x, v.lum), 1);
    float2 now = v.now.xy / v.now.z, before = v.before.xy / v.before.z;
    o.motion = float4((before - now) * float2(0.5, -0.5) * jitter.zw, 0, 1);
    return o;
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointer is ours.
    unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("inscene"), None, None, entry, target, 0, 0, &mut code, None)?;
    }
    code.ok_or_else(windows::core::Error::empty)
}

/// The depth view format for a depth texture of `format`, if it is one.
fn depth_view(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_D32_FLOAT_S8X24_UINT => Some(DXGI_FORMAT_D32_FLOAT_S8X24_UINT),
        DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_D32_FLOAT => Some(DXGI_FORMAT_D32_FLOAT),
        DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_D24_UNORM_S8_UINT => Some(DXGI_FORMAT_D24_UNORM_S8_UINT),
        DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_D16_UNORM => Some(DXGI_FORMAT_D16_UNORM),
        _ => None,
    }
}

/// A typed render-target format for a colour texture of `format`.
fn target_view(format: DXGI_FORMAT) -> DXGI_FORMAT {
    match format {
        DXGI_FORMAT_R16G16B16A16_TYPELESS => DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16_TYPELESS => DXGI_FORMAT_R16G16_FLOAT,
        DXGI_FORMAT_R32G32_TYPELESS => DXGI_FORMAT_R32G32_FLOAT,
        other => other,
    }
}

struct InScene {
    root: ID3D12RootSignature,
    /// The shaders' bytes, compiled off the render thread ([`warm`]).
    vs: Vec<u8>,
    ps: Vec<u8>,
    /// Pipelines by (colour, motion, depth view) formats: the model's (opaque, writing depth) and the glows' (light
    /// blended over the scene, premultiplied; their motion vectors blended by how much they cover; depth tested only).
    pipelines: Vec<([DXGI_FORMAT; 3], ID3D12PipelineState, ID3D12PipelineState)>,
    model: Vmdl,
    bind: Vec<([[f32; 3]; 3], [f32; 3])>,
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    /// The look's flames, the second vertex buffer ([`Look::fire`]).
    fire: ID3D12Resource,
    /// The glowing sphere (unit radius, [`GLOW_TILE`]): its vertices, indices and index count.
    orb: (ID3D12Resource, ID3D12Resource, u32, u32),
    /// Its flames: none (zeros).
    orb_fire: ID3D12Resource,
    /// The sprite sheet (`larp_modmenu::sprites`), bound in the atlas's place while the glows are drawn; none: no
    /// sprite is drawn.
    sprites: Option<ID3D12Resource>,
    /// SUKUNA's rigid models (`larp_modmenu::props`), loaded when first asked for.
    props: std::collections::HashMap<u32, Option<Look>>,
    /// The puppets of the recording before (their joints, for the motion written).
    prev_puppets: Vec<(u32, [[f32; 3]; larp_modmenu::scene::JOINTS.len()])>,
    prev_puppets_turned: Vec<Option<larp_modmenu::scene::Turned>>,
    /// The atlas (or 4 white bytes), read by the pixel shader as a raw buffer.
    atlas: ID3D12Resource,
    constants: (ID3D12Resource, *mut u8),
    /// The colour's copy (a default buffer, in the copy-destination state between upscalings) and its size.
    copy: Option<(ID3D12Resource, (u32, u32), u32)>,
    turn: usize,
    /// The previous upscaling's camera, view matrix and each guard's joints.
    previous: Option<([f32; 3], [[f32; 4]; 4], Vec<[[f32; 3]; larp_modmenu::scene::JOINTS.len()]>, Vec<Option<larp_modmenu::scene::Turned>>)>,
    /// The previous upscaling's glowing spheres.
    previous_orbs: Vec<[f32; larp_modmenu::scene::ORB_FLOATS]>,
    /// VISAGE GOJO (06/12): the look drawn now (an index of `larp_modmenu::features::GOJO_LOOKS`) and the others
    /// loaded before, kept (never released while a list in flight may still read them; a few tens of MB of upload heap
    /// each, only for the looks the player chose). A look that failed to load is kept as `None` and not tried again.
    look: usize,
    others: Vec<(usize, Option<Look>)>,
    /// A look the menu asked for, being read and parsed by a thread of its own (10/12: the switch no longer holds the
    /// picture while 18 to 40 MB are read); drawn once it is there, the current look until then.
    reading: Option<(usize, std::thread::JoinHandle<Result<Parsed, String>>)>,
    /// The layered effects' squares (`crate::cards`), made at the first scene that has some.
    cards: Option<crate::cards::Cards>,
    /// The models that play their own motion (`crate::morphs`), made at the first scene that has one, and those of the
    /// previous upscaling.
    morphs: Option<crate::morphs::Morphs>,
    previous_morphs: Vec<larp_modmenu::morphs::Morph>,
}

/// One prepared model and its buffers (VISAGE GOJO).
struct Look {
    model: Vmdl,
    bind: Vec<([[f32; 3]; 3], [f32; 3])>,
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    atlas: ID3D12Resource,
    /// Its vertices' flames ([`FIRE_BYTES`] each; zeros for a model without them), the second vertex buffer.
    fire: ID3D12Resource,
}

/// A copy of `data` in a new upload buffer.
fn upload(host: &Host, data: &[u8]) -> Result<ID3D12Resource, String> {
    let (res, ptr) = host.upload_buffer(crate::hostmem::Pool::Upload, data.len() as u64).ok_or("upload buffer not made")?;
    // SAFETY: a mapped upload buffer of this size.
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len()) };
    Ok(res)
}

/// A model read and parsed, with its bind frames: all that needs no device (done off the render thread).
type Parsed = (Vmdl, Vec<([[f32; 3]; 3], [f32; 3])>);

fn parse(path: &std::ffi::OsStr) -> Result<Parsed, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
    let mut model = Vmdl::parse(&bytes)?;
    model.add_smaller();
    let bind = frames(&model.joints, &model.segments).ok_or("the model's bind joints make no frames")?;
    Ok((model, bind))
}

/// The in-scene shaders compiled, as bytes (the blobs are not sent between threads).
fn compile_both() -> Result<(Vec<u8>, Vec<u8>), String> {
    let bytes = |b: ID3DBlob| -> Vec<u8> {
        // SAFETY: the blob's own buffer, alive while it is copied.
        unsafe { std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec() }
    };
    let vs = compile(s!("vs"), s!("vs_5_1")).map_err(|e| format!("vertex shader: {e}"))?;
    let ps = compile(s!("ps"), s!("ps_5_1")).map_err(|e| format!("pixel shader: {e}"))?;
    Ok((bytes(vs), bytes(ps)))
}

/// Prepared off the render thread (10/12; session 2026-12-10_15-35-54_jeu: the first draw in the scene held the
/// title's picture 3.4 s, 2.65 s of it D3DCompile on the pixel shader): the shaders' bytes and the look chosen at
/// launch, read and parsed. [`warm`] starts it at the first present, once, on a thread that ends when it is done.
static SHADERS: std::sync::OnceLock<Result<(Vec<u8>, Vec<u8>), String>> = std::sync::OnceLock::new();
static FIRST_LOOK: Mutex<Option<(usize, Result<Parsed, String>)>> = Mutex::new(None);
static WARMING: AtomicBool = AtomicBool::new(false);

/// Starts the in-scene model's preparation (shaders, the launch look) if the model is wanted: at every present, a
/// load and a return once started (and while the mod is off, a cached switch).
pub(crate) fn warm() {
    if WARMING.load(Ordering::Relaxed) || !wanted() || WARMING.swap(true, Ordering::Relaxed) {
        return;
    }
    let work = || {
        let started = Instant::now();
        let look = larp_modmenu::features::gojo_look();
        if let Some(path) = larp_modmenu::features::gojo_look_path(look) {
            *FIRST_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = Some((look, parse(&path)));
        }
        let read = started.elapsed();
        let code = compile_both();
        if let Err(err) = &code {
            tracing::warn!(%err, "mod menu: the in-scene model's shaders not compiled");
        }
        let _ = SHADERS.set(code);
        crate::cards::prepare(false);
        crate::morphs::prepare(false);
        tracing::info!(look, read_ms = read.as_millis() as u64, total_ms = started.elapsed().as_millis() as u64,
            "mod menu: the in-scene model prepared off the render thread (its shaders compiled, its look read)");
    };
    if let Err(err) = std::thread::Builder::new().name("larp-gojo-warm".into()).spawn(work) {
        tracing::warn!(%err, "mod menu: no thread to prepare the in-scene model; it is prepared at its first draw");
        let _ = SHADERS.set(compile_both());
    }
}

impl Look {
    fn load(host: &Host, path: &std::ffi::OsStr) -> Result<Look, String> {
        Look::upload(host, parse(path)?)
    }

    fn upload(host: &Host, (model, bind): Parsed) -> Result<Look, String> {
        let vertices = upload(host, &model.vertices)?;
        let index_bytes: Vec<u8> = model.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let indices = upload(host, &index_bytes)?;
        let atlas = upload(host, model.atlas.as_ref().map_or(&[255u8; 4][..], |a| &a.texels))?;
        let fire = upload(host, &fire_of(&model))?;
        Ok(Look { model, bind, vertices, indices, atlas, fire })
    }
}

/// A unit sphere in our vertex layout, bound wholly to segment 0, every vertex on [`GLOW_TILE`]: (vertices, indices).
fn sphere(rings: u32, sides: u32) -> (Vec<u8>, Vec<u32>) {
    let mut v = Vec::with_capacity(((rings + 1) * (sides + 1)) as usize * VERTEX_BYTES);
    for r in 0..=rings {
        let a = std::f32::consts::PI * r as f32 / rings as f32;
        for s in 0..=sides {
            let b = std::f32::consts::TAU * s as f32 / sides as f32;
            let n = [a.sin() * b.cos(), a.sin() * b.sin(), a.cos()];
            for x in n.iter().chain(n.iter()) {
                v.extend_from_slice(&x.to_le_bytes());
            }
            v.extend_from_slice(&[255, 255, 255, 255, 0, 0, 255, 0]);
            v.extend_from_slice(&[0u8; 8]);
            v.extend_from_slice(&[GLOW_TILE, 0, 0, 0]);
        }
    }
    let mut i = Vec::with_capacity((rings * sides * 6) as usize);
    for r in 0..rings {
        for s in 0..sides {
            let (a, b) = (r * (sides + 1) + s, (r + 1) * (sides + 1) + s);
            i.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    (v, i)
}
// SAFETY: D3D12 objects are free-threaded; the mapped constants are only written under the lock of [`IN_SCENE`].
unsafe impl Send for InScene {}

static IN_SCENE: Mutex<Option<InScene>> = Mutex::new(None);
static FAILED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// The frame each upscaling shows, found when the title records it ([`choose`]), by upscaling id; the oldest go first.
static CHOSEN: Mutex<std::collections::VecDeque<(u64, larp_modmenu::scene::Shown)>> = Mutex::new(std::collections::VecDeque::new());
const CHOSEN_KEPT: usize = 16;

/// `LARP_MOD_MODELS_AT_DRAW=1`: the scene is chosen where the upscaling is drawn (on Darner's submitting thread), as
/// before 05/12, rather than where the title records it.
fn chosen_at_draw() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_MOD_MODELS_AT_DRAW").is_ok_and(|v| v == "1"))
}

fn wanted() -> bool {
    larp_modmenu::scene::enabled() && larp_modmenu::characters::first_model().is_some() && !FAILED.load(Ordering::Relaxed)
}

/// Chooses the scene upscaling `id` will draw, on the title's thread as it records the upscaling (05/12). Darner turns
/// the title's lists into ours later, on its submitting thread, a varying time after (its preparing took 30 ms a frame
/// in session 2026-12-05_01-27-00_jeu): chosen there, the newest scenes had moved on by a varying number of the title's
/// frames, and GOJO shook and drove ahead of his car. Only the frame's number is kept here: its scene is taken where
/// the upscaling is drawn ([`larp_modmenu::scene::resolve`]), when the next frame (its camera) is written too.
pub(crate) fn choose(id: u64, up: &Upscale) {
    if !wanted() || chosen_at_draw() {
        return;
    }
    let shown = larp_modmenu::scene::identify(up.camera.jitter);
    let mut chosen = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
    if chosen.len() == CHOSEN_KEPT {
        chosen.pop_front();
    }
    chosen.push_back((id, shown));
}

/// The frame found for upscaling `id` ([`choose`]), taken.
fn take(id: u64) -> Option<larp_modmenu::scene::Shown> {
    let mut chosen = CHOSEN.lock().unwrap_or_else(|e| e.into_inner());
    let at = chosen.iter().position(|c| c.0 == id)?;
    chosen.remove(at).map(|c| c.1)
}

/// Whether the model was drawn in the scene lately (then not over the presented picture).
pub(crate) fn drew_lately() -> bool {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < RECENT)
}

impl InScene {
    fn new(host: &Host) -> Result<Self, String> {
        // The look chosen at launch (LARP_MOD_MODEL_LOOK), else the first (LARP_MOD_MODEL); the first if the chosen
        // one does not load.
        let mut look = larp_modmenu::features::gojo_look();
        let first = larp_modmenu::characters::first_model().ok_or("no model of ours installed")?;
        let mut others = Vec::new();
        // The launch look as warm() read it, if it is still the one asked for (else read here).
        let ready = FIRST_LOOK.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(at, _)| *at == look);
        let path = if look == 0 { Some(first.clone()) } else { larp_modmenu::features::gojo_look_path(look) };
        let chosen = match ready {
            Some((_, parsed)) => Some(parsed.and_then(|p| Look::upload(host, p))),
            None => path.map(|p| Look::load(host, &p)),
        };
        let loaded = match chosen {
            Some(Ok(l)) => l,
            Some(Err(err)) if look != 0 => {
                tracing::warn!(look, %err, "mod menu: VISAGE GOJO, the chosen look not loaded; the first one instead");
                others.push((look, None));
                look = 0;
                Look::load(host, &first)?
            }
            Some(Err(err)) => return Err(err),
            None => {
                look = 0;
                Look::load(host, &first)?
            }
        };
        let Look { model, bind, vertices, indices, atlas, fire } = loaded;
        let (vs, ps) = SHADERS.get().ok_or("the in-scene shaders not compiled yet")?.clone()?;
        let upload = |data: &[u8]| upload(host, data);
        let (orb_vertices, orb_indices) = sphere(16, 24);
        let orb_index_bytes: Vec<u8> = orb_indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let orb = (upload(&orb_vertices)?, upload(&orb_index_bytes)?, orb_vertices.len() as u32, orb_indices.len() as u32);
        let orb_fire = upload(&vec![0u8; (orb_vertices.len() / VERTEX_BYTES).max(1) * FIRE_BYTES])?;
        let constants = host.upload_buffer(crate::hostmem::Pool::Upload, (SLOTS * SLOT_BYTES) as u64).ok_or("constant buffer not made")?;
        // SAFETY: the vertex shader's own bytes, alive through the call.
        let root: ID3D12RootSignature = unsafe {
            host.device
                .CreateRootSignature(0, &vs)
                .map_err(|e| e.to_string())?
        };
        Ok(InScene {
            root,
            vs,
            ps,
            pipelines: Vec::new(),
            model,
            bind,
            vertices,
            indices,
            fire,
            orb,
            orb_fire,
            sprites: larp_modmenu::sprites::sheet().and_then(|s| upload(&s.bytes).ok()),
            props: Default::default(),
            prev_puppets: Vec::new(),
            prev_puppets_turned: Vec::new(),
            atlas,
            constants,
            copy: None,
            turn: 0,
            previous: None,
            previous_orbs: Vec::new(),
            look,
            others,
            reading: None,
            cards: None,
            morphs: None,
            previous_morphs: Vec::new(),
        })
    }

    /// VISAGE GOJO: the look the menu asks for drawn from now on. The first time, it is read and parsed by a thread
    /// of its own and drawn once there (the current look until then; 10/12, no pause any more); kept as it is when
    /// that look does not load.
    fn follow_look(&mut self, host: &Host) {
        // A look read: its buffers made, kept with the others (whichever look the menu asks for now).
        if self.reading.as_ref().is_some_and(|(_, t)| t.is_finished())
            && let Some((at, thread)) = self.reading.take()
        {
            let loaded = thread.join().unwrap_or_else(|_| Err("the reading thread panicked".into())).and_then(|p| Look::upload(host, p));
            match &loaded {
                Ok(l) => tracing::info!(look = at, vertices = l.model.vertices.len() / VERTEX_BYTES, "mod menu: VISAGE GOJO, look loaded"),
                Err(err) => tracing::warn!(look = at, %err, "mod menu: VISAGE GOJO, look not loaded; the current one kept"),
            }
            self.others.push((at, loaded.ok()));
        }
        let want = larp_modmenu::features::gojo_look();
        if want == self.look {
            // The other forms read while nothing is asked for, one after the other.
            static PICTURES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
            if self.reading.is_none()
                && PICTURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 90 == 0
                && let Some(next) = larp_modmenu::features::looks_ahead().into_iter().find(|l| *l != self.look && !self.others.iter().any(|o| o.0 == *l))
                && let Some(path) = larp_modmenu::features::gojo_look_path(next)
                && let Ok(t) = std::thread::Builder::new().name("larp-gojo-look".into()).spawn(move || parse(&path))
            {
                self.reading = Some((next, t));
            }
            return;
        }
        let at = match self.others.iter().position(|(i, _)| *i == want) {
            Some(at) => at,
            None => {
                if self.reading.is_none()
                    && let Some(path) = larp_modmenu::features::gojo_look_path(want)
                {
                    match std::thread::Builder::new().name("larp-gojo-look".into()).spawn(move || parse(&path)) {
                        Ok(thread) => self.reading = Some((want, thread)),
                        Err(err) => {
                            tracing::warn!(look = want, %err, "mod menu: VISAGE GOJO, no thread to read the look; the current one kept");
                            self.others.push((want, None));
                        }
                    }
                }
                return;
            }
        };
        let Some(next) = self.others[at].1.take() else { return };
        let before = Look {
            model: std::mem::replace(&mut self.model, next.model),
            bind: std::mem::replace(&mut self.bind, next.bind),
            vertices: std::mem::replace(&mut self.vertices, next.vertices),
            indices: std::mem::replace(&mut self.indices, next.indices),
            atlas: std::mem::replace(&mut self.atlas, next.atlas),
            fire: std::mem::replace(&mut self.fire, next.fire),
        };
        self.others[at] = (self.look, Some(before));
        tracing::info!(from = self.look, to = want, "mod menu: VISAGE GOJO, look changed");
        self.look = want;
    }

    fn pipeline(&mut self, host: &Host, formats: [DXGI_FORMAT; 3]) -> Result<(ID3D12PipelineState, ID3D12PipelineState), String> {
        if let Some((_, p, g)) = self.pipelines.iter().find(|(f, _, _)| *f == formats) {
            return Ok((p.clone(), g.clone()));
        }
        let element = |name: PCSTR, format: DXGI_FORMAT, offset: u32| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: name,
            SemanticIndex: 0,
            Format: format,
            InputSlot: 0,
            AlignedByteOffset: offset,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        };
        let layout = [
            element(s!("POSITION"), DXGI_FORMAT_R32G32B32_FLOAT, 0),
            element(s!("NORMAL"), DXGI_FORMAT_R32G32B32_FLOAT, 12),
            element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, 24),
            element(s!("BLENDINDICES"), DXGI_FORMAT_R8G8_UINT, 28),
            element(s!("BLENDWEIGHT"), DXGI_FORMAT_R8G8_UNORM, 30),
            element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, 32),
            element(s!("TILE"), DXGI_FORMAT_R8G8B8A8_UINT, 40),
            // The second buffer: the flames ([`FIRE_BYTES`] a vertex).
            D3D12_INPUT_ELEMENT_DESC { InputSlot: 1, SemanticIndex: 1, ..element(s!("TEXCOORD"), DXGI_FORMAT_R16G16_FLOAT, 0) },
            D3D12_INPUT_ELEMENT_DESC { InputSlot: 1, ..element(s!("FIRE"), DXGI_FORMAT_R8G8B8A8_UINT, 4) },
        ];
        // SAFETY: the blobs' own bytes and the layout, alive through the call.
        let make = |glowing: bool| -> Result<ID3D12PipelineState, String> { unsafe {
            let code = |b: &Vec<u8>| D3D12_SHADER_BYTECODE { pShaderBytecode: b.as_ptr().cast(), BytecodeLength: b.len() };
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&self.root),
                VS: code(&self.vs),
                PS: code(&self.ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: if glowing { D3D12_DEPTH_WRITE_MASK_ZERO } else { D3D12_DEPTH_WRITE_MASK_ALL },
                    DepthFunc: D3D12_COMPARISON_FUNC_GREATER_EQUAL,
                    ..Default::default()
                },
                InputLayout: D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: layout.as_ptr(), NumElements: layout.len() as u32 },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 2,
                DSVFormat: formats[2],
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            desc.RTVFormats[0] = formats[0];
            desc.RTVFormats[1] = formats[1];
            // The colour's alpha is left as the title wrote it.
            desc.BlendState.RenderTarget[0].RenderTargetWriteMask = (D3D12_COLOR_WRITE_ENABLE_RED.0 | D3D12_COLOR_WRITE_ENABLE_GREEN.0 | D3D12_COLOR_WRITE_ENABLE_BLUE.0) as u8;
            desc.BlendState.RenderTarget[1].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            desc.BlendState.IndependentBlendEnable = true.into();
            if glowing {
                let first = desc.BlendState.RenderTarget[0];
                let blend = |src: D3D12_BLEND, dest: D3D12_BLEND| D3D12_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: true.into(),
                    SrcBlend: src,
                    DestBlend: dest,
                    BlendOp: D3D12_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D12_BLEND_ZERO,
                    DestBlendAlpha: D3D12_BLEND_ONE,
                    BlendOpAlpha: D3D12_BLEND_OP_ADD,
                    ..first
                };
                desc.BlendState.RenderTarget[0] = blend(D3D12_BLEND_ONE, D3D12_BLEND_INV_SRC_ALPHA);
                let mask = desc.BlendState.RenderTarget[1].RenderTargetWriteMask;
                desc.BlendState.RenderTarget[1] = D3D12_RENDER_TARGET_BLEND_DESC { RenderTargetWriteMask: mask, ..blend(D3D12_BLEND_SRC_ALPHA, D3D12_BLEND_INV_SRC_ALPHA) };
            }
            host.device.CreateGraphicsPipelineState(&desc).map_err(|e| e.to_string())
        } };
        let (pso, glow) = (make(false)?, make(true)?);
        self.pipelines.push((formats, pso.clone(), glow.clone()));
        Ok((pso, glow))
    }

    /// The colour's copy for a picture of `size`: a default buffer of rows of `pitch` bytes, made when the size changes.
    fn copy_buffer(&mut self, host: &Host, size: (u32, u32)) -> Option<(ID3D12Resource, u32)> {
        if let Some((b, s, pitch)) = &self.copy
            && *s == size
        {
            return Some((b.clone(), *pitch));
        }
        let pitch = (size.0 * 8).next_multiple_of(256);
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: u64::from(pitch) * u64::from(size.1),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer, kept in the copy-destination state between upscalings.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
                .ok()?;
        }
        let made = made?;
        self.copy = Some((made.clone(), size, pitch));
        Some((made, pitch))
    }
}

/// `LARP_MOD_MODEL_LIGHT` (default 1): how bright the model is against the scene's own brightness.
fn light_scale() -> f32 {
    static LIGHT: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    // A surface of albedo 0.18 under the full light comes out at the scene's log-average luminance.
    *LIGHT.get_or_init(|| std::env::var("LARP_MOD_MODEL_LIGHT").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32).clamp(0.05, 20.0))
        * (1.0 / (0.18 * 0.85))
}

/// `LARP_GOJO_GLOW` (default 1): how bright GOJO SATORU's glowing spheres are.
fn glow_scale() -> f32 {
    static GLOW: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *GLOW.get_or_init(|| std::env::var("LARP_GOJO_GLOW").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0f32).clamp(0.05, 50.0))
}

/// How far past its radius a glow's shell reaches (its halo, flames, rays, lightning), by its look.
fn halo(look: f32) -> f32 {
    use larp_modmenu::scene::{ORB_FLASH, ORB_PURPLE, ORB_RED, ORB_RING, ORB_STREAKS, ORB_VOID};
    if look == larp_modmenu::scene::ORB_STOP || look == ORB_VOID || look == ORB_FLASH || look == ORB_STREAKS || look == larp_modmenu::scene::ORB_LINES || look == larp_modmenu::scene::ORB_BOLTS {
        1.0
    } else if look == larp_modmenu::scene::ORB_ARC {
        // Its bends (0.6 of its half length at most across) and its branch.
        1.6
    } else if look == larp_modmenu::scene::ORB_SPRITE {
        // The ball round the square (its corners at the square root of 2).
        1.5
    } else if look == larp_modmenu::scene::ORB_BARRIER {
        1.15
    } else if look == ORB_RED {
        3.2
    } else if look == ORB_PURPLE {
        2.6
    } else if look == ORB_RING || look == larp_modmenu::scene::ORB_SCORCH {
        1.3
    } else {
        2.1
    }
}

/// One orb's rows for the shader (GOJO SATORU, 04/12): the unit sphere scaled by its radius times its halo (and by its
/// flatness along its axis), put at its centre relative to `camera`; its colour and strength (times `glow`); its look,
/// seconds and radius.
fn orb_rows(o: &[f32; larp_modmenu::scene::ORB_FLOATS], camera: [f32; 3], glow: f32) -> [f32; 20] {
    let (r, flat) = (o[3], if o[10] > 0.0 { o[10] } else { 1.0 });
    let reach = r * halo(o[8]);
    let axis = {
        let mut a = [o[12], o[13], o[14]];
        let mut l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if l <= 1e-4 && o[8] == larp_modmenu::scene::ORB_SPRITE {
            // A sprite with no axis faces the camera.
            a = [camera[0] - o[0], camera[1] - o[1], camera[2] - o[2]];
            l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        }
        if l > 1e-4 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] }
    };
    // Two unit vectors across the axis.
    let other = if axis[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let u = {
        let c = cross(other, axis);
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        [c[0] / l, c[1] / l, c[2] / l]
    };
    let v = cross(axis, u);
    // A sprite's turn in its plane (its sixteenth float; 0 for every other look).
    let (u, v) = if o[8] == larp_modmenu::scene::ORB_SPRITE && o[15] != 0.0 {
        let (s, c) = o[15].sin_cos();
        ([u[0] * c + v[0] * s, u[1] * c + v[1] * s, u[2] * c + v[2] * s], [v[0] * c - u[0] * s, v[1] * c - u[1] * s, v[2] * c - u[2] * s])
    } else {
        (u, v)
    };
    let centre = [o[0] - camera[0], o[1] - camera[1], o[2] - camera[2]];
    let mut out = [0f32; 20];
    for k in 0..3 {
        out[k * 4..k * 4 + 4].copy_from_slice(&[u[k] * reach, v[k] * reach, axis[k] * reach * flat, centre[k]]);
    }
    out[12..16].copy_from_slice(&[o[4], o[5], o[6], if o[8] == larp_modmenu::scene::ORB_STOP { o[7] } else { o[7] * glow }]);
    out[16..20].copy_from_slice(&[o[8], o[9], r, o[11]]);
    out
}

/// The model drawn over each guard's skeleton into upscaling `up`'s colour, depth and motion vectors, recorded in
/// `list` (where the title's list is, before the upscaling). Whether anything was drawn.
pub(crate) fn draw(list: &HostList, up: &Upscale, id: u64) -> bool {
    if !wanted() {
        return false;
    }
    let scene = match take(id) {
        Some(shown) if !chosen_at_draw() => larp_modmenu::scene::resolve(shown),
        _ => larp_modmenu::scene::peek(up.camera.jitter),
    };
    let Some(scene) = scene else { return false };
    let Some(host) = crate::host::host() else { return false };
    let mut guard = IN_SCENE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        // Prepared off the render thread: drawn over the picture until it is there (a few seconds after the start).
        warm();
        if SHADERS.get().is_none() {
            return false;
        }
        match InScene::new(host) {
            Ok(made) => {
                tracing::info!(vertices = made.model.vertices.len() / VERTEX_BYTES, atlas = made.model.atlas.is_some(), "mod menu: the player's model is loaded for the title's scene");
                *guard = Some(made);
            }
            Err(err) => {
                FAILED.store(true, Ordering::Relaxed);
                tracing::warn!(%err, "mod menu: the player's model not loaded for the title's scene; drawn over the picture instead");
                return false;
            }
        }
    }
    let Some(me) = guard.as_mut() else { return false };
    me.follow_look(host);
    match me.record(host, list, up, &scene) {
        Ok(drawn) => {
            if drawn > 0 {
                *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                static FIRST: AtomicBool = AtomicBool::new(false);
                if !FIRST.swap(true, Ordering::Relaxed) {
                    tracing::info!(drawn, render = ?up.camera.render, near = up.camera.far, far = up.camera.near, jitter = ?up.camera.jitter, "mod menu: the player's model drawn in the title's scene (before its upscaling)");
                }
            }
            drawn > 0
        }
        Err(why) => {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                tracing::warn!(why, "mod menu: the player's model not drawn in the title's scene (told once); drawn over the picture instead");
            }
            false
        }
    }
}

impl InScene {
    fn record(&mut self, host: &Host, list: &HostList, up: &Upscale, scene: &larp_modmenu::scene::Scene) -> Result<usize, &'static str> {
        // SUKUNA's props asked for the first time: their files read and uploaded here (once each; none: not drawn).
        for id in scene.props.iter().map(|p| &p.0).chain(scene.puppets.iter().map(|p| &p.0)) {
            if !self.props.contains_key(id) {
                let loaded = larp_modmenu::props::path(*id).and_then(|p| Look::load(host, p.as_os_str()).map_err(|err| tracing::warn!(prop = id, %err, "mod menu: prop not loaded")).ok());
                self.props.insert(*id, loaded);
            }
        }
        let camera = up.camera;
        let (width, height) = (camera.render[0], camera.render[1]);
        if width == 0 || height == 0 {
            return Err("an empty render size");
        }
        let (colour_this, depth_this, motion_this) = (up.resources[COLOUR], up.resources[DEPTH], up.resources[MOTION]);
        for this in [colour_this, depth_this, motion_this] {
            if this.is_null() {
                return Err("the upscaling has no colour, depth or motion vectors");
            }
            // (As DLSS takes its inputs: an aliased texture's contents brought in, the use noted.)
            crate::dlss::input_resource(list, this).ok_or("a texture has no host copy")?;
        }
        // SAFETY: a plain query of a live host texture.
        let format = |this: crate::object::This| crate::resource::host_resource(this).map(|t| unsafe { t.GetDesc() }.Format);
        let (Some(colour_format), Some(depth_format), Some(motion_format)) = (format(colour_this), format(depth_this), format(motion_this)) else {
            return Err("a texture has no host copy");
        };
        let dsv_format = depth_view(depth_format).ok_or("the depth is no depth format")?;
        let formats = [target_view(colour_format), target_view(motion_format), dsv_format];
        let (pso, glow_pso) = self.pipeline(host, formats).map_err(|_| "the pipeline for these formats was not made")?;

        // The textures' layouts where the title's list stands (Vodka keeps the title's textures in enhanced-barrier
        // layouts, which the title's own barriers set; Darner had legacy states it moved itself): the colour's and the
        // motion vectors' first subresource and each plane of the depth's, and the barriers to the layouts drawn in and
        // back (`crate::barriers::drawn_into`). Found before anything is recorded: a refusal records nothing.
        let mut to = Vec::new();
        let mut back = Vec::new();
        let mut colour_layout = None;
        for (this, depth) in [(colour_this, false), (motion_this, false), (depth_this, true)] {
            let copy = crate::resource::host_copy(this).ok_or("a texture has no host copy")?;
            if copy.rest().is_some() {
                return Err("a texture of the layer's own (legacy states)");
            }
            let [mips, slices, planes] = copy.shape();
            for plane in 0..if depth { planes.max(1) } else { 1 } {
                let sub = plane * mips * slices;
                let layout = list.layout_of_now(&copy, sub).ok_or("a texture's layout is not known")?;
                if this == colour_this {
                    colour_layout = Some(layout);
                }
                match crate::barriers::drawn_into(&copy.texture, sub, layout, depth) {
                    Ok(Some([there, from])) => {
                        to.push(there);
                        back.push(from);
                    }
                    Ok(None) => {}
                    Err(found) => {
                        static TOLD: AtomicBool = AtomicBool::new(false);
                        if !TOLD.swap(true, Ordering::Relaxed) {
                            tracing::warn!(layout = found, depth, plane, "mod menu: a texture of the upscaling is in a layout not drawn into (told once)");
                        }
                        return Err("a texture of the upscaling is in a layout not drawn into");
                    }
                }
            }
        }
        let colour_layout = colour_layout.ok_or("no colour")?;
        {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                tracing::info!(colour_layout, barriers = to.len(), "mod menu: the upscaling's textures taken to the layouts drawn in (first time)");
            }
        }

        // 1. The colour's copy, for the scene's brightness (only for 8-byte colour).
        let copy = if formats[0] == DXGI_FORMAT_R16G16B16A16_FLOAT { self.copy_buffer(host, (width, height)) } else { None };
        if let Some((buffer, pitch)) = &copy {
            let texture = crate::resource::host_resource(colour_this).ok_or("no colour")?.clone();
            // (A read layout of the title's holds the copy's read, `crate::barriers::side`: no barrier then.)
            let bracket = (!crate::barriers::holds(colour_layout, crate::barriers::ACCESS_COPY_SOURCE))
                .then(|| crate::barriers::around(&texture, [0; 6], colour_layout, crate::barriers::ACCESS_COPY_SOURCE));
            if let Some([there, _]) = &bracket {
                crate::barriers::record_textures(&list.list, std::slice::from_ref(there));
            }
            // SAFETY: an open list; the colour in a layout the copy reads, our buffer in the copy-destination state.
            unsafe {
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(buffer),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: 0,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: formats[0], Width: width, Height: height, Depth: 1, RowPitch: *pitch },
                        },
                    },
                };
                let area = D3D12_BOX { left: 0, top: 0, front: 0, right: width, bottom: height, back: 1 };
                list.list.CopyTextureRegion(&dst, 0, 0, 0, &src, Some(&area));
                list.list.ResourceBarrier(&[crate::host::transition(buffer, D3D12_RESOURCE_STATES(COPY_DEST as i32), D3D12_RESOURCE_STATES(SHADER_READ as i32))]);
            }
            if let Some([_, from]) = &bracket {
                crate::barriers::record_textures(&list.list, std::slice::from_ref(from));
            }
        }

        // 2. The colour and motion vectors as render targets, the depth as depth.
        let colour = crate::resource::host_resource(colour_this).ok_or("no colour")?.clone();
        let motion = crate::resource::host_resource(motion_this).ok_or("no motion vectors")?.clone();
        let depth = crate::resource::host_resource(depth_this).ok_or("no depth")?.clone();
        // The list notes the writes (as DLSS's output's), then the barriers found above.
        for (this, state) in [(colour_this, RENDER_TARGET), (motion_this, RENDER_TARGET), (depth_this, DEPTH_WRITE)] {
            crate::list::uses(list, this, state);
        }
        crate::barriers::record_textures(&list.list, &to);

        let aspect = width as f32 / height as f32;
        // The upscaling's near and far are swapped when its depth is reversed.
        let (near, far) = if camera.depth_inverted() { (camera.far, camera.near) } else { (camera.near, camera.far) };
        let clip = larp_modmenu::scene::clip_matrix_range(scene, aspect, near, far);
        let (prev_camera, prev_clip, prev_skeletons, prev_turned) = match &self.previous {
            Some((c, m, s, t)) => (*c, *m, s.clone(), t.clone()),
            None => (scene.camera, clip, scene.skeletons.clone(), scene.turned.clone()),
        };
        let jitter = [2.0 * camera.jitter[0] / width as f32, -2.0 * camera.jitter[1] / height as f32];
        let atlas = self.model.atlas.as_ref();
        let look = [
            light_scale(),
            atlas.map_or(1.0, |a| a.size()),
            atlas.map_or(1.0, |a| a.across()),
            shaded(&self.model),
        ];
        let copied = copy.as_ref().map_or([0.0; 4], |(_, pitch)| [*pitch as f32, width as f32, height as f32, 1.0]);
        self.turn = (self.turn + 1) % SLOTS;
        let shared = Shared { clip, prev_clip, jitter: [jitter[0], jitter[1], width as f32, height as f32], copied };
        // Where the next draw's constants go.
        let mut free = self.turn * SLOT_BYTES;
        let (mut drawn, mut morphs_drawn) = (0, 0);
        {
            // SAFETY: an open list; the textures in the layouts drawn in; constants written in a slot not read by a list in
            // the air (SLOTS upscalings apart).
            unsafe {
                let l = &list.list;
                let rtvs = [host.rtv(0, Some(&colour), None), host.rtv(1, Some(&motion), None)];
                let dsv_desc = D3D12_DEPTH_STENCIL_VIEW_DESC { Format: dsv_format, ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D, ..Default::default() };
                let dsv = host.dsv(&depth, Some(&dsv_desc));
                l.OMSetRenderTargets(2, Some(rtvs.as_ptr()), false, Some(&dsv));
                l.RSSetViewports(&[D3D12_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]);
                l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }]);
                // Before all that is bound below: the models that play their own motion bind their own.
                if !scene.morphs.is_empty() {
                    let frame = crate::cards::Frame {
                        clip,
                        camera: scene.camera,
                        jitter,
                        size: [width, height],
                        light: light_scale(),
                        copy: copy.as_ref().map(|(b, pitch)| (b, *pitch)),
                        depth: None,
                        formats,
                    };
                    let before = crate::morphs::Before { camera: prev_camera, clip: prev_clip, morphs: &self.previous_morphs };
                    let drawn = match &mut self.morphs {
                        Some(m) => m.record(host, l, &frame, &before, &scene.morphs),
                        // (Drawn from the next picture.)
                        none => crate::morphs::Morphs::new(host).map(|m| {
                            *none = m;
                            0
                        }),
                    };
                    morphs_drawn = drawn.unwrap_or_else(|err| {
                        static TOLD: AtomicBool = AtomicBool::new(false);
                        if !TOLD.swap(true, Ordering::Relaxed) {
                            tracing::warn!(%err, "mod menu: the moving models are not drawn");
                        }
                        0
                    });
                }
                l.SetGraphicsRootSignature(&self.root);
                l.SetPipelineState(&pso);
                l.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                l.IASetVertexBuffers(0, Some(&views(&self.vertices, &self.fire, self.model.vertices.len())));
                l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW {
                    BufferLocation: self.indices.GetGPUVirtualAddress(),
                    SizeInBytes: (self.model.indices.len() * 4) as u32,
                    Format: DXGI_FORMAT_R32_UINT,
                }));
                l.SetGraphicsRootShaderResourceView(1, self.atlas.GetGPUVirtualAddress());
                // Without a copy, the atlas stands in (the shader reads no scene then).
                l.SetGraphicsRootShaderResourceView(2, copy.as_ref().map_or(self.atlas.GetGPUVirtualAddress(), |(b, _)| b.GetGPUVirtualAddress()));
                // The characters: the title's skeletons with the look chosen, then the puppets (Mahoraga), each with its own
                // model (its buffers bound in the look's place).
                let mut actors = Vec::new();
                for (k, s) in scene.skeletons.iter().take(MOST_GUARDS).enumerate() {
                    let turned = scene.turned.get(k).and_then(|t| t.as_ref());
                    let before = prev_skeletons.get(k).map_or((s, turned), |b| (b, prev_turned.get(k).and_then(|t| t.as_ref())));
                    actors.push((None, (s, turned), before));
                }
                for (k, (id, s)) in scene.puppets.iter().enumerate().take(larp_modmenu::scene::PUPPETS) {
                    if let Some(Some(own)) = self.props.get(id) {
                        let turned = scene.puppets_turned.get(k).and_then(|t| t.as_ref());
                    let before = self.prev_puppets.get(k).filter(|p| p.0 == *id).map_or((s, turned), |p| (&p.1, self.prev_puppets_turned.get(k).and_then(|t| t.as_ref())));
                    actors.push((Some(own), (s, turned), before));
                    }
                }
                for (who, (own, skeleton, before_skeleton)) in actors.into_iter().enumerate() {
                    let (model, bind) = own.map_or((&self.model, &self.bind), |o: &Look| (&o.model, &o.bind));
                    let look_of = match own {
                        Some(o) => {
                            l.IASetVertexBuffers(0, Some(&views(&o.vertices, &o.fire, o.model.vertices.len())));
                            l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: o.indices.GetGPUVirtualAddress(), SizeInBytes: (o.model.indices.len() * 4) as u32, Format: DXGI_FORMAT_R32_UINT }));
                            l.SetGraphicsRootShaderResourceView(1, o.atlas.GetGPUVirtualAddress());
                            let a = o.model.atlas.as_ref();
                            [look[0], a.map_or(1.0, |a| a.size()), a.map_or(1.0, |a| a.across()), shaded(&o.model)]
                        }
                        None => look,
                    };
                    let Some(rows) = actor_rows(
                        model,
                        bind,
                        Posed { joints: skeleton.0, turned: skeleton.1, camera: scene.camera },
                        Posed { joints: before_skeleton.0, turned: before_skeleton.1, camera: prev_camera },
                    ) else {
                        continue;
                    };
                    if let Some(source) = rows.source {
                        larp_modmenu::nodes::tell(if own.is_some() { 1 } else { who }, source);
                    }
                    let mut c = shared.character(look_of, model, bind, &rows);
                    with_frame(&mut c, scene.frame);
                    let at = free;
                    free += MODEL_STRIDE;
                    std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                    l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                    // A cel shaded model twice: itself and its outline.
                    let copies = if model.own.is_some() { 2 } else { 1 };
                    for (first, count) in model.parts(skeleton.1.map(|t| t.face).unwrap_or_default()) {
                        l.DrawIndexedInstanced(count, copies, first, 0, 0);
                    }
                    drawn += 1;
                }
                // SUKUNA's rigid models (11/12): each drawn by the model's pipeline with its own buffers, every vertex on segment 0,
                // whose rows are the prop's matrix about the camera.
                for (id, m) in scene.props.iter().take(MOST_PROPS) {
                    let Some(Some(prop)) = self.props.get(id) else { continue };
                    let atlas = prop.model.atlas.as_ref();
                    let look = [light_scale(), atlas.map_or(1.0, |a| a.size()), atlas.map_or(1.0, |a| a.across()), if atlas.is_some() { 1.0 } else { 0.0 }];
                    l.IASetVertexBuffers(0, Some(&views(&prop.vertices, &prop.fire, prop.model.vertices.len())));
                    l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: prop.indices.GetGPUVirtualAddress(), SizeInBytes: (prop.model.indices.len() * 4) as u32, Format: DXGI_FORMAT_R32_UINT }));
                    l.SetGraphicsRootShaderResourceView(1, prop.atlas.GetGPUVirtualAddress());
                    let c = shared.prop(look, m, scene.camera, prev_camera);
                    let at = free;
                    free += MODEL_STRIDE;
                    std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                    l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                    l.DrawIndexedInstanced(prop.model.indices.len() as u32, 1, 0, 0, 0);
                    drawn += 1;
                }
                // GOJO SATORU's glowing spheres: segment 0 scaled by the radius and put at the centre (camera-relative),
                // their colour in bone row 3; the previous rows from the previous upscaling's sphere of the same rank.
                if !scene.orbs.is_empty() {
                    let glow = glow_scale();
                    l.SetPipelineState(&glow_pso);
                    l.IASetVertexBuffers(0, Some(&views(&self.orb.0, &self.orb_fire, self.orb.2 as usize)));
                    l.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW { BufferLocation: self.orb.1.GetGPUVirtualAddress(), SizeInBytes: self.orb.3 * 4, Format: DXGI_FORMAT_R32_UINT }));
                if let Some(sprites) = &self.sprites {
                    l.SetGraphicsRootShaderResourceView(1, sprites.GetGPUVirtualAddress());
                }
                    for (k, o) in scene.orbs.iter().take(MOST_ORBS).enumerate() {
                        // Here nothing says how deep the title's picture is: time stopped is a cold wash over all of it.
                        let wash = [scene.camera[0], scene.camera[1], scene.camera[2], 0.6, 0.02, 0.035, 0.16, 0.5 * o[7], larp_modmenu::scene::ORB_FLASH, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
                        let o = if o[8] == larp_modmenu::scene::ORB_STOP { &wash } else { o };
                        if !o.iter().all(|f| f.is_finite()) || o[3] <= 0.0 || (o[8] == larp_modmenu::scene::ORB_SPRITE && self.sprites.is_none()) {
                            continue;
                        }
                        let before = self.previous_orbs.get(k).filter(|_| self.previous.is_some()).unwrap_or(o);
                        let c = shared.glow(look, &orb_rows(o, scene.camera, glow), &orb_rows(before, prev_camera, glow));
                        let at = free;
                        free += GLOW_STRIDE;
                        std::ptr::copy_nonoverlapping(c.as_ptr(), self.constants.1.add(at).cast(), c.len());
                        l.SetGraphicsRootConstantBufferView(0, self.constants.0.GetGPUVirtualAddress() + at as u64);
                        l.DrawIndexedInstanced(self.orb.3, 1, 0, 0, 0);
                        drawn += 1;
                    }
                }
                if !scene.cards.is_empty() {
                    if self.cards.is_none() {
                        self.cards = crate::cards::Cards::new(host).unwrap_or_else(|err| {
                            static TOLD: AtomicBool = AtomicBool::new(false);
                            if !TOLD.swap(true, Ordering::Relaxed) {
                                tracing::warn!(%err, "mod menu: the layered effects are not drawn");
                            }
                            None
                        });
                    }
                    if let Some(cards) = &mut self.cards {
                        let frame = crate::cards::Frame {
                            clip,
                            camera: scene.camera,
                            jitter,
                            size: [width, height],
                            light: light_scale(),
                            copy: copy.as_ref().map(|(b, pitch)| (b, *pitch)),
                            depth: None,
                            formats,
                        };
                        drawn += cards.record(host, l, &frame, &scene.cards).map_err(|_| "the layered effects' pipeline was not made")?;
                    }
                }
            }
        }
        // The textures back in the title's layouts.
        crate::barriers::record_textures(&list.list, &back);
        // The copy back in the copy-destination state for the next upscaling.
        if let Some((buffer, _)) = &copy {
            // SAFETY: an open list and our buffer, in the state the barrier above left it in.
            unsafe {
                list.list.ResourceBarrier(&[crate::host::transition(buffer, D3D12_RESOURCE_STATES(SHADER_READ as i32), D3D12_RESOURCE_STATES(COPY_DEST as i32))]);
            }
        }
        for this in [colour_this, motion_this, depth_this] {
            crate::texture::host_written(this);
        }
        self.previous = Some((scene.camera, clip, scene.skeletons.clone(), scene.turned.clone()));
        (self.prev_puppets, self.prev_puppets_turned) = (scene.puppets.clone(), scene.puppets_turned.clone());
        self.previous_orbs.clone_from(&scene.orbs);
        self.previous_morphs.clone_from(&scene.morphs);
        Ok(drawn + morphs_drawn)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_in_scene_shaders_compile() {
        let (vs, ps) = super::compile_both().expect("the in-scene shaders");
        assert!(vs.len() > 64 && ps.len() > 64);
    }

    #[test]
    fn a_model_that_is_not_there_is_an_error_not_a_panic() {
        assert!(super::parse(std::ffi::OsStr::new("Z:/not/there.vmdl")).is_err());
    }

    #[test]
    fn an_orb_is_its_radius_at_its_centre_and_a_ring_is_flat_along_its_axis() {
        let mut o = [0f32; larp_modmenu::scene::ORB_FLOATS];
        o[..8].copy_from_slice(&[10.0, 20.0, 3.0, 2.0, 1.0, 0.5, 0.25, 1.0]);
        o[8] = larp_modmenu::scene::ORB_RING;
        o[9] = 1.5;
        let reach = 2.0 * super::halo(o[8]);
        let r = super::orb_rows(&o, [10.0, 19.0, 0.0], 2.0);
        let apply = |p: [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| r[k * 4] * p[0] + r[k * 4 + 1] * p[1] + r[k * 4 + 2] * p[2] + r[k * 4 + 3]) };
        assert_eq!(apply([0.0; 3]), [0.0, 1.0, 3.0]);
        let top = apply([0.0, 0.0, 1.0]);
        assert!((top[2] - (3.0 + reach)).abs() < 1e-5, "round: radius times halo up the default axis");
        assert_eq!(&r[12..20], &[1.0, 0.5, 0.25, 2.0, 3.0, 1.5, 2.0, 0.0], "colour, strength x glow, look, seconds, radius");
        // A ring a tenth as thick, its axis along +y: flat in y, full reach in x and z.
        o[10] = 0.1;
        o[12..15].copy_from_slice(&[0.0, 1.0, 0.0]);
        let r = super::orb_rows(&o, [0.0; 3], 1.0);
        let extent = |k: usize| (r[k * 4].powi(2) + r[k * 4 + 1].powi(2) + r[k * 4 + 2].powi(2)).sqrt();
        assert!((extent(1) - reach * 0.1).abs() < 1e-5 && (extent(0) - reach).abs() < 1e-5 && (extent(2) - reach).abs() < 1e-5);
        // A red glow's shell reaches further than a blue one's (its rays).
        assert!(super::halo(larp_modmenu::scene::ORB_RED) > super::halo(larp_modmenu::scene::ORB_BLUE));
    }

    #[test]
    fn the_lines_and_the_barrier_get_their_own_value_and_size() {
        use larp_modmenu::scene::{ORB_BARRIER, ORB_LINES};
        let mut o = [0f32; larp_modmenu::scene::ORB_FLOATS];
        o[..8].copy_from_slice(&[0.0, 0.0, 0.0, 1.25, 0.7, 0.8, 1.0, 1.0]);
        o[8] = ORB_BARRIER;
        o[11] = 0.6;
        let r = super::orb_rows(&o, [0.0; 3], 1.0);
        assert_eq!(r[19], 0.6, "how fresh the blow is, in bones[4].w");
        // The lines' sphere is its radius (round the camera), the barrier's a little more (its rim's glow).
        assert_eq!(super::halo(ORB_LINES), 1.0);
        assert!(super::halo(ORB_BARRIER) > 1.0 && super::halo(ORB_BARRIER) < 1.3);
        // The Black Flash's bolts stop at its radius (the shader discards past it).
        assert_eq!(super::halo(larp_modmenu::scene::ORB_BOLTS), 1.0);
        assert!(super::halo(larp_modmenu::scene::ORB_ARC) > 1.4, "an arc's shell holds its bends and its branch");
    }

    #[test]
    fn the_glowing_sphere_is_a_closed_unit_ball_on_its_tile() {
        let (v, i) = super::sphere(16, 24);
        assert_eq!(v.len() % super::VERTEX_BYTES, 0);
        let n = v.len() / super::VERTEX_BYTES;
        assert_eq!(n, 17 * 25);
        assert!(i.iter().all(|&k| (k as usize) < n) && i.len() == 16 * 24 * 6);
        for vert in v.chunks(super::VERTEX_BYTES) {
            let f = |o: usize| f32::from_le_bytes(vert[o..o + 4].try_into().unwrap());
            let r = (f(0) * f(0) + f(4) * f(4) + f(8) * f(8)).sqrt();
            assert!((r - 1.0).abs() < 1e-5, "on the unit sphere");
            assert_eq!((vert[28], vert[29], vert[30], vert[40]), (0, 0, 255, super::GLOW_TILE), "segment 0 whole, glowing");
        }
    }

    #[test]
    fn depth_textures_get_their_depth_view() {
        use windows::Win32::Graphics::Dxgi::Common::*;
        assert_eq!(super::depth_view(DXGI_FORMAT_R32G8X24_TYPELESS), Some(DXGI_FORMAT_D32_FLOAT_S8X24_UINT));
        assert_eq!(super::depth_view(DXGI_FORMAT_R16G16B16A16_FLOAT), None);
        assert_eq!(super::target_view(DXGI_FORMAT_R16G16_TYPELESS), DXGI_FORMAT_R16G16_FLOAT);
    }

    #[test]
    fn a_glows_constants_are_read_where_they_are_written() {
        use crate::skinned::{GLOW_STRIDE, HEAD, MAX_SEGMENTS, MODEL_STRIDE, SEGMENT, Shared};
        let shared = Shared { clip: [[0.0; 4]; 4], prev_clip: [[0.0; 4]; 4], jitter: [0.0; 4], copied: [0.0; 4] };
        let (now, before): ([f32; 20], [f32; 20]) = (std::array::from_fn(|i| i as f32), std::array::from_fn(|i| 100.0 + i as f32));
        let c = shared.glow([0.0; 4], &now, &before);
        // `ROW(i)` in the shader; `place_before` reads three further on.
        for i in 0..5 {
            let at = HEAD + (i / 3 * 8 + i % 3) * 4;
            assert_eq!(c[at..at + 4], now[i * 4..i * 4 + 4], "row {i}");
            assert_eq!(c[at + 12..at + 16], before[i * 4..i * 4 + 4], "row {i} of the picture before");
        }
        assert!(c.len() * 4 <= GLOW_STRIDE && GLOW_STRIDE == 512);
        assert!(MODEL_STRIDE >= (HEAD + MAX_SEGMENTS * SEGMENT) * 4 && MODEL_STRIDE <= 65536);
        assert!(super::SOURCE.contains(&format!("float4 segments[{}];", MAX_SEGMENTS * SEGMENT / 4)));
    }
}
