# Gestures

First look for the shared part: sheets, player menus, the swipe back and pull to refresh exist. Build your own gesture only when no part covers it.

## While the finger is down

- The thing is the finger: 1:1, from the point where it was grabbed. No spring, no curve, no delay.
- Decide the direction after a few points of movement, then stay on that axis, so scrolling and dragging do not fight.
- Past the end it resists instead of stopping dead. A wall feels broken; resistance says "nothing more here".
- Things that belong to the drag (dimming, scale behind) are computed from the drag distance. Separate animations drift apart.
- Buttons inside a sheet stay buttons. Content that can scroll scrolls first; the sheet moves only when the content is at its top.
- Follow one finger. Ignore the second.

## When it lifts

- Hand the finger's speed to the spring. A fixed length makes every throw look the same.
- Decide by distance **or** speed in the closing direction. A fast short flick must count.
- A flick back means "stay". A finger that rested before lifting has speed 0.
- Choosing between several stops: take the one nearest to where the throw would end, not where the finger lifted.
- A gesture cancelled by the system is not a release: go back to rest.
- Not far enough: return at once with the same spring.
- A little overshoot is fine after a throw, none after a button.
- It must be possible to catch it on the way. Read the position on screen now, not the target.

## Values in the apps

| What | Closes when | Where |
| --- | --- | --- |
| Sheet | pulled 25 % of its height, or faster than 700 pt/s | `sheetCloseShare`, `sheetFlick` in `Parts/PartsTheme.swift` and `parts/PartsTheme.kt` |
| Sheet release | spring stiffness 280, damping 32, with the finger's speed | `SwiftlySheetPhysics` in `Parts/Sheet.swift` and `parts/Sheet.kt` |
| Sheet past its end | resistance 0.55, the scroll view formula | `sheetRubber`, `SwiftlySheetPhysics.rubber` |
| Player menu | 90 pt, or a fast swipe down | `Parts/PlayerSheet.swift`, `parts/PlayerSheet.kt` |

Swift paths start at `Packages/SwiftlyDesign/Sources/SwiftlyDesign/`, Kotlin paths at `Android/design/src/main/java/de/paulherter/swiftly/design/`.

- Rust desktop: page swipe back in `crates/swiftly-ui/src/nav.rs`; springs with speed in `crates/swiftly-motion/src/spring.rs`.
- Web: use pointer events with pointer capture, set `touch-action` for the axis you own, and treat `pointercancel` as cancel. Write `transform` on the dragged element. Turn its transition off while the finger is down.

## Hold to confirm

Fill linearly while holding, because time passes linearly. On early release go back quickly. Run the action from a timer that starts with the press, not from the end of the animation. Sliding off cancels.

## Reduce Motion

Tracking stays. After release use the short calm timing, without overshoot.

## Check

Use a real touch device. Try: slow and far, fast and short, far and then back, grab while closing, second finger, start on a button, start on a scrolled list.
