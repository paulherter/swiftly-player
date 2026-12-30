# TV focus

Applies to Apple TV and Android TV. Focus is the pointer of the TV: it moves dozens of times a minute, so it must be obvious and out of the way.

## The look

Two kinds, never mixed:

| Focused thing | What changes | Size |
| --- | --- | --- |
| Button, chip, tab, row, menu entry, key | turns white at 88 % with dark text | stays the same |
| Picture: poster, tile | grows, fine light edge | 1.1 |
| Person picture in the profile picker | grows | 1.06 |

- White surface and text color switch **at once, without a fade**. Half-way both are grey on grey, which looks like a dark flash. Only the size glides.
- White means focus. The chosen but not focused entry uses a quieter surface.
- No tilt, no moving shine, no bounce, no stagger. They pull the eye on every step.
- Leave room around growing tiles, so a row does not cut them off.

## The timing

- `motion.tv-focus`, response 0.14, no overshoot. Under Reduce Motion 0.10.
- With Reduce Motion the focused thing stays just as recognisable; only the change is shorter.

## The remote never waits

- Every press moves focus from where it is now. Ten quick presses, ten steps. A held key repeats.
- No animation may block, delay or swallow a press, and loading must not take focus away.
- Something is always focused. When the focused item disappears, focus goes to its neighbour.
- Coming back to a page returns to the item that was left. Closing a menu returns to the button that opened it.
- Back closes the top layer first, also while it is still opening.
- A long press opens the menu and does not also trigger the normal action on release.

## Where it is in the code

- Apple TV: `Packages/SwiftlyDesign/Sources/SwiftlyDesign/Parts/PartsTheme.swift` (`tvFocusWhite`, `tvButtonFocusScale`), `Parts/Tile.swift` (`tvFocusScale`), `Parts/TVLook.swift` (`personFocus`), role `SwiftlyMotion.focus`.
- Android TV pages: `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvStyle.kt` (`FocusArea`, `TvTheme`). Use `magnifier = TvTheme.focusPillMagnifier` for everything that turns white, `TvTheme.focusMagnifierTile` for tiles, `TvTheme.focusWhite` for the surface.
- Shared numbers of both TVs: `Werkzeuge/tv-spec.json`; `Werkzeuge/gen-tv-spec.sh --check` reports drift.
- Android TV lays out in dp at half the Apple TV points (`tvDp`). Scales and seconds are not halved.

## Check

With D-pad only, no mouse and no touch: cross a row quickly, hold a direction, open and close a menu, go back, repeat with Reduce Motion. Record it and step through one focus move: no grey flash, no frame without focus.
