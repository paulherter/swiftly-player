# Named animations

Contents: roles · fixed sizes · native Apple · Android · Rust desktop · Engine web

A section applies only if the project contains the files it names. Generated files are never edited by hand.

## Roles (Apple, Android, Rust desktop)

Seconds are **spring responses**; damping is 1 (no overshoot) unless noted. "Out" is the faster value for leaving.

| Token | In | Out | Swift `SwiftlyMotion` | Kotlin `SwiftlyMotion.Role` | Rust `feel::` | Use |
| --- | --- | --- | --- | --- | --- | --- |
| `motion.instant` | 0 | | `.instant` | `Instant` | `Motion::Instant` | touch-down, keys |
| `motion.quick` | 0.12 | | `.quick`, `.hover` | `Quick` | `hover()` | hover, small highlight, a menu closing |
| `motion.press` | 0.14 | 0.14 | `.press` | `Press` | `press_release()` | release after a press |
| `motion.toggle` | 0.15 | | `.toggle` | `Toggle` | `toggle()` | check mark, active state |
| `motion.select` | 0.20 | | `.select` | `Select` | `select()` | segment, switch, chosen item |
| `motion.section` | 0.20, from scale 0.995 (desktop 0.996) | | `.section` | `Section` | `section()` | content of a section arriving |
| `motion.leap` | 0.22 | | `.leap` | `Leap` | `leap()` | expanding section, inner menu page |
| `motion.menu` | 0.22 from scale 0.94 (desktop 0.16 from 0.96) | use `quick` | `.menu` | `Menu` | `menu()` | menu from its button |
| `motion.standard` | 0.24 | | `.standard` | `Standard` | `change()`, `reveal()` | content changing in place |
| `motion.emphasized-land` | 0.30 | 0.20 | `.land` | `EmphasizedLand` | `land()` | something lands in place |
| `motion.emphasized` | 0.32 | 0.21 | `.emphasized` | `Emphasized` | none | panel from an edge |
| `motion.sheet` | 0.38 | 0.21 | `.sheet`, `.sheetExit` | `Sheet` | `sheet()`, `sheet_exit()` | sheet |
| `motion.press-pop` | 0.28, damping 0.78 | | `.pressPop` | `PressPop` | none | long-press preview lifting |
| `motion.spring` | 0.36, damping 0.8 | | `.pop` | `Pop` | none | rare; slight overshoot |
| `motion.tv-focus` | 0.14 | | `.focus` | `Focus` | catalogue `Id::TvFocus` | TV focus |
| `motion.tabs` | 0.25 | | `.tabs` | none | none | Apple TV: page under the top bar |
| `motion.backdrop` | 0.40 | | `.backdrop` | none | none | Apple TV: picture behind a page |
| `motion.controls-fade` | 0.20 | | `.controlsFade` | none | `controls_in()` 0.20, `controls_out()` 0.32 | player controls |
| `motion.blur-in` | 0.30 | | `.blurIn` | none | `veil()` | veil over a scrolled page (opacity) |
| `motion.reduced` | 0.14 ease-out | | `.reducedFade` | `reducedFade()` | `Motion::resolved(true)` | everything under Reduce Motion (TV focus: 0.10) |

Loops and signals: skeleton 1.4 s, spinner 0.9 s per turn (linear), wrong code shake 0.4 s.

Curves, only for fades and moves that cannot be a spring: ease-out `(0.23, 1, 0.32, 1)`, ease-in-out `(0.77, 0, 0.175, 1)`.

## Fixed sizes

| What | Value |
| --- | --- |
| Pressed button, tile, glyph, glass | 0.97 |
| Pressed wide surface | 0.985 |
| Tile under an iPad pointer | 1.025 |
| Focused picture on Apple TV | 1.1 (see tv-focus.md) |
| Smallest touch target | 44 pt |

## Apple (SwiftUI)

Files: `Packages/SwiftlyDesign/Sources/SwiftlyDesign/SwiftlyMotion.swift`, `Tokens.generated.swift`, `SpringDriver.swift`, `Haptics.swift` in the same folder.

- State change: `.swiftlyAnimation(SwiftlyMotion.standard, value: state)` includes the shorter Reduce Motion timing.
- Role with exit: `SwiftlyMotion.animation(.sheet, reduceMotion: reduceMotion, exit: true)`.
- Button: `.buttonStyle(.swiftlyPress)`, or `.swiftlyPress(.wide)` for a wide surface.
- Menu entrance: `SwiftlyMotion.appear(reduceMotion:anchor:)`; from below: `SwiftlyMotion.slideFromBottom(reduceMotion:)`. Both turn into a plain fade.
- Pointer on tiles: `.swiftlyHoverGrow()`.
- Hand-driven springs that a finger can catch: `SwiftlySpringDriver` with `SwiftlySpring`.
- Haptics: `SwiftlyHaptics`; ticks during a drag: `SwiftlyDragHaptics.shared`, `prepare()` when the drag begins.

## Android (Compose)

Files: `Android/design/src/main/java/de/paulherter/swiftly/design/SwiftlyMotion.kt`, `SwiftlyTokens.kt`, `Haptics.kt` in the same folder.

- In a composable: `motion(SwiftlyMotion.Role.Standard)`, `motion(role, exit = true)`. It reads `LocalReduceMotion`.
- Scales: pass `visibilityThreshold = SwiftlyMotion.ScaleThreshold` to `SwiftlyMotion.spec`, otherwise Compose ends a small scale early and it jumps.
- Under Reduce Motion the system sets durations to 0. Fades that must be seen go through `SwiftlyVisibility`, `SwiftlyFadeLayer`, `SwiftlyCrossfade`, `SwiftlyFold` or `animateAlphaAsState`.
- Haptics: `LocalSwiftlyHaptics.current`.

## Rust desktop (Windows, Linux)

Files: `crates/swiftly-ui/src/feel.rs`, `crates/swiftly-ui/src/anim.rs`, `crates/swiftly-ui/src/glide.rs`, `crates/swiftly-motion/src/catalogue.rs`.

- Take the motion from `feel`. Every curve must be in the catalogue; a test rejects others.
- `Animated::set_target(target, now, motion)` turns round from the current value; springs keep their speed.
- Reduce Motion: `motion.resolved(reduce)`.
- Neighbours that close a gap: `Node::glides` with `feel::reveal()`.
- Do not take motion from the `MOTION_*` constants in `crates/swiftly-design/src/tokens_generated.rs`: they describe curves with other values (sheet 0.32). `feel` is what the pages use.

## Engine web UI (CSS)

File: `web/src/lib/tokens.generated.css`, generated from `design/tokens.json` by `npm run tokens` in `web/`.

The web values are full lengths of the same springs, drawn as a `linear()` curve, so they look longer than the native responses. Do not mix the two.

| Variable | Length | Use |
| --- | --- | --- |
| `--time-quick`, `--motion-fade` | 153 ms | hover, small fade |
| `--time-press`, `--motion-press` | 178 ms | release after a press |
| `--time-select`, `--motion-select`, `--motion-menu`, `--motion-page` | 255 ms | choice, menu, page |
| `--time-standard` | 306 ms | content changing in place |
| `--time-emph`, `--motion-card-in` | 407 ms | something arrives |
| `--time-emph-out` | 267 ms | it leaves |
| `--time-sheet`, `--motion-sheet` | 484 ms | sheet |

- The `--motion-*` variables contain length and curve; `--time-*` only the length, combine with `var(--ease-spring)`.
- Name the property: `transition: transform var(--motion-press)`. Never `transition: all`.
- Press: `transform: scale(.97)` on `:active` with `transition-duration: 0s`, so down is instant and release glides.
- Reduce Motion: `@media (prefers-reduced-motion: reduce)` removes transforms, keeps opacity and color. Check it in script as well before scrolling or animating from code.
- Hover only inside `@media (hover: hover) and (pointer: fine)`.
- A closed layer that stays in the page needs `visibility: hidden`, otherwise it still takes clicks and focus.
