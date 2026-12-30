// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Golden images of the software renderer and the comparison of the wgpu renderer against it.

use crate::common;

use common::{all_scenes, check_golden};
use swiftly_render::{GpuContext, SoftwareRenderer, WgpuRenderer};

#[test]
fn software_matches_the_golden_pngs() {
    for scene in all_scenes() {
        let img = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
        check_golden(scene.name, &img);
    }
}

#[test]
fn goldens_have_the_expected_content() {
    let poster = common::poster();
    assert_eq!(poster.list.pixel_size(), (140, 198));
    let img = SoftwareRenderer::render(&poster.list, poster.clear, &poster.sources());
    assert_eq!(img.pixel(12, 12)[3], 255);
    assert_ne!(
        img.pixel(12 + 58, 12 + 87),
        img.pixel(0, 0),
        "the tile shows the picture"
    );
    assert_eq!(
        img.pixel(12, 12),
        img.pixel(0, 0),
        "the rounded corner is cut away (background shows)"
    );
}

/// A plane that lies flat is the picture itself, wherever the list is moved to, and one that reaches behind the eye is left out.
#[test]
fn a_flat_plane_is_the_picture_itself() {
    let mut scene = common::poster();
    let uv = scene.list.quads()[0].uv;
    let clear = scene.clear;
    let draw = |scene: &common::Scene, list: &swiftly_render::DrawList| {
        SoftwareRenderer::render(list, clear, &scene.sources())
    };
    let empty = swiftly_render::DrawList::new(140.0, 198.0, 1.0);
    let (mut picture, mut plane, mut behind) = (empty.clone(), empty.clone(), empty);
    let white = swiftly_render::Color::WHITE;
    picture.image(
        swiftly_render::Rect::new(12.0, 12.0, 116.0, 174.0),
        uv,
        white,
        0.0,
    );
    plane.plane(
        uv,
        [[116.0, 0.0, 12.0], [0.0, 174.0, 12.0], [0.0, 0.0, 1.0]],
        white,
        None,
    );
    behind.plane(
        uv,
        [[116.0, 0.0, 12.0], [0.0, 174.0, 12.0], [-1.2, 0.0, 1.0]],
        white,
        None,
    );
    assert!(behind.quads().is_empty());
    let (max, _) = draw(&scene, &picture).diff(&draw(&scene, &plane));
    assert!(max <= 1, "{max} levels apart");
    scene.list = plane;
    for q in [&mut picture, &mut scene.list] {
        for q in q.quads_mut() {
            q.rect.x -= 7.0;
            q.rect.y += 5.0;
        }
    }
    let (max, _) = draw(&scene, &picture).diff(&draw(&scene, &scene.list));
    assert!(max <= 1, "moved with its list: {max} levels apart");
}

/// Skips (with a note) when the machine has no GPU adapter.
fn gpu() -> Option<GpuContext> {
    match GpuContext::headless() {
        Ok(ctx) => {
            let info = ctx.adapter_info();
            println!(
                "GPU: {} ({:?}, {:?})",
                info.name, info.backend, info.device_type
            );
            Some(ctx)
        }
        Err(e) => {
            swiftly_test_support::skip!(None; format!("no GPU adapter ({e}); software renderer only"));
        }
    }
}

#[test]
fn wgpu_matches_software_on_the_fixture_scenes() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Rgba8Unorm).unwrap();
    for scene in all_scenes() {
        let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
        let gpu = renderer
            .render_to_image(&scene.list, scene.clear, &scene.sources())
            .unwrap();
        let (max, share) = soft.diff(&gpu);
        println!(
            "{:<18} max diff {max:>2} levels, {:.3} % of pixels differ",
            scene.name,
            share * 100.0
        );
        assert!(
            max <= 4,
            "{}: wgpu differs from software by {max} levels",
            scene.name
        );
    }
}

#[test]
fn wgpu_matches_software_at_fractional_scale_and_bgra() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Bgra8Unorm).unwrap();
    let mut scene = common::card_shadow();
    scene.list = scene.list.with_scale(1.5);
    let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
    let gpu = renderer
        .render_to_image(&scene.list, scene.clear, &scene.sources())
        .unwrap();
    let (max, share) = soft.diff(&gpu);
    println!(
        "card_shadow @1.5x BGRA: max diff {max}, {:.3} % differ",
        share * 100.0
    );
    assert!(max <= 4);
}

#[test]
fn wgpu_blur_matches_software() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Bgra8Unorm).unwrap();
    let mut scene = common::card_shadow();
    let (w, h) = (scene.list.width(), scene.list.height());
    scene.list.backdrop_blur(
        swiftly_render::Rect::new(w * 0.2, h * 0.2, w * 0.6, h * 0.6),
        14.0,
        swiftly_render::Color::new(0.1, 0.1, 0.1, 0.4),
        12.0,
    );
    let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
    let gpu = renderer
        .render_to_image(&scene.list, scene.clear, &scene.sources())
        .unwrap();
    let (max, _) = soft.diff(&gpu);
    assert!(max <= 4, "blur differs by {max} levels");
}

#[test]
fn wgpu_saturated_blur_matches_software() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Bgra8Unorm).unwrap();
    let mut scene = common::card_shadow();
    let (w, h) = (scene.list.width(), scene.list.height());
    // Strong colour behind the glass, so the saturation (and the channels it pushes below zero) shows.
    scene.list.fill(
        swiftly_render::Rect::new(w * 0.1, h * 0.1, w * 0.4, h * 0.8),
        swiftly_render::Color::new(0.8, 0.15, 0.1, 1.0),
        0.0,
    );
    scene.list.fill(
        swiftly_render::Rect::new(w * 0.5, h * 0.1, w * 0.4, h * 0.8),
        swiftly_render::Color::new(0.1, 0.6, 0.2, 1.0),
        0.0,
    );
    scene.list.backdrop_blur_saturated(
        swiftly_render::Rect::new(w * 0.2, h * 0.2, w * 0.6, h * 0.6),
        14.0,
        1.7,
        swiftly_render::Color::new(0.1, 0.1, 0.1, 0.3),
        12.0,
    );
    let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
    let gpu = renderer
        .render_to_image(&scene.list, scene.clear, &scene.sources())
        .unwrap();
    let (max, _) = soft.diff(&gpu);
    assert!(max <= 4, "saturated blur differs by {max} levels");
}

/// F-241: both renderers take a glass away the same way, on the whole fade.
#[test]
fn wgpu_fading_glass_matches_software() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Bgra8Unorm).unwrap();
    let mut scene = common::card_shadow();
    let (w, h) = (scene.list.width(), scene.list.height());
    for i in 0..(w / 4.0) as usize {
        scene.list.fill(
            swiftly_render::Rect::new(i as f32 * 4.0, 0.0, 2.0, h),
            swiftly_render::Color::new(0.9, 0.7, 0.3, 1.0),
            0.0,
        );
    }
    let ground = scene.list.quads().len();
    scene.list.backdrop_glass(
        swiftly_render::Rect::new(w * 0.2, h * 0.2, w * 0.6, h * 0.6),
        28.0,
        1.0,
        swiftly_render::Color::new(0.07, 0.07, 0.08, 0.3),
        &swiftly_render::GlassTone {
            multiply: 0.88,
            bright_scale: 0.52,
            bright_knee: 0.24,
            cap: [0.42; 3],
            lift: 0.075,
        },
        12.0,
    );
    let whole = scene.list.clone();
    for k in [1.0, 0.7, 0.4, 0.15, 0.05, 0.02, 0.0] {
        scene.list = whole.clone();
        for q in &mut scene.list.quads_mut()[ground..] {
            q.fade(k);
        }
        let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
        let gpu = renderer
            .render_to_image(&scene.list, scene.clear, &scene.sources())
            .unwrap();
        let (max, _) = soft.diff(&gpu);
        assert!(max <= 4, "glass {k} differs by {max} levels");
    }
}

#[test]
fn atlas_dirty_rect_update_reaches_the_gpu() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Rgba8Unorm).unwrap();
    let mut scene = common::glyphs_and_clip();
    let first = renderer
        .render_to_image(&scene.list, scene.clear, &scene.sources())
        .unwrap();
    if let Some(page) = scene.glyphs.as_mut() {
        page.put(0, 0, 8, 8, &[255; 64]);
    }
    let second = renderer
        .render_to_image(&scene.list, scene.clear, &scene.sources())
        .unwrap();
    let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
    assert_ne!(first, second, "the changed glyph page shows up");
    assert!(soft.diff(&second).0 <= 4);
}

#[test]
#[ignore = "timing; run: cargo test -p swiftly-render --release -- --ignored --nocapture bench"]
fn bench_5k_quads() {
    use std::time::Instant;
    let scene = common::many_quads(5000);
    let src = scene.sources();
    let _ = SoftwareRenderer::render(&scene.list, scene.clear, &src);
    let t = Instant::now();
    let runs = 5;
    let mut soft = SoftwareRenderer::render(&scene.list, scene.clear, &src);
    for _ in 1..runs {
        soft = SoftwareRenderer::render(&scene.list, scene.clear, &src);
    }
    println!(
        "software, 5000 quads, 1280x720: {:.1} ms/frame",
        t.elapsed().as_secs_f64() * 1000.0 / runs as f64
    );
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Rgba8Unorm).unwrap();
    let gpu_img = renderer
        .render_to_image(&scene.list, scene.clear, &src)
        .unwrap();
    let (max, share) = soft.diff(&gpu_img);
    println!(
        "5000 quads: max diff {max} levels, {:.2} % of pixels differ",
        share * 100.0
    );
    // Frame without readback: build the instances, draw, wait for the GPU.
    let size = scene.list.pixel_size();
    let tex = ctx.device().create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let t = Instant::now();
    let runs = 50;
    for _ in 0..runs {
        renderer.draw(&scene.list, &view, size, scene.clear, &src);
        renderer.wait().unwrap();
    }
    println!(
        "wgpu draw + wait, 5000 quads: {:.2} ms/frame",
        t.elapsed().as_secs_f64() * 1000.0 / runs as f64
    );
    let t = Instant::now();
    for _ in 0..runs {
        renderer
            .render_to_image(&scene.list, scene.clear, &src)
            .unwrap();
    }
    println!(
        "wgpu draw + readback, 5000 quads: {:.2} ms/frame",
        t.elapsed().as_secs_f64() * 1000.0 / runs as f64
    );
}

#[test]
fn the_bars_around_a_video_are_black_whatever_the_ground_colour() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Rgba8Unorm).unwrap();
    let list = swiftly_render::DrawList::new(64.0, 64.0, 1.0);
    let grey = swiftly_render::Color::new(0.0627451, 0.0627451, 0.0627451, 1.0);
    let src = swiftly_render::Sources::default();
    // Without a video the app's ground shows.
    let img = renderer.render_to_image(&list, grey, &src).unwrap();
    assert_eq!(img.pixel(32, 2)[0], 16, "ground colour without a video");
    // A 64 x 16 white frame in a 64 x 64 target: bars above and below, black.
    renderer.upload_video(64, 16, &[255; 64 * 16 * 4], swiftly_render::VideoFit::Fit);
    let img = renderer.render_to_image(&list, grey, &src).unwrap();
    assert_eq!(img.pixel(32, 32)[0], 255, "the picture");
    for y in [1, 10, 52, 62] {
        assert_eq!(&img.pixel(32, y)[..3], &[0, 0, 0], "bar at row {y}");
    }
}

/// A Start-like page under the header veil: rows of poster tiles on a gradient, then (with `veil`) the veil's masked
/// blur layers (the numbers of `home::veil_blur_layers` at full strength: 72 pt halved per layer down to 2.25, masks
/// running out in eighths of the 190 pt strip) and its tone ramp.
fn veil_scene(w: f32, h: f32, scale: f32, veil: bool) -> common::Scene {
    use swiftly_render::{AtlasFormat, Color, LinearGradient, PixelPage, Rect};
    let base = common::poster();
    let mut images = PixelPage::new(256, 256, AtlasFormat::Rgba8);
    let poster = SoftwareRenderer::render(&base.list, base.clear, &base.sources());
    images.put(
        0,
        0,
        poster.width as u32,
        poster.height as u32,
        &poster.pixels,
    );
    let uv = images.uv(0, 0, poster.width as u32, poster.height as u32);
    let mut list = swiftly_render::DrawList::new(w, h, scale);
    list.fill(
        Rect::new(0.0, 0.0, w, h),
        LinearGradient::vertical(
            Color::new(0.35, 0.12, 0.18, 1.0),
            Color::new(0.05, 0.05, 0.06, 1.0),
        ),
        0.0,
    );
    let mut y = -40.0;
    while y < h {
        let mut x = 20.0;
        while x < w {
            list.image(Rect::new(x, y, 116.0, 174.0), uv, Color::WHITE, 10.0);
            list.fill(
                Rect::new(x, y + 180.0, 90.0, 10.0),
                Color::WHITE.with_alpha(0.8),
                3.0,
            );
            x += 132.0;
        }
        y += 214.0;
    }
    const HEIGHT: f32 = 190.0;
    if veil {
        let n = 8.0;
        for k in 0..8u32 {
            let blur = 72.0 / (1u32 << (7 - k)) as f32;
            if blur < 2.0 {
                continue;
            }
            let kf = k as f32;
            let full = ((n - kf - 1.4) / n).max(0.0) * HEIGHT;
            let end = (n - kf) / n * HEIGHT;
            let boxh = (end + 1.5 * blur).min(HEIGHT).ceil();
            list.backdrop_blur_fade(Rect::new(0.0, 0.0, w, boxh), blur, full / boxh, end / boxh);
        }
    }
    list.fill(
        Rect::new(0.0, 0.0, w, HEIGHT),
        LinearGradient::vertical(
            Color::new(0.06, 0.06, 0.07, 0.85),
            Color::new(0.06, 0.06, 0.07, 0.0),
        ),
        0.0,
    );
    common::Scene {
        name: "veil",
        list,
        glyphs: None,
        images: Some(images),
        clear: base.clear,
    }
}

#[test]
fn wgpu_veil_blur_matches_software() {
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    for (format, scale) in [
        (wgpu::TextureFormat::Rgba8Unorm, 1.0),
        (wgpu::TextureFormat::Bgra8Unorm, 1.5),
    ] {
        let mut renderer = WgpuRenderer::new(&ctx, format).unwrap();
        let scene = veil_scene(400.0, 300.0, scale, true);
        let soft = SoftwareRenderer::render(&scene.list, scene.clear, &scene.sources());
        let gpu = renderer
            .render_to_image(&scene.list, scene.clear, &scene.sources())
            .unwrap();
        let (max, share) = soft.diff(&gpu);
        println!(
            "veil @{scale}x {format:?}: max diff {max} levels, {:.3} % differ",
            share * 100.0
        );
        assert!(
            max <= 4,
            "veil @{scale}x: GPU glass differs by {max} levels"
        );
        // The reference way through the same renderer is still the software picture.
        renderer.set_software_blur(true);
        let reference = renderer
            .render_to_image(&scene.list, scene.clear, &scene.sources())
            .unwrap();
        assert_eq!(soft.diff(&reference).0, 0);
    }
}

#[test]
#[ignore = "timing; run: cargo test -p swiftly-render --release -- --ignored --nocapture bench"]
fn bench_veil_frame() {
    use std::time::Instant;
    let Some(ctx) = gpu() else {
        swiftly_test_support::skip!(
            "gpu() returned nothing: the machine lacks what this test needs"
        );
    };
    for (w, h, scale) in [
        (1180.0, 190.0, 1.0),
        (1180.0, 820.0, 1.0),
        (1180.0, 820.0, 2.0),
    ] {
        let scene = veil_scene(w, h, scale, true);
        let plain = veil_scene(w, h, scale, false);
        let src = scene.sources();
        let size = scene.list.pixel_size();
        let tex = ctx.device().create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut renderer = WgpuRenderer::new(&ctx, wgpu::TextureFormat::Bgra8Unorm).unwrap();
        let mut time = |list: &swiftly_render::DrawList, software: bool, runs: u32| {
            renderer.set_software_blur(software);
            renderer.draw_to(list, &tex, scene.clear, &src);
            renderer.wait().unwrap();
            let t = Instant::now();
            for _ in 0..runs {
                renderer.draw_to(list, &tex, scene.clear, &src);
                renderer.wait().unwrap();
            }
            t.elapsed().as_secs_f64() * 1000.0 / f64::from(runs)
        };
        let none = time(&plain.list, false, 50);
        let soft = time(&scene.list, true, 5);
        let gpu = time(&scene.list, false, 50);
        println!(
            "veil frame {w}x{h} pt @{scale}x ({}x{} px): no glass {none:.2} ms, software glass {soft:.2} ms, GPU glass {gpu:.2} ms",
            size.0, size.1
        );
    }
}
