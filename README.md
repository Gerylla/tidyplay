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

> **Early version.** Developed and tested on CachyOS with KDE Plasma. Building also works on Fedora 44. The commands for the other systems below are untested, so please open an issue if something is missing.

## Install

**1. Install the requirements** for your system. tidyplay needs [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher), the rest is for building it.

### Arch, CachyOS, Manjaro, EndeavourOS

```sh
sudo pacman -S --needed umu-launcher rust gcc fontconfig git
```

### Fedora

```sh
sudo dnf install https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/umu-launcher-1.4.4.fc$(rpm -E %fedora).x86_64.rpm
sudo dnf install cargo gcc fontconfig-devel git
```

### Ubuntu 26.04 and systems based on it

```sh
curl -fLO https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/python3-umu-launcher_1.4.4-1_amd64_ubuntu-resolute.deb
curl -fLO https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/umu-launcher_1.4.4-1_all_ubuntu-resolute.deb
sudo apt-get install ./python3-umu-launcher_*.deb ./umu-launcher_*.deb
sudo apt-get install rustup gcc pkg-config libfontconfig-dev git
rustup default stable
```

### Debian 13

```sh
curl -fLO https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/python3-umu-launcher_1.4.4-1_amd64_debian-13.deb
curl -fLO https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/umu-launcher_1.4.4-1_all_debian-13.deb
sudo apt-get install ./python3-umu-launcher_*.deb ./umu-launcher_*.deb
sudo apt-get install rustup gcc pkg-config libfontconfig-dev git
rustup default stable
```

### openSUSE Tumbleweed

```sh
sudo zypper addrepo https://download.opensuse.org/repositories/games/openSUSE_Tumbleweed/games.repo
sudo zypper install umu-launcher cargo gcc fontconfig-devel git
```

Optional on every system: the packages `gamemode` and `mangohud`.

**2. Build and set up tidyplay**, the same everywhere:

```sh
git clone https://github.com/Gerylla/tidyplay.git
cd tidyplay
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

The windows (`tidyplay-ui`) are made with [Slint](https://slint.dev), used under the [Slint Royalty-free License](https://slint.dev/terms-and-conditions#royalty-free).
