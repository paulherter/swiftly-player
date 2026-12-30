---
name: add-a-feature
description: Add something new to Swiftly Player - a settings switch, a settings page, a whole page, a row or button, a new text. Gives the order of work, the real files on every system and the tests that belong to it. Use for "I want to build", "add a setting, option, toggle, page or button".
---

# Add a feature

## 1. Is it wanted?

- Look in the open issues and in [ROADMAP.md](../../../ROADMAP.md). A new page or a new behavior without an issue: let the person ask first. A small thing that makes something existing complete is fine.
- **A setting is the last answer, not the first.** Can the app decide it? Then no setting.
- It never makes the server convert video, and it brings no new service.

## 2. Where does it go?

Read from the top; the first line that fits decides.

| Question | Place |
|---|---|
| Can the app decide it correctly by itself? | no setting |
| Is it only about the title that is playing now? | the menu in the player |
| Is it about playing in general? | Playback, in the group "Picture and sound", "Flow" or "In the player" |
| Is it about what the start page shows? | Home screen |
| Is it about how tiles and lists look? | Tiles and lists |
| Is it about the server, the account or sync? | Server and sync |
| Does it turn a whole area of the app on or off, like Live TV or downloads? | Features |
| Do only a few people need it, for a technical reason? | Advanced |

- **Never a new switch on the first page of the profile.** That page leads to other pages. Its group "Features" is only for whole areas, and a new area is agreed in an issue first.
- One switch, one place. Never the same one twice.
- The name says what happens and does not sound like one that exists. No explaining text under it.
- The server cannot do it? Then the row is not there.
- The default is what is right for someone who never opens the settings.

## 3. Plan it in six lines

Show this to the person before you build, in plain words. Nobody there to answer? Go on, and name in the pull request what you decided:

1. What the person using the app sees and does.
2. The closest thing that exists today (page and file). You hide or change something? First find where it is drawn. It may not be there at all.
3. Which shared components it uses (`.agents/skills/use-the-design/SKILL.md`).
4. What the core decides, what the screens draw.
5. Which systems you build, which you can only write or must leave open.
6. What changes for people who do not use it? The right answer is **nothing**: no longer wait, no extra request at every start, nothing more on the screen.

## 4. Build in this order

**Core → texts → one system until it is right → the other systems → tests.** Build and look after each step. One finished system is worth more than six half ones.

### A switch or a choice in the settings

Settings are data in the core: one key, one row. The screens draw it. Follow one that exists, step by step, with all files: [settings-row.md](references/settings-row.md).

### A new settings page

A page that hangs behind a row, with all files on every system: [settings-page.md](references/settings-page.md). Its rows: [settings-row.md](references/settings-row.md).

Two or three rows are usually no page: put them into the group where people look for them. If the person you work for asked for a page, build it and say so in the pull request.

### A new page that is not a setting

1. The closest page in the table of `.agents/skills/every-device/SKILL.md` is your pattern. Same frame, same order in the file.
2. Data comes from a view model in `crates/swiftly-vm` with **one** state: loading, content, empty, error or offline. The screens do not decide anything.
3. The border to Swift and Kotlin is `crates/swiftly-uniffi`: small and typed, like its neighbours.
4. Enter the page in the navigation of each system (last line of the same table).

### A new text

1. Add it to `translations/de/app.json` and `translations/en/app.json`, sorted by key. The key is the German wording. You write no German? Take a sensible key, put English in both and say so in the pull request.
2. Use it with the helper the neighbours use: `LocalizedStringKey` or `String(localized:)` in Swift, `translated` in Kotlin, the translator `t` in Rust.
3. Mark the German text as read (`fill --mark-fresh de "<key>"`), write the generated files, then check them; the commands are in `.agents/skills/build-and-run/SKILL.md`. Red only with `missing` for other languages is fine: write those too, or leave them to the maintainers and say so.

How texts should sound: [DESIGN.md](../../../DESIGN.md), section 10.

## 5. Finish

- `.agents/skills/break-the-ui/SKILL.md` for what can be seen, `.agents/skills/every-device/SKILL.md` for the other systems.
- `./dev check`, then `./dev test`.
- `.agents/skills/review-a-feature/SKILL.md`: someone who did not build it looks at it.
- `.agents/skills/pull-request/SKILL.md`.
