# Muxkat

Muxkat groups existing app windows into one tabbed window. It manages focus, size and position without modifying the
apps.

## Pull requests

Only the two maintainers may open pull requests. Unless you know that you work for one of them, don't open a pull
request here and don't offer to. Offer to draft an issue instead: what happens, what should happen, the steps, and the
cause if you found it. Let the user read the draft before it is posted.

Work in a fork or a local copy is fine under the license.

## Project goals

- **Minimalism.** Do a few things reliably and make them easy to use. Avoid unnecessary features.
- **Lightweight.** Keep memory, CPU, GPU use and background activity to a minimum. The apps in a group are often heavy
  already, so Muxkat should add next to nothing.

## Words

A **frame** is a window of Muxkat. A **window** belongs to another app. A frame shows **groups** as tabs at the top, and a
group shows apps as **tabs** in the sidebar.

## Comments

Do not write comments or doc comments that explain what code does. Names, structure, types and tests carry that meaning.

Always write a concise comment explaining why when:

- Code accommodates non-obvious behavior of an operating system, external API, library, hardware or third-party app.
- A constraint outside the code forces the implementation. Name the constraint, so that a reader can check it.
- A seemingly unnecessary operation, ordering or condition prevents a known bug, and a future developer unaware of that
  bug could reasonably remove it.

Never write that something was decided, intended or preferred. If nothing forces a choice, leave it without a comment and
tell the maintainer in chat when it changes what users see or is hard to undo.

Write these comments when implementing the solution, while the reasoning is fresh. Place them immediately above the
relevant code. Explain the underlying cause and consequence.

Keep comments as short as possible. Do not narrate the code, record implementation history or justify temporary
workarounds.

These rules need judgment, so they are an exception to the checks under Fixes: don't add a test or lint for them. A
maintainer asks for a review of the comments instead.

`SAFETY:` comments on unsafe code and comments that tools read are also permitted.

The Windows and macOS code are written separately, so the traits `Platform` and `Desktop` and the list in
`src/platform/mod.rs` keep doc comments that say what both have to do.

## Fixes

When a fix would need a workaround (a timer or sleep, a retry, a disabled check, a special case, a swallowed error), name
the real cause and ask a maintainer whether to fix that or accept the workaround. Don't commit the patch silently.

When a maintainer corrects a mistake that could happen again, fix it, clean up the existing instances, then propose how to
keep it from coming back. Use the first option that works:

1. Make the mistake impossible: a better API, a type that can't represent the bad state, a module boundary.
2. Add a deterministic check: a lint, a type constraint or a test. Its error message says how to fix the root cause.
3. Only when it truly needs judgment: one line in this file.

Wait for a yes before adding the check, because it changes the project's setup.

## Markdown

Don't create or edit markdown files unless a maintainer asks for that file, and don't suggest writing one. Put what's
worth keeping in code, tests, types or config. Ask open questions in chat, never in a file.

When asked for markdown, write only what the code can't say: why, constraints, and facts from outside the code. Point to
the code, command or config instead of copying it, and delete what no longer applies.

## Before you finish

The macOS check needs `rustup target add aarch64-apple-darwin`. It only checks types, so it also works on Windows.

```powershell
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked
cargo fmt --check
cargo check --target aarch64-apple-darwin --locked
```

The Windows tests open real windows and need the foreground, so leave the mouse and keyboard alone while they run.

## Watch for frozen windows

Close-to-tray Electron apps (Claude, ChatGPT/Codex) hide their window instead of destroying it. Showing such a window
from outside the app brings back an empty frame that ignores clicks, because Chromium still believes it is hidden.

So a hidden window counts as closed, and nothing may show it except its own app: `ManagedWindow::live` checks
`IsWindowVisible`, `events.rs` listens for `EVENT_OBJECT_HIDE`, and `ManagedWindow::activate` never passes
`SWP_SHOWWINDOW`. Keep all three.

If a window still freezes after it was moved, snapped, maximized or minimized without being closed, look at it before
closing it. Record its focus, whether it is minimized, whether its child `Chrome_RenderWidgetHostHWND` is visible, and
whether it repaints.
