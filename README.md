<p align="center"><img src="assets/muxkat.svg" width="72" alt=""></p>
<h1 align="center">Muxkat</h1>
<p align="center">Muxkat puts the apps you use together into one window with tabs.</p>

![Reduce window clutter: four separate app windows become one Muxkat window with a tab for each app](assets/screenshots/reduce-clutter.png)

Whether you work with a browser, a chat and an editor, or study with a PDF and your notes, your windows stay together
instead of getting lost behind each other. Move or resize the Muxkat window and its apps follow.

Muxkat works with the apps you already have and doesn't change them. When you close it, every window goes back to where
it was.

## What you can do

![Keep your projects apart: groups named Website, Study and Personal as tabs at the top](assets/screenshots/projects-apart.png)

Give work, study and personal apps their own groups. Drag a group out to give it its own window, for example on a second
screen. Your groups are still there next time.

![Get to the right app faster: Alt+3 selects the third app in the sidebar](assets/screenshots/right-app-faster.png)

Press Alt+1 to Alt+9 from anywhere to switch between the apps of the group you used last. You can change these shortcuts
or turn them off in the settings.

![Bring your favorite apps together: the Add an app screen with a search box and the open windows](assets/screenshots/apps-together.png)

Choose from your open windows and installed apps. An app that isn't running starts when you select its tab. To take one
out again, right-click its tab.

## Good to know

- Muxkat runs on Windows 10 (version 2004) or later. There is also an unfinished macOS prototype.
- Programs that run as administrator can't be added, because Windows doesn't let other programs move their windows.
- Some apps have a minimum or fixed window size and may not fit exactly.
- Muxkat has no accounts, ads or tracking, and it doesn't connect to the internet. See the
  [privacy policy](PRIVACY.md).

## Building it

You need [Rust](https://rustup.rs) and the C++ build tools from the Visual Studio Installer.

```powershell
cargo run --release
```

## Contributing

Bug reports and ideas are welcome as [issues](https://github.com/yusai-apps/muxkat/issues).

Pull requests are only accepted from the two maintainers. Muxkat controls the windows of other programs, so we write
every change ourselves instead of reviewing code from people we don't know. If you already have a fix, describe it in
an issue.

## License

Muxkat is licensed under the [GNU General Public License v3.0](LICENSE). It uses a modified copy of GPUI, in
[vendor/gpui](vendor/gpui), which has its own [Apache 2.0 license](vendor/gpui/LICENSE-APACHE).
