//! A cover's ground and border land on the same whole device pixels as its picture, so no grey column of the ground
//! peeks out beside it (scale 1.5, tiles at fractional offsets).
#![allow(clippy::unwrap_used)]

use swiftly_design::tokens::colour;
use swiftly_layout::{Align, Alignment, EdgeInsets};
use swiftly_render::{Color, QuadKind};
use swiftly_ui::components::color;
use swiftly_ui::{Cx, Env, Idiom, Node, Paint, Ui};

const GROUND: Color = Color {
    r: 0.0627451,
    g: 0.0627451,
    b: 0.0627451,
    a: 1.0,
};

fn tile(cx: &Cx, snapped: bool) -> Node {
    let id = cx.add_image(2, 2, &[255; 16]).unwrap();
    let ground = Node::rect(color(colour::AREA), 12.0);
    let ground = if snapped {
        ground.pixel_snapped()
    } else {
        ground
    };
    let n = ground
        .frame(Some(133.0), Some(200.0), Alignment::CENTER)
        .overlay(Node::image(id, 133.0, 200.0, 12.0), Alignment::CENTER)
        .paint(Paint::Stroke {
            color: color(colour::TILE_BORDER),
            width: 1.0,
            radius: 12.0,
        });
    if snapped { n.pixel_snapped() } else { n }
}

/// Counts the pixels just outside the picture's straight edges that differ from the page ground.
fn rim_pixels(x: f32, y: f32, snapped: bool) -> usize {
    let mut env = Env::new(swiftly_layout::Size::new(400.0, 300.0), 1.5, Idiom::Desktop);
    env.reduce_motion = true;
    let mut u = Ui::new(
        move |_: &(), _: &Env, cx: &Cx| {
            Node::vstack(Align::Start, None, vec![tile(cx, snapped)])
                .padding(EdgeInsets {
                    top: y,
                    leading: x,
                    bottom: 0.0,
                    trailing: 0.0,
                })
                .frame(Some(400.0), Some(300.0), Alignment::TOP_LEADING)
        },
        (),
        env,
        Cx::deterministic(),
    );
    let list = u.frame(100.0);
    let pic = list
        .quads()
        .iter()
        .find(|q| q.kind == QuadKind::Image)
        .unwrap()
        .rect;
    let s = 1.5;
    let (x0, y0) = ((pic.x * s).round() as i32, (pic.y * s).round() as i32);
    let (x1, y1) = (
        ((pic.x + pic.w) * s).round() as i32,
        ((pic.y + pic.h) * s).round() as i32,
    );
    let img = u.render(&list, GROUND);
    let mut bad = 0;
    // Straight parts only (the corners are rounded): away from the 12 pt radius.
    for t in ((y0 + 40)..(y1 - 40)).step_by(3) {
        for gx in [x0 - 1, x1] {
            bad += usize::from(img.pixel(gx as usize, t as usize)[0] != 16);
        }
    }
    for t in ((x0 + 40)..(x1 - 40)).step_by(3) {
        for gy in [y0 - 1, y1] {
            bad += usize::from(img.pixel(t as usize, gy as usize)[0] != 16);
        }
    }
    bad
}

#[test]
fn a_cover_never_shows_its_ground_beside_the_picture() {
    for (x, y) in [
        (20.0, 10.0),
        (20.4, 10.3),
        (20.6, 10.7),
        (21.2, 11.4),
        (22.9, 9.1),
    ] {
        assert_eq!(rim_pixels(x, y, true), 0, "grey rim at ({x}, {y})");
    }
}

#[test]
fn without_the_snap_the_ground_peeks_out() {
    let total: usize = [(20.4, 10.3), (20.6, 10.7), (21.2, 11.4)]
        .iter()
        .map(|&(x, y)| rim_pixels(x, y, false))
        .sum();
    assert!(
        total > 0,
        "the unsnapped ground is the bug this test guards"
    );
}

/// F-79: how far a row (or a column) of the picture is darker than its two neighbours at most, in 8-bit levels, as the mean of
/// the three channels over the inner part of the picture.
fn deepest_line(img: &swiftly_render::RgbaImage, rows: bool) -> f64 {
    let (across, along) = if rows {
        (img.height, img.width)
    } else {
        (img.width, img.height)
    };
    let mean = |i: usize| {
        let sum: u64 = (20..along - 20)
            .map(|j| {
                let p = if rows {
                    img.pixel(j, i)
                } else {
                    img.pixel(i, j)
                };
                p[..3].iter().map(|v| u64::from(*v)).sum::<u64>()
            })
            .sum();
        sum as f64 / (3 * (along - 40)) as f64
    };
    let means: Vec<f64> = (20..across - 20).map(mean).collect();
    means
        .windows(3)
        .map(|w| (w[0] + w[2]) / 2.0 - w[1])
        .fold(0.0, f64::max)
}

/// A colour mesh of thin strips shows no dark line where two of its cells meet, whatever the scale and also when the window
/// moves the finished page down by a part of a pixel. The Mac's page measures 0.35, the page with the lines 2.5.
#[test]
fn a_mesh_of_cells_has_no_dark_lines_between_them() {
    use swiftly_render::LinearGradient;
    let (w, n, high) = (401.0_f32, 60, 3.87_f32);
    let tone = |k: f32| Color::new(0.14 + 0.03 * k, 0.06 + 0.02 * k, 0.09 + 0.02 * k, 1.0);
    let mut cells = Vec::new();
    let mut y = 0.0;
    for i in 0..n {
        let k = i as f32 / n as f32;
        for c in 0..2 {
            let gradient = LinearGradient::horizontal(tone(k + c as f32), tone(k + (c + 1) as f32));
            cells.push(([w / 2.0 * c as f32, y, w / 2.0, high], gradient));
        }
        y += high;
    }
    let cells: std::rc::Rc<[_]> = cells.into();
    for scale in [1.0, 1.25, 1.5, 1.8, 2.0] {
        for down in [0.0, 0.3] {
            let cells = std::rc::Rc::clone(&cells);
            let mut u = Ui::new(
                move |_: &(), _: &Env, _: &Cx| {
                    Node::flexible()
                        .paint(Paint::Cells(std::rc::Rc::clone(&cells)))
                        .frame(Some(w), Some(y), Alignment::CENTER)
                },
                (),
                Env::new(swiftly_layout::Size::new(w, y), scale, Idiom::Desktop),
                Cx::deterministic(),
            );
            let mut list = u.frame(0.0);
            assert_eq!(list.quads().len(), n * 2, "every cell is drawn once");
            list.shift_down(down);
            let img = u.render(&list, Color::BLACK);
            for rows in [true, false] {
                let line = deepest_line(&img, rows);
                println!("scale {scale} down {down} rows {rows}: {line:.2}");
                assert!(
                    line < 0.35,
                    "scale {scale}, down {down}, rows {rows}: {line:.2}"
                );
            }
        }
    }
}
