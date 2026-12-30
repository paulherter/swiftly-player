#!/usr/bin/env python3
"""Tests of components.py: parsing, and the cases --check has to catch.

  python3 scripts/contribute/test_components.py
"""
import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import components  # noqa: E402

SWIFT = '''import SwiftUI

public enum DemoMode: Sendable { case filled, quiet(level: Int) }

/// A button that says "{ hello }".
///
/// More about it.
public struct DemoButton: View {
    public struct Item {
        public init(id: Int) {}
    }
    public enum Size {
        case small
        case large
    }
    #if os(tvOS)
    private func act() {
    #else
    private func act(_ x: Int) {
    #endif
    }
    /// The initialiser.
    public init(_ title: String, // the word
                mode: DemoMode = .filled, size: Size = .small, close: String = "Close it", action: @escaping () -> Void) {}
    public var body: some View { Text("}") }
}

extension View {
    /// Shakes the view.
    public func demoShake(_ on: Bool) -> some View { self }
    func hiddenHelper() -> some View { self }
}

struct NotPublic: View { var body: some View { EmptyView() } }
'''

KOTLIN = '''package demo.parts

enum class DemoMode { Filled, Quiet }

internal class DemoStack<T : Any>(val first: T)

/** A button with a word. */
@Composable
fun DemoButton(
    title: String,
    mode: DemoMode = DemoMode.Filled,
    onClick: () -> Unit,
) {
    val brace = '{'
}

/** Shakes the element. */
fun Modifier.demoShake(on: Boolean): Modifier = this

@Composable
private fun Hidden() {}
'''

RUST = '''//! Shared widgets.

/// A button of `label`.
pub fn button<'a>(cx: &Cx, label: &'a str, primary: bool) -> Node {
    let quote = '"';
    let raw = r#"a " brace { "#;
    Node::new()
}

pub struct Menu;
impl Menu {
    /// Opens it.
    pub fn open(&mut self, at: f32) {}
}
'''

CONFIG = {
    "title": "Components of Demo", "output": "COMPONENTS.md", "intro": ["Look here first."],
    "systems": {
        "apple": {"label": "Apple", "complete": True, "parts": ["Parts/*.swift"], "usage": ["App/*.swift"]},
        "android": {"label": "Android", "complete": True, "parts": ["kparts/*.kt"], "usage": ["kapp/*.kt"]},
        "desktop": {"label": "Desktop", "parts": ["ui/*.rs"], "usage": ["desk/*.rs"], "short": {"ui/": "ui/"}},
    },
    "groups": [{"id": "buttons", "name": "Buttons"}, {"id": "motion", "name": "Motion"}],
    "forbid": ["[äöüß]"],
    "internal": {"apple": {}, "android": {}},
    "components": [
        {"id": "button", "name": "Button", "group": "buttons", "needs": ["a button"],
         "apple": ["DemoButton"], "android": ["DemoButton"], "desktop": ["ui/widgets.rs::button"]},
        {"id": "shake", "name": "Shake", "group": "motion", "needs": ["to shake a view"],
         "apple": ["demoShake"], "android": ["demoShake"]},
    ],
}


class Repository(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.config = json.loads(json.dumps(CONFIG))
        self.write("Parts/Button.swift", SWIFT)
        self.write("App/Page.swift", 'struct Page: View {\n    var body: some View {\n        DemoButton("Say hello", mode: .quiet(level: 1)) { go() }\n'
                                     '            .demoShake(true)\n    }\n}\n')
        self.write("ui/widgets.rs", RUST)
        self.write("desk/page.rs", 'fn view() -> Node {\n    widgets::button(cx, "Hello", true)\n}\n')
        self.write("kparts/Button.kt", KOTLIN)
        self.write("kapp/Page.kt", "@Composable\nfun Page() {\n    DemoButton(title, onClick = { go() })\n}\n")

    def write(self, path, text):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def edit(self, path, old, new):
        text = (self.root / path).read_text(encoding="utf-8")
        self.assertIn(old, text)
        self.write(path, text.replace(old, new))

    def run_tool(self, *arguments):
        self.write("components.json", json.dumps(self.config))
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = components.main(["--root", str(self.root), "--config", str(self.root / "components.json"), *arguments])
        return code, out.getvalue()

    def generate(self):
        code, said = self.run_tool()
        self.assertEqual(code, 0, said)
        return (self.root / "COMPONENTS.md").read_text(encoding="utf-8")

    def assert_red(self, *words):
        code, said = self.run_tool("--check")
        self.assertEqual(code, 1, said)
        for word in words:
            self.assertIn(word, said)


class Parsing(Repository):
    def symbols(self, path, lang):
        return {s.full: s for s in components.Source(self.root, path, lang).symbols}

    def test_swift(self):
        found = self.symbols("Parts/Button.swift", "swift")
        button = found["DemoButton"]
        self.assertTrue(button.component and button.public)
        self.assertEqual(components.first_sentence(button.doc), 'A button that says "{ hello }".')
        self.assertEqual(button.signature, 'DemoButton(_ title: String, mode: DemoMode = .filled, size: Size = .small, '
                                           'close: String = "…", action: () -> Void)')
        self.assertEqual(found["DemoMode"].variants, ["filled", "quiet"])
        self.assertEqual(found["DemoButton.Size"].variants, ["small", "large"])
        self.assertTrue(found["demoShake"].component)
        self.assertFalse(found["NotPublic"].public)
        self.assertFalse("hiddenHelper" in found and found["hiddenHelper"].public)

    def test_kotlin(self):
        found = self.symbols("kparts/Button.kt", "kotlin")
        self.assertEqual(found["DemoButton"].signature,
                         "DemoButton(title: String, mode: DemoMode = DemoMode.Filled, onClick: () -> Unit)")
        self.assertEqual(found["DemoButton"].doc, "A button with a word.")
        self.assertEqual(found["DemoMode"].variants, ["Filled", "Quiet"])
        self.assertTrue(found["demoShake"].component)
        self.assertFalse(found["Hidden"].public)
        self.assertIn("DemoStack", found)

    def test_rust(self):
        found = self.symbols("ui/widgets.rs", "rust")
        self.assertEqual(found["button"].signature, "button(cx: &Cx, label: &'a str, primary: bool)")
        self.assertEqual(found["Menu.open"].signature, "open(at: f32)")

    def test_svelte(self):
        self.write("web/Toggle.svelte", "<script lang=\"ts\">\n  // An on/off switch.\n  let { on = $bindable(false), label }: { on?: boolean; label: string } = $props();\n"
                                        "</script>\n<button>{label}</button>\n")
        self.write("web/Page.svelte", '<Toggle bind:on label="Say it" onchange={() => go()} />\n')
        self.assertEqual(self.symbols("web/Toggle.svelte", "svelte")["Toggle"].signature, "Toggle(on = $bindable(false), label)")
        self.config["systems"]["web"] = {"label": "Web", "complete": True, "parts": ["web/Toggle.svelte"], "usage": ["web/*.svelte"]}
        self.config["components"].append({"id": "toggle", "name": "Toggle", "group": "buttons", "needs": ["a switch"], "web": ["Toggle"]})
        text = self.generate()
        self.assertIn("An on/off switch.", text)
        self.assertIn('`<Toggle bind:on label="…" onchange={() => go()} />` in [Page.svelte](web/Page.svelte), `Page`', text)

    def test_mask_keeps_positions(self):
        for text, lang in ((SWIFT, "swift"), (KOTLIN, "kotlin"), (RUST, "rust")):
            masked = components.mask(text, lang)
            self.assertEqual(len(masked), len(text))
            self.assertEqual(masked.count("\n"), text.count("\n"))
            self.assertEqual(masked.count("{"), masked.count("}") + (1 if lang == "swift" else 0))


class Catalogue(Repository):
    def test_content(self):
        text = self.generate()
        self.assertIn("| a button | [Button](#button) | `Button.swift` | `Button.kt` | `widgets.rs` |", text)
        self.assertIn("| to shake a view | [Shake](#shake) | `Button.swift` | `Button.kt` | None yet |", text)
        self.assertIn('`DemoButton("…", mode: .quiet(level: 1)) { … }` in [Page.swift](App/Page.swift), `Page.body`', text)
        self.assertIn('`widgets::button(cx, "…", true)` in [page.rs](desk/page.rs), `view`', text)
        self.assertNotIn("\\", text)

    def test_fresh_catalogue_is_green(self):
        self.generate()
        self.assertEqual(self.run_tool("--check")[0], 0)

    def test_windows_line_endings_are_green(self):
        text = self.generate()
        (self.root / "COMPONENTS.md").write_bytes(text.replace("\n", "\r\n").encode("utf-8"))
        self.assertEqual(self.run_tool("--check")[0], 0)

    def test_another_call_site_does_not_make_it_stale(self):
        self.generate()
        self.write("App/Another.swift", 'struct Another: View {\n    var body: some View { DemoButton("A") {} }\n}\n')
        code, said = self.run_tool("--check")
        self.assertEqual(code, 0, said)

    def test_missing_catalogue(self):
        self.assert_red("out of date")

    def test_stale(self):
        self.generate()
        self.edit("Parts/Button.swift", "case small", "case small, medium")
        self.assert_red("out of date", "medium", "Run:")

    def test_symbol_gone(self):
        self.generate()
        self.edit("ui/widgets.rs", "pub fn button<", "pub fn knob<")
        self.assert_red("`button` no longer exists in ui/widgets.rs")

    def test_file_gone(self):
        self.generate()
        (self.root / "ui/widgets.rs").rename(self.root / "ui/other.rs")
        self.assert_red("ui/widgets.rs", "no longer exists")

    def test_unlisted_part(self):
        self.generate()
        self.edit("Parts/Button.swift", "struct NotPublic: View", "public struct NewCard: View")
        self.assert_red("`NewCard`", "is public but in no entry")

    def test_unlisted_android_part(self):
        self.generate()
        self.edit("kparts/Button.kt", "private fun Hidden", "fun Hidden")
        self.assert_red("`Hidden`", "is public but in no entry")

    def test_internal_part(self):
        self.edit("Parts/Button.swift", "struct NotPublic: View", "public struct Probe: View")
        self.config["internal"]["apple"]["Probe"] = "Diagnostics."
        self.assertIn("- Apple: `Probe`. Diagnostics.", self.generate())
        self.edit("Parts/Button.swift", "public struct Probe: View", "struct Probe: View")
        self.assert_red("internal: `Probe`", "no longer exists")

    def test_words_that_are_not_for_a_public_file(self):
        self.edit("Parts/Button.swift", 'A button that says "{ hello }".', "Ein schöner Knopf.")
        self.assert_red("not for a public file")

    def test_no_purpose(self):
        self.edit("Parts/Button.swift", "    /// Shakes the view.\n", "")
        self.edit("kparts/Button.kt", "/** Shakes the element. */\n", "")
        self.assert_red("shake: its symbols have no doc comment")


if __name__ == "__main__":
    unittest.main()
