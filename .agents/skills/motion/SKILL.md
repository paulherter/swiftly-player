---
name: motion
description: Build, change or review motion in the Swiftly apps (SwiftUI, Jetpack Compose, the Rust desktop UI, TV) and the Swiftly Engine web UI. Decides whether something should move at all, picks one of the named animations instead of new numbers, and covers interruption, exits, press feedback, gestures, stagger, Reduce Motion, TV focus and how to check the result. Use when adding or changing an animation, transition, sheet, menu, press or hover state, drag, swipe or focus effect, when reviewing a change that contains motion, or when something feels slow, jumps, stutters, restarts, ignores taps or is "too much". Trigger words - animate, animation, transition, spring, easing, stagger, gesture, swipe, drag, sheet, focus, haptics, reduce motion, janky, feels off.
---

# Motion

Motion explains what happened. It never makes anyone wait. Work through the steps in order and stop as soon as the answer is "no animation".

Code wins over this text. If a value here differs from the token files, use the token files and correct this skill.

## References

- [values.md](references/values.md): every named animation, its value, its name in Swift, Kotlin, Rust and CSS. Read it before you write motion.
- [gestures.md](references/gestures.md): drag, swipe, sheets, velocity.
- [tv-focus.md](references/tv-focus.md): Apple TV, Android TV, D-pad.
- [review.md](references/review.md): checklist and report format for reviewing motion.

## 1. Should it move?

Name the purpose in one sentence. Valid purposes: show where something came from, show a state, answer a touch, explain, avoid a hard jump, or delight at a rare moment. "Looks nice" is not one.

Then ask how often one person sees it:

| How often | Do |
| --- | --- |
| Hundreds of times a day (shortcuts, seeking, typing) | Nothing moves. The new state is there in the next frame. |
| Dozens of times a day (focus, hover, list navigation) | Very short, small, no overshoot. |
| Now and then (sheet, menu, dialog, notice) | The normal named animation. |
| Rare (first start, thank-you page) | May take longer and be playful. |

Reason: a movement that pleases once costs time on every repeat. When unsure, leave it out.

## 2. Take a named animation

Look for a shared component that already does it. If there is one, use it and write no motion at all. Otherwise pick by meaning:

| What happens | Role |
| --- | --- |
| Finger or button goes down | `instant` |
| It is released | `press` |
| Hover, small highlight, something small closing | `quick` |
| Check mark, on/off state | `toggle` |
| Segment, tab line, chosen item | `select` |
| Content changes in place, a row opens | `standard` |
| A section or inner page opens | `leap`, `section` |
| Something lands in its place | `emphasizedLand` |
| A panel from an edge | `emphasized` |
| A sheet | `sheet` |
| A menu grows from its button | `menu` |
| TV focus | `focus` |

- Never type a duration, curve or spring at the call site. One table keeps all systems alike.
- Need something that no role covers? Say so in the pull request and propose one shared role. Do not add a private number.
- The native numbers are spring responses, not end times. A spring of 0.24 s is visually settled a little later. Do not "correct" that.
- Default springs have damping 1: no overshoot. Overshoot belongs to a throw or a rare moment, because nothing pushed a thing that a button opened.
- Never start from size 0. Start near the final size (0.94 to 0.97) plus opacity, because nothing real appears from a point.
- Menus and popovers grow from the control that opened them. Dialogs stay centered.
- Do not use ease-in for something that enters or answers a touch: it is slowest at the moment people look.

## 3. Make it interruptible

- Change the state on the tap, not when the animation ends. The animation shows the state; it does not decide it.
- Start from where the thing is on screen now, with its current speed. Never jump back to the start.
- No "is animating" lock, no disabled button, no queue. They hide a jump by making the app slower.
- A closing layer lets touches through as soon as it starts to close.
- Cancel old timers on every change, and check the current state before you remove a view.
- Springs and state-driven animations can turn round. Use fixed loops only for spinners and placeholders. On the web use `transition`, not `@keyframes`, for everything that can be reversed.

## 4. Exits

- Leave faster than you arrive: a sheet comes with 0.38 and goes with 0.21. The decision has been made, so get out of the way.
- Leave by the way you came: a sheet from below goes down.
- A group leaves together. No stagger on the way out.
- What leaves gives up its space at once, so its neighbours close the gap while it fades.

## 5. Press feedback

- Down is instant, release uses `press`. Feedback must be there on touch-down, not after the tap.
- Buttons and tiles go to 0.97, wide surfaces give less (0.985), because the edge of a wide thing moves further.
- With a mouse on the Mac things get lighter or darker and do not change size. Use the shared press style, which knows this.
- Hover effects only with a real pointer. Touch must never leave a hover state behind.
- Haptics: only through the shared helper, only for a changed selection, a press that does something, success, or an error the person caused. Same moment as the visual change. None for tab switches.

## 6. Several things at once

- First remove movers. Usually one thing leads and the rest is simply there.
- One entrance per container: if a panel slides in, its content does not also trickle in.
- Move together by default. Overlap only when order means something.
- Stagger only rare entrances, 30 to 80 ms apart, a few items, the rest with the last one. Get shorter gaps or smaller moves towards the end; equal steps feel mechanical.
- Never stagger menus, lists, search results or anything opened often.
- Everything visible can be used at once, also in the middle of a stagger.

## 7. Keyboard and remote never wait

- Keys act on the current state immediately. Ten quick presses give ten steps.
- Focus may glide for a moment, but the next key press must not wait for it.
- Back or Escape closes the top layer, even while it is still opening, and focus returns to what opened it.

## 8. Reduce Motion

Less, not nothing. Replace travel, scale and overshoot by the short `reduced` fade. Keep color, opacity, the press tint and the focus mark.

- A role with Reduce Motion only becomes shorter. **You must also drop the offset or scale yourself**, or use a shared transition that does.
- Dragging stays 1:1 because the person makes that movement. Only the throw calms down.
- Drop all stagger delays.
- Android switches all durations to zero in this mode, so a plain fade cuts. Use the shared helpers listed in values.md.

## 9. Performance

- Animate position, scale, rotation and opacity. Avoid animating width, height, padding or blur radius: they force layout or a costly redraw every frame. Fade a blurred layer instead. A row that folds open is the exception; use the shared fold.
- Do not rebuild a whole page per finger movement or per frame. In Compose read the value in `graphicsLayer {}`, in SwiftUI keep the changing value in the smallest view, on the web write `transform` on the moving element itself.
- Do not start heavy work in the frame in which a movement starts. That frame is the one people notice.
- Look at a release build on a slow device before you call it smooth.

## 10. Look at it

Reading the code is not enough. Do this for every change:

1. Record the screen, once at normal speed and once slowed down (iOS and tvOS Simulator: Debug > Slow Animations; Android: developer options, animator duration scale; browser: the Animations panel).
2. Step through frame by frame. Look for a jump, a flash, a wrong origin, two things that drift apart, an abrupt end.
3. Interrupt it at about a third and two thirds: close while opening, open while closing, press five times quickly. The last press must win.
4. Repeat with Reduce Motion on.
5. Imagine the fiftieth time today. If you would skip it, shorten or remove it.
6. In the pull request write what you looked at and on which devices, and what you could not check.

---

Adapted from Emil Kowalski's skills (MIT, see LICENSE-emil-kowalski.txt), with changes by the Swiftly project; not reviewed or endorsed by him.
