//! The in-scene shader of the patched-emulator mod (`larp-gpu/src/inscene.rs`, its `SOURCE`), taken from the Vodka
//! worktree at build time so that there is one shader, and changed for the plugin: the game's depth is read (t2) and
//! tested in the pixel shader, as the plugin cannot know the depth texture's layout to write it (docs/UNIVERSAL.md).

use std::path::Path;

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
    // (Not what time stopped is seen through: that covers all that is there.)
    patch("O ps(V v) {\n", "O ps(V v) {\n    if (v.at.z < title_depth.Load(int3(v.at.xy, 0)) && !(v.tile.x == 254 && ROW(4).x > 12.5)) discard;\n");
    patch("float seen_depth(float2 at) { return 0; }", "float seen_depth(float2 at) { return title_depth.Load(int3(at, 0)); }");
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("inscene.hlsl");
    std::fs::write(out, hlsl).unwrap();
}
