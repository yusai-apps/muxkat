<p align="center"><img src="assets/muxkat.svg" width="72" alt=""></p>
<h1 align="center">Muxkat</h1>
<p align="center">Put app windows together in one window with tabs.</p>

![Muxkat with three apps in one group](assets/screenshots/group.png)

Muxkat groups the windows of apps you already use. Each app gets a tab in the sidebar, and each group gets a tab at the
top. Move or resize the Muxkat window and its apps move with it.

That is all it does. The apps stay as they are: they aren't embedded or changed, and when you detach one it goes back to
where it was. Muxkat is also small, and it only runs while one of its windows is open.

![Choosing an app to add to a group](assets/screenshots/add-app.png)

## Using it

- **Add an app** lists your open windows and installed apps. An app that isn't running starts when you select its tab.
- **Alt+1** to **Alt+9** switch between the apps of the group you used last, from anywhere. You can change the modifier
  or turn this off in the settings.
- Right-click a tab to detach, move or remove it. Drag a group out to give it its own window.
- Closing the last window quits Muxkat and puts every app back.

Muxkat runs on Windows 10 (version 2004) or later. There is also an unfinished macOS prototype.

Muxkat can't group windows of programs that run as administrator, because Windows doesn't let other programs move them.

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

[Privacy policy](PRIVACY.md)
