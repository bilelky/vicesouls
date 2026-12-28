//! The in-scene shader of the patched-emulator mod (`larp-gpu/src/inscene.rs`, its `SOURCE`), taken from the Vodka
//! worktree at build time so that there is one shader, and changed for the plugin: the game's depth is read (t2) and
//! tested in the pixel shader, as the plugin cannot know the depth texture's layout to write it (docs/UNIVERSAL.md).

use std::path::Path;

/// A character who lies, rolls or gets up goes a little under the ground (28/12/2026: 341 of 4,566 clips by more than 5 cm),
/// and the ground cut that much of him away. What is hidden by a surface that lies flat, no more than 20 cm above it, and is
/// low on him (45 cm over his lowest joint, in the first segment's last spare float; 0: no character) is drawn all the same.
/// Walls, cars and whoever stands before him hide him as ever.
const JUST_UNDER: &str = r#"
float3 surface(float2 px) {
    px = clamp(px, 0.5, jitter.zw - 0.5);
    float2 at = (px / jitter.zw * 2 - 1) * float2(1, -1) - jitter.xy;
    float3 right = clip[0].xyz, up = clip[1].xyz, ahead = clip[3].xyz;
    float deep = clip[2].w / max(title_depth.Load(int3(px, 0)) - dot(clip[2].xyz, ahead), 1e-9);
    return (ahead + right / dot(right, right) * at.x + up / dot(up, up) * at.y) * deep;
}
float3 nearer(float3 s, float3 a, float3 b) { a -= s; b = s - b; return dot(a, a) < dot(b, b) ? a : b; }
bool just_under(V v) {
    float low = segments[7].w;
    if (low == 0 || v.tile.x == 254 || v.rel.z > low + 0.45) return false;
    float3 s = surface(v.at.xy);
    float over = s.z - v.rel.z;
    if (over < 0 || over > 0.20) return false;
    float3 x = nearer(s, surface(v.at.xy + float2(2, 0)), surface(v.at.xy - float2(2, 0)));
    float3 y = nearer(s, surface(v.at.xy + float2(0, 2)), surface(v.at.xy - float2(0, 2)));
    return abs(normalize(cross(x, y)).z) > 0.75;
}
"#;

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vodka/crates/larp-gpu/src/inscene.rs");
    println!("cargo:rerun-if-changed={}", src.display());
    // Git may check it out with either end of line.
    let text = std::fs::read_to_string(&src).unwrap_or_else(|e| panic!("{}: {e}", src.display())).replace("\r\n", "\n");
    let start = text.find("const SOURCE: &str = r#\"").expect("inscene.rs has no SOURCE") + "const SOURCE: &str = r#\"".len();
    let end = start + text[start..].find("\"#;").expect("SOURCE has no end");
    let mut hlsl = text[start..end].to_owned();
    let mut patch = |from: &str, to: &str| {
        assert_eq!(hlsl.matches(from).count(), 1, "inscene.rs's shader changed: `{from}` is not there once");
        hlsl = hlsl.replace(from, to);
    };
    patch("CBV(b0), SRV(t0), SRV(t1)\"", "CBV(b0), SRV(t0), SRV(t1), DescriptorTable(SRV(t2))\"");
    patch(
        "ByteAddressBuffer scene : register(t1);",
        "ByteAddressBuffer scene : register(t1);\n// vicesouls: the game's depth (reversed), read: nearer is larger.\nTexture2D<float> title_depth : register(t2);",
    );
    // (Not what time stopped is seen through: that covers all that is there. Nor a ball of light, which fades into the ground.)
    patch("O ps(V v) {\n", "O ps(V v) {\n    if (v.at.z < title_depth.Load(int3(v.at.xy, 0)) && !(v.tile.x == 254 && (ROW(4).x > 12.5 || (ROW(4).x > 11.5 && ROW(4).y > 1.5))) && !just_under(v)) discard;\n");
    patch("float seen_depth(float2 at) { return 0; }", &format!("float seen_depth(float2 at) {{ return title_depth.Load(int3(at, 0)); }}\n{JUST_UNDER}"));
    patch(
        "float before_it(float2 at, float t, float deep) { return 1; }",
        "float before_it(float2 at, float t, float deep) { return smoothstep(0, 1, saturate((length(surface(at)) - t + deep) / (2 * deep))); }",
    );
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("inscene.hlsl");
    std::fs::write(out, hlsl).unwrap();
}
