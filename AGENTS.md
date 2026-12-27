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
