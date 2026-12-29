//! The iOS shell draws the same pixels as the desktop shell's `--demo app` path: the host's frame (touch form 390x844
//! pt at 3x, tv form 1920x1080 pt at 1x) is rendered by the software renderer and compared with (a) the frame of a bare
//! `Shell::new_suite` of the same size and (b) the stored golden PNG (`UPDATE_GOLDENS=1` rewrites it). Tolerance 2.

use std::path::PathBuf;
use swiftly_desktop::shell::Shell;
use swiftly_ios::host::{Form, Host};
use swiftly_render::RgbaImage;
use swiftly_ui::{Cx, Idiom};

// The software renderer draws the same picture on macOS and Linux; a wider level tolerance hid goldens that were out of date.
const TOLERANCE: u8 = 2;

fn golden(name: &str, img: &RgbaImage) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.png"));
    // These goldens are recorded on macOS (see the header above). Recording them on another OS puts that OS's pixels in and the
    // macOS leg of the CI goes red.
    let foreign_bless = swiftly_test_support::bless()
        && !cfg!(target_os = "macos")
        && std::env::var_os("GOLDEN_BLESS_FOREIGN_OS").is_none();
    assert!(
        !foreign_bless,
        "refusing to bless {} on this OS: these goldens are recorded on macOS; bless them on a Mac, \
         or set GOLDEN_BLESS_FOREIGN_OS=1 to bless here knowingly",
        path.display()
    );
    if swiftly_test_support::golden_write(&path) {
        img.write_png(&path)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        println!("golden {name}: written");
        return;
    }
    let want = RgbaImage::read_png(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(
        (img.width, img.height),
        (want.width, want.height),
        "{name}: size"
    );
    let (max, share) = img.diff(&want);
    println!(
        "golden {name}: max diff {max}, differing {:.4} %",
        share * 100.0
    );
    if let (true, Some(dir)) = (max > 0, std::env::var_os("GOLDEN_ACTUAL_DIR")) {
        let _ = img.write_png(&std::path::PathBuf::from(dir).join(format!("{name}.png")));
    }
    // Text edges come from the system rasteriser, so a few edge pixels may differ by more than the tolerance.
    assert!(
        max <= TOLERANCE || share < 0.0001,
        "golden {name} differs by {max} on {:.4} %",
        share * 100.0
    );
}

fn run(form: Form, size_px: (u32, u32), scale: f32, idiom: Idiom, name: &str) {
    let mut host = Host::with_cx(form, size_px, scale, Cx::deterministic());
    let mut shell = Shell::new_suite(size_px, scale, Cx::deterministic(), idiom);
    let mut last = None;
    for i in 0..=72 {
        let t = f64::from(i) / 60.0;
        let (a, _) = host.frame(t);
        let (b, _) = shell.frame(t * 1000.0);
        last = Some((a, b));
    }
    let (a, b) = last.unwrap_or_else(|| panic!("no frame"));
    let from_host = host.shell().render_software(&a);
    let from_shell = shell.render_software(&b);
    assert_eq!(
        from_host.diff(&from_shell).0,
        0,
        "{name}: host frame differs from the shared shell"
    );
    golden(name, &from_host);
}

#[test]
fn touch_form_frame_equals_the_shared_path_and_the_golden() {
    run(
        Form::Phone,
        (1170, 2532),
        3.0,
        Idiom::Phone,
        "ios_touch_suite",
    );
}

#[test]
fn tv_form_frame_equals_the_shared_path_and_the_golden() {
    run(Form::Tv, (1920, 1080), 1.0, Idiom::Tv, "ios_tv_suite");
}
