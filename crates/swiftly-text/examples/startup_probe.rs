// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Times what the first text of a start costs: the font system, the first layout per script (system fallback fonts) and
//! the first glyph rasters. `cargo run --release -p swiftly-text --example startup_probe`

use std::time::Instant;

use swiftly_render::{Color, DrawList};
use swiftly_text::{Align, FontSystem, GlyphAtlas, TextStyle};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let t = Instant::now();
    let mut fonts = FontSystem::new();
    println!("FontSystem::new            {:8.1} ms", ms(t));
    let mut atlas = GlyphAtlas::new(1024);
    let style = TextStyle::new(17.0, 600);
    let samples = [
        ("latin", "Frieren: Beyond Journey's End, Größe"),
        ("cyrillic", "Тайна третьей планеты"),
        ("japanese", "葬送のフリーレン 鬼滅の刃"),
        ("chinese", "三体 流浪地球"),
        ("korean", "오징어 게임 기생충"),
        ("arabic", "مسلسل عربي جديد"),
        ("hebrew", "סדרה עברית חדשה"),
        ("thai", "ภาพยนตร์ไทย"),
        ("devanagari", "हिंदी फ़िल्म"),
        ("emoji", "Party \u{1F389}\u{1F680}\u{2764}\u{FE0F}"),
    ];
    for pass in 1..=2 {
        for (name, s) in samples {
            let t = Instant::now();
            let l = fonts.layout(s, &style, Some(300.0), Some(2), Align::Start);
            let lay = ms(t);
            let t = Instant::now();
            let mut list = DrawList::new(400.0, 80.0, 2.0);
            atlas.begin_frame();
            atlas.draw(&l, &mut list, 10.0, 10.0, Color::WHITE);
            println!(
                "pass {pass} {name:<11} layout {lay:8.1} ms   raster+draw {:8.1} ms",
                ms(t)
            );
        }
    }
}
