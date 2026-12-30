---
name: review-a-feature
description: A second look at a finished feature in the running app, by a person or an AI tool that did not build it and has not read the builder's report. Finds it, switches it on and off, tries the edge cases, checks that nothing changed for people who do not use it. Use before the pull request of a new feature, or when asked to review, test or try one.
---

# Review a feature

Whoever built it knows where to click and what to forgive. So somebody else looks: a friend, another contributor, or an AI tool in a new conversation. Nobody there? Do it yourself a day later, and say so in the pull request.

**You get two things:** the plan (in `.agents/skills/add-a-feature/SKILL.md`, or the issue) and the running app. Not the builder's report, and not the code until you are done. You change nothing.

Write **pass**, **fail** or **not looked at** for each point, with what you saw.

1. **Find it.** Nobody tells you where it is. More than three clicks, or you looked in the wrong place first: fail.
2. **On, off, start again.** Does it work at once? Is it still set after you closed and opened the app?
3. **Edge cases.** Each one from the plan, one by one. Always: no network, a slow server, a server that cannot do it.
4. **Without it.** Leave it off and compare with the version before the change: the same wait, the same number of requests to the server, nothing new on the screen. Anything worse: fail. `./dev server` prints one line for each request, so you can count them.
5. **After an update.** Start the version before, change some settings, then start the new one with the same data. Every setting is still there.
6. **Every device the plan names,** with a picture. Texts in English, in German (long words) and in Russian (other letters).

Compare 4 and 5 with a second folder that holds the code without the change: `git worktree add ../before main`.

## Say what you found

Failures first: what you did, what you saw, what you expected. Then what passed. Then, word for word, "Not looked at: …".

A fail goes back to the builder. After the fix, look at that point and at point 4 again.
