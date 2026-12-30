// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Draws the same lines at the pixel size of a monitor at 100 %, plain and fitted to whole pixels in height, one picture each.
//! `cargo run -p swiftly-text --example crisp -- <folder>`

use swiftly_render::{Color, DrawList, SoftwareRenderer, Sources};
use swiftly_text::{Align, FontSystem, GlyphAtlas, TextStyle};

const LINES: [(f32, u16, &str); 6] = [
    (15.0, 600, "Staffel 2   Besetzung   Ähnliches   Extras"),
    (13.0, 500, "Merken   Gesehen   Mehr   2024 · 1 Staffel"),
    (15.0, 600, "1. Life's a Bitch. And That Bitch Has Teeth"),
    (
        13.0,
        400,
        "Broke and on the run, Lee calls on his old partner Dwight",
    ),
    (17.0, 600, "Filme, Serien und Folgen   Abspielen S2"),
    (20.0, 700, "Gesehen von   Weiterschauen"),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let mut fonts = FontSystem::bundled_only();
    let ground = Color::new(0.067, 0.086, 0.102, 1.0);
    for (name, below) in [("plain", 0.0), ("crisp", 1.1)] {
        let mut atlas = GlyphAtlas::new(1024);
        atlas.set_crisp_below(below);
        atlas.begin_frame();
        let mut list = DrawList::new(500.0, 200.0, 0.88);
        let mut y = 8.0;
        for (size, weight, text) in LINES {
            let style = TextStyle::new(size, weight).onest();
            let t = fonts.layout(text, &style, None, None, Align::Start);
            atlas.draw(&t, &mut list, 7.0, y, Color::WHITE);
            y += t.height() + 8.0;
        }
        let sources = Sources {
            glyphs: Some(&atlas),
            images: None,
        };
        let img = SoftwareRenderer::render(&list, ground, &sources);
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        img.write_png(&path)?;
    }
    Ok(())
}
