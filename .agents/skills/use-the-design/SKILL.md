---
name: use-the-design
description: Build or change anything visible in Swiftly from the shared components, tokens and page frames, so it looks like the rest of the app. Use for every new or changed page, row, tile, button, sheet, menu, icon, color, spacing or text style, and when something looks wrong, too big or not consistent.
---

# Use the design

The goal: nobody can tell which page came from outside. The language is in [DESIGN.md](../../../DESIGN.md), the parts are in [COMPONENTS.md](../../../COMPONENTS.md). Read sections 1 to 6 and 13 of DESIGN.md once, the rest when you need it.

## 1. Look before you build

1. Find the page that is most like yours, on the system you work on (table in `.agents/skills/every-device/SKILL.md`). **Run it and look at it.** Take a picture; you need it for the comparison at the end.
2. Read that file from top to bottom. Your page will have the same frame, the same components, the same order.

## 2. Name the parts first

Write this list before the first line of code, one line for each thing on the page:

```
page frame        → the frame the neighbour uses
group of settings → the shared group, heading only if there are several groups
on/off            → the shared row with a switch
```

Search COMPONENTS.md for each one: `grep -i "switch" COMPONENTS.md`. Then:

- **It fits:** use it, with its own modes and parameters.
- **It almost fits:** add a mode or a parameter to the component itself, on every system, and leave the existing uses unchanged.
- **Nothing fits:** think again about whether the page needs it. If yes, build it as a shared component next to the others, and explain it in the pull request.

Never copy a component into a page to change it there. Never use the system's own switch, menu, alert, search field, tab bar or spinner.

## 3. Values have names

Every color, size, corner, distance, text style and animation has a name in the token files (paths in COMPONENTS.md). Choose by **job**, not by number: a card's corner is the corner of cards, even when another name has the same value.

The accent color is the person's choice: take it from the theme, never the turquoise value.

## 4. All states, all words

- Loading, content, empty, error, offline: all with the shared status page and placeholders.
- Texts come from `translations/`. Short, no explaining line. DESIGN.md section 10.
- Think of the longest and the missing text while you build, not afterwards.

## 5. Check

1. `./dev check`. It names the token or component for every finding.
2. Put your picture **next to the neighbour's**: same margins, same row height, same text sizes, same corner, same icon size? Fix every difference you cannot give a reason for.
3. Try a long title, large text, and another look.
4. `.agents/skills/break-the-ui/SKILL.md` before you call it finished.
5. Repeat on the other systems you can run.

## Often wrong

| | |
|---|---|
| A line of help under a switch | Remove it. Find a better title. |
| An icon where the neighbours have none, or none where they have one | Do what the neighbours do. |
| A heading over the only group on the page | Remove it. The page title is enough. |
| A new background, border or shadow | The frame and the component already have what is needed. |
| The main button in the accent color | It is white. |
| Your own animation | Take a named one: `.agents/skills/motion/SKILL.md`. |
