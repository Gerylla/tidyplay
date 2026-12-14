# tidyplay

**English** · [Deutsch](README.de.md)

**Double-click, play, done. Nothing left running afterwards.**

tidyplay runs Windows games **and other Windows programs** on Linux. Double-click an installer or an `.exe`, use it, and when you quit, every leftover Wine process is gone.

<p align="center">
  <img src="docs/screenshots/en/tray.png" alt="Tray menu showing World of Warcraft and Battle.net with separate memory use">
</p>

It uses Proton through [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) and takes care of everything around it:

- **Not just games.** Anything that runs under Proton works: launchers, learning software, small tools.
- **Double-click to install or play.** Installed programs show up in your start menu with name and icon.
- **One folder per program**, created automatically. Patches and DLCs can go into an existing game.
- **Cleans up for real.** Each game runs in its own systemd scope. Whatever is left when you quit (`wineserver`, `services.exe`, launcher services) is ended.
- **Start window**, so you see that something is happening.
- **Tray icon while something runs**: play time, memory, quit. Start a game from a launcher such as Battle.net and the icon switches to that game, shows both separately, and can quit just the game.
- **Uninstall with a right-click** in the start menu, and keep your saves if you like.
- **Speaks English and German.** It follows your system language.
- **No background process.** No game running means no tidyplay running.

| Double-click to install | See that it is starting | Right-click to uninstall |
|:---:|:---:|:---:|
| <img src="docs/screenshots/en/ask.png" alt="Window asking whether to install a program" width="300"> | <img src="docs/screenshots/en/splash.png" alt="Start window with progress bar" width="300"> | <img src="docs/screenshots/en/uninstall.png" alt="Start menu entry with an uninstall option" width="300"> |

> **Early version.** Developed and tested on CachyOS with KDE Plasma. Please open an issue if something does not work on your system.

## Install

You need a 64-bit PC and up-to-date graphics drivers. Everything else is included or downloaded on the first start, which needs about 2.5 GB of disk space.

**Fedora**

```sh
sudo dnf install https://github.com/Gerylla/tidyplay/releases/latest/download/tidyplay.x86_64.rpm
tidyplay setup
```

**All other distributions** (Arch, CachyOS, Ubuntu, Debian, openSUSE, Bazzite …)

```sh
curl -fL https://github.com/Gerylla/tidyplay/releases/latest/download/tidyplay-linux-x86_64.tar.gz | tar xz
./tidyplay/tidyplay setup
```

`setup` makes tidyplay the default program for `.exe` files and checks your system. The second way also copies it to `~/.local/bin`; you can delete the `tidyplay` folder afterwards. To update, run the same commands again.

Optional: the packages `gamemode` and `mangohud`.

<details>
<summary><b>Build it yourself</b></summary>

| System | Required packages |
|---|---|
| Arch, CachyOS, Manjaro | `sudo pacman -S --needed umu-launcher rust gcc fontconfig git` |
| Fedora | `sudo dnf install cargo gcc fontconfig-devel git` |
| Ubuntu 26.04, Debian 13 | `sudo apt-get install rustup gcc pkg-config libfontconfig-dev git && rustup default stable` |
| openSUSE Tumbleweed | `sudo zypper install cargo gcc fontconfig-devel git` |

```sh
git clone https://github.com/Gerylla/tidyplay.git
cd tidyplay
cargo build --release
./target/release/tidyplay setup
```

If your system has no `umu-launcher` package, get `umu-run` from its [releases](https://github.com/Open-Wine-Components/umu-launcher/releases) (`zipapp`) and put it into `~/.local/bin`.

</details>

## Use

| What | How |
|---|---|
| Install a game | Double-click `setup.exe` |
| Play | Start menu, or double-click the `.exe` |
| Install a patch or DLC | Double-click it and choose the second option, or `tidyplay run --in <id> patch.exe` |
| See what is running | Tray icon, or `tidyplay status` |
| Quit cleanly | Tray icon, or `tidyplay stop <id>` (without an id: everything) |
| Quit the game but keep the launcher | Tray icon, or `tidyplay stop <id> --game` |
| Quit immediately, without saving | `tidyplay stop <id> --force` |
| List games and sizes | `tidyplay list` |
| Settings for one game | `tidyplay config <id>` |
| Uninstall | Right-click the start menu entry, or `tidyplay uninstall <id>` |
| Check your system | `tidyplay doctor` |

## Good to know

- **Not a sandbox.** Windows programs can access your files. Only open what you trust.
- **Uninstalling deletes the whole game folder.** For a launcher such as Battle.net, that includes every game installed through it. "Keep saves" keeps documents, saved games and AppData, but not files a game stores in its own program folder.
- **Not every program works.** Software that needs its own Windows drivers will not run, and large suites such as Microsoft Office or Adobe often cause trouble.
- Games that block Proton, for example through kernel anti-cheat, will not work here either. See [ProtonDB](https://www.protondb.com).
- On GNOME, the tray icon needs an AppIndicator extension.

To choose the language yourself, put `language = "en"` or `language = "de"` in `~/.config/tidyplay/config.toml`. Start menu entries always follow the system language.

All other settings, file locations and how the cleanup works are described in the [German README](README.de.md).

## License

Either [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your option.

The release packages include [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher), unmodified, under the GPL-3.0.

The windows (`tidyplay-ui`) are made with Slint, used under the [Slint Royalty-free License](https://slint.dev/terms-and-conditions#royalty-free).

<a href="https://slint.dev"><img src="docs/made-with-slint.png" alt="Made with Slint" width="160"></a>
