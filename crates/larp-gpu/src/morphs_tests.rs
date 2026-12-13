//! The moving models drawn off the game (apart from `morphs.rs`, which the plugin shares).
use crate::morphs::*;
use crate::host::Host;
use larp_modmenu::morphs::{GROUPS, Morph};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;
use crate::cards::Frame;

#[test]
fn the_morphs_shaders_compile_both_ways() {
    for reads in [false, true] {
        for (entry, target) in [(s!("vs"), s!("vs_5_1")), (s!("ps"), s!("ps_5_1"))] {
            let code = compile(entry, target, reads).expect("the morphs' shader");
            assert!(code.len() > 64);
        }
    }
}

const SIZE: [u32; 2] = [1280, 720];

fn made(host: &Host, heap: D3D12_HEAP_TYPE, desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let mut made = None;
    let heap = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
    // SAFETY: a plain creation.
    unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut made).unwrap() };
    made.unwrap()
}

fn texture(host: &Host, format: DXGI_FORMAT, depth: bool) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(SIZE[0]),
        Height: SIZE[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: if depth { D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL } else { D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET },
        ..Default::default()
    };
    made(host, D3D12_HEAP_TYPE_DEFAULT, &desc, if depth { D3D12_RESOURCE_STATE_DEPTH_WRITE } else { D3D12_RESOURCE_STATE_RENDER_TARGET })
}

fn half(bits: u16) -> f32 {
    let (sign, exp, man) = (bits >> 15, i32::from(bits >> 10 & 0x1F), f32::from(bits & 0x3FF));
    let v = if exp == 0 { man / 1024.0 * 2f32.powi(-14) } else { (1.0 + man / 1024.0) * 2f32.powi(exp - 15) };
    if sign == 1 { -v } else { v }
}

/// The player's dragon drawn by the card, off the game: a line of the file `LARP_MORPH_SHOTS` a picture, `<name> <which>
/// <step> <seconds> <strength> <eye x y z> <ahead x y z> <up x y z> <half width, half height at a metre>`, in the scene's
/// axes; `LARP_MORPH_OUT` the folder of the raw pictures (1280 x 720, RGB). The motion written is checked against the
/// points' own.
#[test]
#[ignore = "needs a card, the player's files (LARP_MOD_MORPHS), LARP_MORPH_SHOTS and LARP_MORPH_OUT"]
fn the_dragon_is_drawn() {
    let out = std::path::PathBuf::from(std::env::var_os("LARP_MORPH_OUT").expect("LARP_MORPH_OUT"));
    let shots = std::fs::read_to_string(std::env::var_os("LARP_MORPH_SHOTS").expect("LARP_MORPH_SHOTS")).unwrap();
    prepare(false);
    let host = crate::host::host().expect("a card");
    let mut morphs = Morphs::new(host).unwrap().expect("the player's files");
    let [w, h] = SIZE;
    let formats = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16_FLOAT, DXGI_FORMAT_D32_FLOAT];
    let (colour, motion, depth) = (texture(host, formats[0], false), texture(host, formats[1], false), texture(host, formats[2], true));
    let pitches = [8, 4, 4].map(|bytes| (w * bytes).next_multiple_of(256));
    let back = pitches.map(|p| made(host, D3D12_HEAP_TYPE_READBACK, &buffer_of(u64::from(p * h)), D3D12_RESOURCE_STATE_COPY_DEST));
    // SAFETY (the whole test): plain creations, one list recorded, sent and waited for at a time.
    let (queue, alloc, fence): (ID3D12CommandQueue, ID3D12CommandAllocator, ID3D12Fence) = unsafe {
        (
            host.device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap(),
            host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap(),
            host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
        )
    };
    let l: ID3D12GraphicsCommandList = unsafe { host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap() };
    unsafe { l.Close().unwrap() };
    for (number, line) in shots.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let f: Vec<f32> = words[1..].iter().map(|v| v.parse().unwrap()).collect();
        let m = Morph { which: f[0] as u32, step: f[1] as u32, time_s: f[2], rows: larp_modmenu::morphs::upright([0.0; 3], (0.0, 1.0)), strength: f[3] };
        let before = Morph { time_s: (m.time_s - 1.0 / 60.0).max(0.0), ..m };
        let (eye, ahead, up) = ([f[4], f[5], f[6]], [f[7], f[8], f[9]], [f[10], f[11], f[12]]);
        let right = [ahead[1] * up[2] - ahead[2] * up[1], ahead[2] * up[0] - ahead[0] * up[2], ahead[0] * up[1] - ahead[1] * up[0]];
        let axes = [right.map(|v| v / f[13]), up.map(|v| v / f[14]), [0.0; 3], ahead];
        let clip: [[f32; 4]; 4] = std::array::from_fn(|i| [axes[i][0], axes[i][1], axes[i][2], if i == 2 { 0.15 } else { 0.0 }]);
        unsafe {
            alloc.Reset().unwrap();
            l.Reset(&alloc, None).unwrap();
            let rtvs = [host.rtv(0, Some(&colour), None), host.rtv(1, Some(&motion), None)];
            let dsv = host.dsv(&depth, None);
            l.ClearRenderTargetView(rtvs[0], &[0.02, 0.025, 0.04, 1.0], None);
            l.ClearRenderTargetView(rtvs[1], &[0.0; 4], None);
            l.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0.0, 0, None);
            l.OMSetRenderTargets(2, Some(rtvs.as_ptr()), false, Some(&dsv));
            l.RSSetViewports(&[D3D12_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]);
            l.RSSetScissorRects(&[windows::Win32::Foundation::RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }]);
            // (Without a copy the scene's brightness is 0.25: white comes out at 1.)
            let frame = Frame { clip, camera: eye, jitter: [0.0; 2], size: SIZE, light: 4.0 / GAIN, copy: None, depth: None, formats };
            let begun = std::time::Instant::now();
            let drawn = morphs.record(host, &l, &frame, &Before { camera: eye, clip, morphs: &[before] }, &[m]).unwrap();
            println!("{line}: {drawn} drawn, {:.2} ms to record", begun.elapsed().as_secs_f32() * 1000.0);
            let of = [(&colour, D3D12_RESOURCE_STATE_RENDER_TARGET), (&motion, D3D12_RESOURCE_STATE_RENDER_TARGET), (&depth, D3D12_RESOURCE_STATE_DEPTH_WRITE)];
            l.ResourceBarrier(&of.map(|(r, state)| crate::host::transition(r, state, D3D12_RESOURCE_STATE_COPY_SOURCE)));
            for (k, (texture, _)) in of.into_iter().enumerate() {
                let src = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(texture),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let footprint = D3D12_SUBRESOURCE_FOOTPRINT { Format: if k == 2 { DXGI_FORMAT_R32_FLOAT } else { formats[k] }, Width: w, Height: h, Depth: 1, RowPitch: pitches[k] };
                let dst = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&back[k]),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: footprint } },
                };
                l.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            }
            l.ResourceBarrier(&of.map(|(r, state)| crate::host::transition(r, D3D12_RESOURCE_STATE_COPY_SOURCE, state)));
            l.Close().unwrap();
            queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(&l).unwrap())]);
            let value = number as u64 + 1;
            queue.Signal(&fence, value).unwrap();
            // (No event: waits here.)
            fence.SetEventOnCompletion(value, windows::Win32::Foundation::HANDLE::default()).unwrap();
        }
        let read = |k: usize| -> Vec<u16> {
            let mut p = std::ptr::null_mut();
            unsafe {
                back[k].Map(0, None, Some(&mut p)).unwrap();
                let v = std::slice::from_raw_parts(p.cast::<u16>(), (pitches[k] * h / 2) as usize).to_vec();
                back[k].Unmap(0, None);
                v
            }
        };
        let (c, v, z) = (read(0), read(1), read(2));
        let rgb: Vec<u8> = (0..h as usize)
            .flat_map(|y| (0..w as usize * 4).filter(|x| x % 4 != 3).map(move |x| y * pitches[0] as usize / 2 + x))
            .map(|i| (half(c[i]).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8)
            .collect();
        std::fs::write(out.join(format!("{}.rgb", words[0])), rgb).unwrap();

        // Each point's own motion against what is written where it stands, if it is what is seen there.
        let model = larp_modmenu::morphs::model(m.which).unwrap();
        let now = model.pose(m.step, m.time_s).unwrap();
        let was = model.before((before.step, before.time_s), (m.step, m.time_s), &now);
        let place = |p: &larp_modmenu::morphs::Pose, q: &[u8]| -> Option<[f32; 3]> {
            let at: [f32; 4] = std::array::from_fn(|i| if i < 3 { f32::from_le_bytes(q[i * 4..i * 4 + 4].try_into().unwrap()) } else { 1.0 });
            let k = f32::from(u16::from_le_bytes([q[20], q[21]])) / 65535.0;
            let one = |b: u8, i: usize| (0..4).map(|j| p.bones[usize::from(b)][i][j] * at[j]).sum::<f32>();
            let r: [f32; 3] = std::array::from_fn(|i| one(q[18], i) * k + one(q[19], i) * (1.0 - k) - eye[i]);
            let d = |a: usize| (0..3).map(|i| clip[a][i] * r[i]).sum::<f32>();
            (d(3) > 0.2).then(|| [(0.5 + 0.5 * d(0) / d(3)) * w as f32, (0.5 - 0.5 * d(1) / d(3)) * h as f32, 0.15 / d(3)])
        };
        let (mut off, mut far) = (Vec::new(), 0f32);
        for (first, count) in (0..GROUPS).filter(|g| now.groups >> g & 1 == 1).map(|g| model.groups[g]) {
            for i in &model.indices[first as usize..(first + count) as usize] {
                let q = &model.vertices[*i as usize * 32..][..32];
                let (Some(a), Some(b)) = (place(&now, q), place(&was, q)) else { continue };
                if a[0] >= 0.0 && a[1] >= 0.0 && a[0] < w as f32 && a[1] < h as f32 {
                    let i = a[1] as usize * pitches[1] as usize / 2 + a[0] as usize * 2;
                    let there = f32::from_bits(u32::from(z[i]) | u32::from(z[i + 1]) << 16);
                    if (there - a[2]).abs() > a[2] * 0.005 {
                        continue;
                    }
                    let d = [half(v[i]) - (b[0] - a[0]), half(v[i + 1]) - (b[1] - a[1])];
                    off.push((d[0] * d[0] + d[1] * d[1]).sqrt());
                    far = far.max(((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt());
                }
            }
        }
        off.sort_by(f32::total_cmp);
        if !off.is_empty() {
            println!("  motion: {} points seen, {far:.0} px at most; written within {:.2} px for half, {:.2} px for nine in ten", off.len(), off[off.len() / 2], off[off.len() * 9 / 10]);
        }
    }
}
