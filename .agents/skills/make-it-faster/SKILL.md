---
name: make-it-faster
description: Find and fix a slow start, a stuttering list, high memory or slow loading in Swiftly, with a measurement before and after. Use when someone says slow, laggy, stutters, janky, drops frames, uses too much memory or battery, or wants to make something faster.
---

# Make it faster

No number, no change. Code that only looks faster often is not.

## 1. Make it measurable

- Say exactly what is slow: which page, which system, which device, how many items, since when.
- Reproduce it with the test server and a large library: `./dev server --mode huge`, a slow connection with `--mode slow` (options in `.agents/skills/break-the-ui/SKILL.md`).
- Measure a **release** build. A debug build is slow for its own reasons.
- Take the number three times and note the middle one.

| System | How |
|---|---|
| Rust core | a test with `std::time::Instant` around the call, run with `cargo test --release` |
| iPhone, iPad, Apple TV, Mac | Instruments: Time Profiler, SwiftUI, Hitches |
| Android, Android TV | Android Studio profiler, or `adb shell dumpsys gfxinfo <package>` |
| Desktop | frame pictures and times: `cargo run --release -p swiftly-desktop -- --help` |
| Browser | the Performance panel |

## 2. Find the cause

Follow the time to the one place that uses it. The usual ones, in this order:

1. **Too many requests**, or one after another where they could run together. Look at the log of the test server.
2. **Pictures larger than shown**, or loaded again although they are in the cache.
3. **Work on the main thread:** reading files, parsing, sorting, measuring text.
4. **The whole page redraws** because one value changes (time, progress, scroll position, focus).
5. **A long list builds every row** and not only the visible ones.
6. **Animated blur or layout.** See section 9 of `.agents/skills/motion/SKILL.md`.

If the cause is in the core, every system gets faster with one fix.

## 3. Change one thing

- Fix the cause; do not hide it behind a delay or a longer animation.
- Keep what people see the same. A cache needs an answer to "when is it wrong?".
- No new dependency for speed without asking first.

## 4. Prove it

- The same measurement, the same data, the same device. Before and after go into the pull request, with the device.
- Add a test that counts instead of timing where you can ("opening the page makes 3 requests"). Tests with milliseconds fail at random.
- No measurable gain: undo it. That is a good result too; write in the issue what you found out.
