# tidyplay

**English** · [Deutsch](README.de.md)

**Double-click, play, done. Nothing left running afterwards.**

tidyplay runs Windows games on Linux. Double-click an installer or a game's `.exe`, play, and when you quit, every leftover Wine process is gone.

It uses Proton through [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) and takes care of everything around it:

- **Double-click to install or play.** Installed games show up in your start menu with name and icon.
- **One folder per game**, created automatically. Patches and DLCs can go into an existing game.
- **Cleans up for real.** Each game runs in its own systemd scope. Whatever is left when you quit (`wineserver`, `services.exe`, launcher services) is ended.
- **Start window**, so you see that something is happening.
- **Tray icon while a game runs**: play time, memory, quit.
- **Uninstall with a right-click** in the start menu, and keep your saves if you like.
- **No background process.** No game running means no tidyplay running.

> **Early version.** Developed and tested on CachyOS with KDE Plasma. Other distributions should work but are untested. The interface is currently in German only.

## Install

You need `umu-launcher`, a Rust toolchain and a C compiler. On Arch and CachyOS:

```sh
sudo pacman -S umu-launcher rust gcc fontconfig
sudo pacman -S gamemode mangohud     # optional
```

Then, in the project folder:

```sh
cargo build --release
./target/release/tidyplay setup
```

`setup` copies tidyplay to `~/.local/bin`, makes it the default program for `.exe` files and checks your system.

## Use

| What | How |
|---|---|
| Install a game | Double-click `setup.exe` |
| Play | Start menu, or double-click the `.exe` |
| Install a patch or DLC | Double-click it and choose the second option, or `tidyplay run --in <id> patch.exe` |
| See what is running | Tray icon, or `tidyplay status` |
| Quit cleanly | Tray icon, or `tidyplay stop <id>` (without an id: everything) |
| Quit immediately, without saving | `tidyplay stop <id> --force` |
| List games and sizes | `tidyplay list` |
| Settings for one game | `tidyplay config <id>` |
| Uninstall | Right-click the start menu entry, or `tidyplay uninstall <id>` |
| Check your system | `tidyplay doctor` |

## Good to know

- **Not a sandbox.** Windows programs can access your files. Only open what you trust.
- **Uninstalling deletes the whole game folder.** For a launcher such as Battle.net, that includes every game installed through it. "Keep saves" keeps documents, saved games and AppData, but not files a game stores in its own program folder.
- Games that block Proton, for example through kernel anti-cheat, will not work here either. See [ProtonDB](https://www.protondb.com).
- On GNOME, the tray icon needs an AppIndicator extension.

Settings, file locations and how the cleanup works are described in the [German README](README.de.md).

## License

Either [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.

The windows (`tidyplay-ui`) are made with [Slint](https://slint.dev), used under the [Slint Royalty-free License](https://slint.dev/terms-and-conditions#royalty-free).
