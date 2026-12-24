//! The text of a server log file, which can be marked with the pointer and copied (`Text(...).textSelection(.enabled)` in
//! `ServerLogsView`, `Sources/Shared/ServerAdminView.swift`). A long file is laid out in pieces of [`PIECE`] lines; a mark
//! runs over all of them. No editor: nothing can be typed, the page keeps its own keys.

use super::{Alignment, Cx, Node, color, wide};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_text::{TextLayout, TextStyle};
use swiftly_vm::{ServerLogsPart, ServerLogsState};

/// The lines one text node of a file carries.
pub(crate) const PIECE: usize = 100;
/// A second press within this time and distance marks the word under it (as in the text fields, `suite.rs`).
const DOUBLE_MS: f64 = 500.0;
const DOUBLE_PT: f32 = 4.0;
/// How close to the lower edge of the page a held pointer scrolls it, and how fast per point beyond (points a second).
const EDGE: f32 = 12.0;
const EDGE_SPEED: f64 = 14.0;

fn style() -> TextStyle {
    TextStyle::new(11.0, 400).mono()
}

/// The key of piece `i`.
pub(crate) fn piece_key(i: usize) -> String {
    format!("logs-piece:{i}")
}

/// The shown text of a file: its lines, and which bytes of it each piece carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LogText {
    text: String,
    pieces: Vec<Range<usize>>,
    /// The type of each piece; none: that of a log file.
    styles: Vec<TextStyle>,
    /// Every piece is a text of its own (`Text` next to `Text`): a mark stays in the one it began in.
    apart: bool,
}

impl LogText {
    pub(crate) fn new(body: &str) -> LogText {
        let mut text = String::with_capacity(body.len());
        let mut pieces = Vec::new();
        let mut start = 0;
        for (n, line) in body.lines().enumerate() {
            if n > 0 {
                if n % PIECE == 0 {
                    pieces.push(start..text.len());
                    start = text.len() + 1;
                }
                text.push('\n');
            }
            text.push_str(line);
        }
        if !body.is_empty() {
            pieces.push(start..text.len());
        }
        LogText {
            text,
            pieces,
            ..LogText::default()
        }
    }

    /// Texts that stand by themselves, each in its own type (the paragraphs of a licence).
    pub(crate) fn apart(texts: Vec<(String, TextStyle)>) -> LogText {
        let mut out = LogText {
            apart: true,
            ..LogText::default()
        };
        for (words, style) in texts {
            if !out.pieces.is_empty() {
                out.text.push('\n');
            }
            let start = out.text.len();
            out.text.push_str(&words);
            out.pieces.push(start..out.text.len());
            out.styles.push(style);
        }
        out
    }

    /// The pieces as a page draws them, `width` wide, with what is `marked` lit behind the letters.
    pub(crate) fn nodes(&self, cx: &Cx, width: f32, marked: Option<&Range<usize>>) -> Vec<Node> {
        (0..self.pieces.len())
            .map(|i| {
                let node = Node::text(
                    cx,
                    &self.text[self.pieces[i].clone()],
                    &style(),
                    color(color::TEXT_SECONDARY),
                    None,
                    swiftly_text::Align::Start,
                );
                self.lit(cx, i, wide(node, Alignment::LEADING), width, marked)
            })
            .collect()
    }

    /// `node`, which draws piece `i` over `width`, with what is marked of it lit behind it.
    fn lit(
        &self,
        cx: &Cx,
        i: usize,
        node: Node,
        width: f32,
        marked: Option<&Range<usize>>,
    ) -> Node {
        let Some(piece) = self.pieces.get(i) else {
            return node;
        };
        let mut n = node;
        if let Some(m) = marked.filter(|m| m.start <= piece.end && m.end > piece.start) {
            let from = m.start.saturating_sub(piece.start);
            let to = (m.end <= piece.end).then(|| m.end - piece.start);
            let lit = color(crate::look_glow::accent()).with_alpha(0.35);
            let lines = self.layout(cx, i, width);
            let bands = bands(&lines, from, to, width)
                .into_iter()
                .map(|[x, y, w, h]| {
                    Node::rect(lit, 0.0)
                        .frame(Some(w), Some(h), Alignment::CENTER)
                        .padding(crate::home::ins(y, x, 0.0, 0.0))
                })
                .collect();
            n = n.background(
                Node::zstack(Alignment::TOP_LEADING, bands),
                Alignment::TOP_LEADING,
            );
        }
        n.cursor(swiftly_ui::Cursor::Text)
            .key(piece_key(i).as_str())
    }

    /// Piece `i` broken into lines as its node breaks it.
    fn layout(&self, cx: &Cx, i: usize, width: f32) -> Rc<TextLayout> {
        let style = self.styles.get(i).copied().unwrap_or_else(style);
        layout(cx, &self.text[self.pieces[i].clone()], &style, width)
    }

    /// The piece byte `at` stands in (its end belongs to it).
    fn piece_of(&self, at: usize) -> usize {
        self.pieces.partition_point(|p| p.end < at)
    }

    /// The word around byte `at`: letters, digits and `_`; empty between words.
    fn word(&self, at: usize) -> Range<usize> {
        let part = |c: &char| c.is_alphanumeric() || *c == '_';
        let len = |it: &mut dyn Iterator<Item = char>| -> usize {
            it.take_while(part).map(char::len_utf8).sum()
        };
        let before = len(&mut self.text[..at].chars().rev());
        let after = len(&mut self.text[at..].chars());
        at - before..at + after
    }
}

/// A piece broken into lines exactly as its text node breaks it.
fn layout(cx: &Cx, words: &str, style: &TextStyle, width: f32) -> Rc<TextLayout> {
    cx.text.borrow_mut().layout(
        words,
        style,
        // The slack of `Cx::measure_text`.
        Some(width.max(1.0) + 0.01),
        None,
        swiftly_text::Align::Start,
    )
}

/// The lit areas `[x, y, w, h]` of a mark in one piece from byte `from` to byte `to` (`None`: on into the next piece): the
/// lines between the first and the last are lit over the whole width.
fn bands(l: &TextLayout, from: usize, to: Option<usize>, width: f32) -> Vec<[f32; 4]> {
    let a = l.caret_rect(from, 1.0);
    let end = to.map(|to| l.caret_rect(to, 1.0));
    if let Some(b) = end
        && (a.y - b.y).abs() < 0.5
    {
        return vec![[a.x.min(b.x), a.y, (b.x - a.x).abs(), a.h]];
    }
    let below = a.y + a.h;
    let mut out = vec![[a.x, a.y, (width - a.x).max(0.0), a.h]];
    let last = end.map_or(l.height(), |b| b.y);
    if last > below {
        out.push([0.0, below, width, last - below]);
    }
    if let Some(b) = end {
        out.push([0.0, b.y, b.x, b.h]);
    }
    out
}

/// The texts of a page and what is marked in them, for the pages that draw their paragraphs themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TextMark {
    pub(crate) log: Rc<LogText>,
    pub(crate) range: Option<Range<usize>>,
    /// The width of the text the mark is in.
    pub(crate) width: f32,
}

impl TextMark {
    /// `node`, which draws text `i` of the page, as one that can be marked; as it is where nothing can be marked.
    pub(crate) fn on(&self, cx: &Cx, i: usize, node: Node) -> Node {
        self.log.lit(cx, i, node, self.width, self.range.as_ref())
    }
}

/// What the marks of a page were read from.
#[derive(Default)]
enum Source {
    #[default]
    None,
    /// The page `log` was read from.
    Log(Arc<ServerLogsPart>),
    /// A page with texts of its own, by its name.
    Page(String),
}

/// What is marked in the open file, and the press that marks.
#[derive(Default)]
pub(crate) struct LogMark {
    source: Source,
    log: Rc<LogText>,
    /// The piece the last press was in.
    picked: Option<usize>,
    anchor: usize,
    head: usize,
    /// Where the pointer is while it is held down over the text.
    held: Option<(f32, f32)>,
    /// The press marked a word; the hand's tremble does not take it back.
    word: Option<(f32, f32)>,
    last_press: Option<(f64, f32, f32)>,
    scrolled_at: f64,
}

impl LogMark {
    /// The log pages show `part` (`None`: they are not open). Another file has no mark yet.
    pub(crate) fn show(&mut self, part: Option<Arc<ServerLogsPart>>) {
        let same = match (&self.source, &part) {
            (Source::None, None) => true,
            (Source::Log(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        };
        let source = |part: Option<_>| part.map_or(Source::None, Source::Log);
        if same {
            self.source = source(part);
            return;
        }
        let log = match part.as_ref().map(|p| &p.state) {
            Some(ServerLogsState::Text { text, .. }) => LogText::new(text),
            _ => LogText::default(),
        };
        *self = LogMark {
            source: source(part),
            log: Rc::new(log),
            ..LogMark::default()
        };
    }

    /// The page `name` shows, with the texts `read` gives once.
    pub(crate) fn show_page(&mut self, name: String, read: impl FnOnce() -> LogText) {
        if matches!(&self.source, Source::Page(now) if *now == name) {
            return;
        }
        *self = LogMark {
            source: Source::Page(name),
            log: Rc::new(read()),
            ..LogMark::default()
        };
    }

    /// The one piece the mark is in, on a page whose texts stand by themselves.
    pub(crate) fn lit_piece(&self) -> Option<usize> {
        let range = self.range().filter(|_| self.log.apart)?;
        Some(self.log.piece_of(range.start))
    }

    /// The text of the open file (empty while none is).
    pub(crate) fn log(&self) -> Rc<LogText> {
        Rc::clone(&self.log)
    }

    /// The marked bytes of the shown text.
    pub(crate) fn range(&self) -> Option<Range<usize>> {
        let r = self.anchor.min(self.head)..self.anchor.max(self.head);
        (!r.is_empty()).then_some(r)
    }

    /// The marked text.
    pub(crate) fn text(&self) -> Option<&str> {
        self.range().map(|r| &self.log.text[r])
    }

    pub(crate) fn all(&mut self) {
        if !self.log.apart {
            (self.anchor, self.head) = (0, self.log.text.len());
        } else if let Some(piece) = self.picked.and_then(|i| self.log.pieces.get(i)) {
            (self.anchor, self.head) = (piece.start, piece.end);
        }
    }

    /// Nothing is marked any more; `true` when something was.
    pub(crate) fn clear(&mut self) -> bool {
        let was = self.range().is_some();
        self.anchor = self.head;
        self.last_press = None;
        self.picked = None;
        was
    }

    /// The byte of the shown text nearest to `(x, y)`; `frame` gives a node's place in the window.
    fn at(
        &self,
        cx: &Cx,
        frame: &dyn Fn(&str) -> Option<[f32; 4]>,
        (x, y): (f32, f32),
    ) -> Option<usize> {
        let pieces = &self.log.pieces;
        // The pieces stand one under another: the first one that ends below the point.
        let (mut lo, mut hi) = (0, pieces.len().checked_sub(1)?);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let [_, top, _, h] = frame(&piece_key(mid))?;
            if y < top + h {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        let [left, top, w, _] = frame(&piece_key(lo))?;
        let piece = pieces[lo].clone();
        let words = &self.log.text[piece.clone()];
        let mut i = self
            .log
            .layout(cx, lo, w)
            .hit_test(x - left, y - top)
            .min(words.len());
        while !words.is_char_boundary(i) {
            i -= 1;
        }
        Some(piece.start + i)
    }

    /// The byte under `at`; `None` beside the text and between two texts.
    fn on_text(
        &self,
        cx: &Cx,
        frame: &dyn Fn(&str) -> Option<[f32; 4]>,
        at: (f32, f32),
    ) -> Option<usize> {
        let i = self.at(cx, frame, at)?;
        let [left, top, w, h] = frame(&piece_key(self.log.piece_of(i)))?;
        let across = (left..=left + w).contains(&at.0);
        let down = !self.log.apart || (top..=top + h).contains(&at.1);
        (across && down).then_some(i)
    }

    /// A right click at `at`: `true` when it is on the mark, or on a word, which is marked then.
    pub(crate) fn pick(
        &mut self,
        cx: &Cx,
        frame: &dyn Fn(&str) -> Option<[f32; 4]>,
        at: (f32, f32),
    ) -> bool {
        let Some(i) = self.on_text(cx, frame, at) else {
            return false;
        };
        if self.range().is_none_or(|r| i < r.start || i > r.end) {
            let word = self.log.word(i);
            (self.anchor, self.head) = (word.start, word.end);
        }
        self.last_press = None;
        self.picked = Some(self.log.piece_of(i));
        self.range().is_some()
    }

    /// A press at `at`: `true` when it is on the text and marks from there (the second one at once takes the word).
    pub(crate) fn press(
        &mut self,
        cx: &Cx,
        frame: &dyn Fn(&str) -> Option<[f32; 4]>,
        at: (f32, f32),
        now: f64,
    ) -> bool {
        let Some(i) = self.on_text(cx, frame, at) else {
            return false;
        };
        let second = self.last_press.take().is_some_and(|(t, x, y)| {
            now - t <= DOUBLE_MS && (at.0 - x).abs() <= DOUBLE_PT && (at.1 - y).abs() <= DOUBLE_PT
        });
        (self.anchor, self.head) = (i, i);
        self.picked = Some(self.log.piece_of(i));
        self.held = Some(at);
        self.scrolled_at = now;
        self.word = second.then_some(at);
        if second {
            let word = self.log.word(i);
            (self.anchor, self.head) = (word.start, word.end);
        } else {
            self.last_press = Some((now, at.0, at.1));
        }
        true
    }

    /// The held pointer is at `at`: the mark ends there. `false`: no press of the text is held.
    pub(crate) fn drag(
        &mut self,
        cx: &Cx,
        frame: &dyn Fn(&str) -> Option<[f32; 4]>,
        at: (f32, f32),
    ) -> bool {
        if self.held.is_none() {
            return false;
        }
        self.held = Some(at);
        if let Some((x, y)) = self.word {
            if (at.0 - x).abs() <= DOUBLE_PT && (at.1 - y).abs() <= DOUBLE_PT {
                return true;
            }
            self.word = None;
        }
        if let Some(i) = self.at(cx, frame, at) {
            self.head = match self.picked.and_then(|p| self.log.pieces.get(p)) {
                Some(piece) if self.log.apart => i.clamp(piece.start, piece.end),
                _ => i,
            };
        }
        true
    }

    /// The pointer is let go; `true` when the text had it.
    pub(crate) fn release(&mut self) -> bool {
        self.word = None;
        self.held.take().is_some()
    }

    /// Where the held pointer is.
    pub(crate) fn held(&self) -> Option<(f32, f32)> {
        self.held
    }

    /// How far the page scrolls at `now` because the pointer is held above `top` or below `bottom` (points; 0: not at all).
    pub(crate) fn pull(&mut self, top: f32, bottom: f32, now: f64) -> f64 {
        let past = std::mem::replace(&mut self.scrolled_at, now);
        let Some((_, y)) = self.held.filter(|_| self.word.is_none()) else {
            return 0.0;
        };
        let over = if y < top {
            y - top
        } else {
            (y - (bottom - EDGE)).max(0.0)
        };
        f64::from(over.clamp(-60.0, 60.0)) * EDGE_SPEED * (now - past).clamp(0.0, 100.0) / 1000.0
    }

    /// Whether a held pointer keeps the page scrolling.
    pub(crate) fn pulls(&self, top: f32, bottom: f32) -> bool {
        self.word.is_none() && self.held.is_some_and(|(_, y)| y < top || y > bottom - EDGE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_cut_into_pieces_that_make_the_whole_text() {
        let body = (0..250)
            .map(|n| format!("Zeile {n}\r\n"))
            .collect::<String>();
        let log = LogText::new(&body);
        assert_eq!(log.pieces.len(), 3);
        let words: Vec<&str> = log.pieces.iter().map(|p| &log.text[p.clone()]).collect();
        assert_eq!(words.join("\n"), log.text);
        assert!(words[1].starts_with("Zeile 100\n") && words[1].ends_with("Zeile 199"));
        assert!(LogText::new("").pieces.is_empty());
    }

    #[test]
    fn a_mark_over_lines_lights_the_lines_between_whole() {
        let cx = Cx::deterministic();
        let l = layout(&cx, "eins\nzwei\ndrei", &style(), 300.0);
        let one = bands(&l, 0, Some(4), 300.0);
        assert_eq!(one.len(), 1);
        assert!(one[0][2] > 10.0 && one[0][2] < 100.0);
        let three = bands(&l, 2, Some(12), 300.0);
        assert_eq!(three.len(), 3);
        assert_eq!((three[1][0], three[1][2]), (0.0, 300.0));
        // On into the next piece: lit to its foot.
        let on = bands(&l, 2, None, 300.0);
        let foot = on.last().map(|b| b[1] + b[3]).unwrap_or_default();
        assert!((foot - l.height()).abs() < 0.5);
    }

    #[test]
    fn a_mark_stays_in_the_text_it_began_in() {
        let cx = Cx::deterministic();
        let log = LogText::apart(vec![
            ("Erster Absatz".to_owned(), style()),
            ("Zweiter Absatz".to_owned(), style()),
        ]);
        let mut mark = LogMark::default();
        mark.show_page("lizenz".into(), || log);
        // Two lines of 20 with a gap of 10 between them.
        let frame = |key: &str| match key {
            "logs-piece:0" => Some([0.0, 0.0, 300.0, 20.0]),
            "logs-piece:1" => Some([0.0, 30.0, 300.0, 20.0]),
            _ => None,
        };
        mark.all();
        assert_eq!(mark.text(), None, "no text was picked yet");
        assert!(!mark.press(&cx, &frame, (5.0, 25.0), 0.0), "between them");
        assert!(mark.press(&cx, &frame, (0.0, 5.0), 0.0));
        assert!(mark.drag(&cx, &frame, (290.0, 45.0)));
        assert_eq!(mark.text(), Some("Erster Absatz"));
        assert_eq!(mark.lit_piece(), Some(0));
        mark.release();
        // A right click on the mark leaves it, one beside it takes the word there.
        assert!(mark.pick(&cx, &frame, (3.0, 5.0)));
        assert_eq!(mark.text(), Some("Erster Absatz"));
        assert!(mark.pick(&cx, &frame, (3.0, 35.0)));
        assert_eq!(mark.text(), Some("Zweiter"));
        mark.all();
        assert_eq!(mark.text(), Some("Zweiter Absatz"));
        assert!(!mark.pick(&cx, &frame, (400.0, 5.0)));
    }

    #[test]
    fn a_word_ends_at_the_signs_around_it() {
        let log = LogText::new("[INF] Größe_2: ok");
        assert_eq!(&log.text[log.word(3)], "INF");
        assert_eq!(&log.text[log.word(6)], "Größe_2");
        assert!(LogText::new("a - b").word(2).is_empty());
    }
}
