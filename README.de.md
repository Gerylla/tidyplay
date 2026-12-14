# tidyplay

[English](README.md) · **Deutsch**

Windows-Spiele **und andere Windows-Programme** unter Linux starten – schlank, ohne Launcher-Oberfläche und **ohne Reste im RAM**.

<p align="center">
  <img src="docs/screenshots/de/tray.png" alt="Menü in der Kontrollleiste mit World of Warcraft und Battle.net, RAM getrennt angezeigt">
</p>

tidyplay nutzt Proton (über [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher)) als Motor, kümmert sich aber selbst um alles drumherum:

- **Nicht nur Spiele:** Auch andere Programme gehen, solange sie unter Proton laufen – Launcher, Lernsoftware, kleine Werkzeuge.
- **Doppelklick genügt** – auf einen Installer oder eine Spiel-`.exe` im Dateimanager.
- **Installierte Spiele landen automatisch im Startmenü**, mit Icon und Namen.
- **Eigener Prefix pro Spiel**, automatisch angelegt. Installer und Spiel teilen sich ihn.
- **Garantiertes Aufräumen:** Jedes Spiel läuft in einer eigenen cgroup. Nach dem Beenden wird alles abgeräumt, was übrig bleibt (`wineserver`, `services.exe`, Crash-Handler …).
- **RAM-Statistik** nach jedem Spiel: Spielzeit, RAM-Spitze, aufgeräumte Reste.
- **Startfenster:** zeigt sofort, dass etwas passiert, und verschwindet, sobald das Spiel da ist.
- **Symbol in der Kontrollleiste**, solange ein Programm läuft: Laufzeit, RAM, Beenden. Startest du ein Spiel aus einem Launcher wie Battle.net, zeigt es das Spiel, beide RAM-Werte einzeln und kann nur das Spiel beenden.
- **Deutsch und Englisch:** richtet sich nach der Systemsprache.
- **Kein Hintergrundprozess:** Läuft kein Spiel, läuft auch tidyplay nicht.
- Automatisch an, wenn verfügbar: **proton-cachyos**, **NTSync**, **GameMode**.

| Doppelklick zum Installieren | Sehen, dass es startet | Rechtsklick zum Deinstallieren |
|:---:|:---:|:---:|
| <img src="docs/screenshots/de/ask.png" alt="Frage, ob ein Programm installiert werden soll" width="300"> | <img src="docs/screenshots/de/splash.png" alt="Startfenster mit Fortschrittsbalken" width="300"> | <img src="docs/screenshots/de/uninstall.png" alt="Startmenü-Eintrag mit Deinstallieren" width="300"> |

## Installation

> **Frühe Version.** Entwickelt und getestet unter CachyOS mit KDE Plasma. Unter Fedora 44 lässt es sich ebenfalls bauen. Die Befehle für die anderen Systeme sind ungetestet – wenn etwas fehlt, melde es gerne.

**1. Voraussetzungen installieren**, je nach System. tidyplay braucht den [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher), der Rest ist zum Bauen.

### Arch, CachyOS, Manjaro, EndeavourOS

```sh
sudo pacman -S --needed umu-launcher rust gcc fontconfig git
```

### Fedora

```sh
sudo dnf install https://github.com/Open-Wine-Components/umu-launcher/releases/download/1.4.4/umu-launcher-1.4.4.fc$(rpm -E %fedora).x86_64.rpm
sudo dnf install cargo gcc fontconfig-devel git
```

### Ubuntu 26.04 und darauf basierende Systeme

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

Auf jedem System optional: die Pakete `gamemode` und `mangohud`.

**2. tidyplay bauen und einrichten**, überall gleich:

```sh
git clone https://github.com/Gerylla/tidyplay.git
cd tidyplay
cargo build --release
./target/release/tidyplay setup
```

Gebaut werden zwei Programme: `tidyplay` und die optionalen Fenster `tidyplay-ui`. Ohne `tidyplay-ui` funktioniert alles weiter, dann nur mit Benachrichtigungen.

`tidyplay setup` kopiert beide nach `~/.local/bin`, macht tidyplay zum Standardprogramm für `.exe`-Dateien und prüft das System.

## Benutzung

| Was | Wie |
|---|---|
| Spiel installieren | Doppelklick auf `setup.exe` – danach steht das Spiel im Startmenü |
| Spiel starten | Startmenü, Doppelklick auf die `.exe` oder `tidyplay spiel.exe` |
| Was läuft gerade? | `tidyplay status` |
| Patch oder DLC installieren | Doppelklick und „Gehört zu etwas Vorhandenem“ wählen, oder `tidyplay run --in <spiel-id> patch.exe` |
| Sauber beenden (Spiel darf speichern) | `tidyplay stop [spiel-id]` |
| Nur das Spiel beenden, Launcher bleibt offen | `tidyplay stop <spiel-id> --game` |
| Sofort beenden | `tidyplay stop [spiel-id] --force` |
| Spiele & Speicherplatz | `tidyplay list` |
| Einstellungen für ein Spiel | `tidyplay config <spiel-id>` |
| Spiel deinstallieren | Rechtsklick auf den Startmenü-Eintrag → „Deinstallieren …“, oder `tidyplay uninstall <spiel-id>` (im Terminal: `tidyplay remove <spiel-id>`) |
| Systemcheck | `tidyplay doctor` |

## Wie das Aufräumen funktioniert

1. tidyplay startet das Spiel über `systemd-run --user --scope`. Dadurch landet jeder Prozess des Spiels – auch Wine-Dienste, die sich vom Terminal lösen – in einer eigenen cgroup.
2. tidyplay wartet, solange noch ein echter Spielprozess läuft – auch wenn ein Launcher das Spiel startet und sich selbst beendet. Hält nach dem Spiel nur noch ein Hilfsdienst Proton offen (z.B. `Agent.exe` von Battle.net), wird nach 15 Sekunden aufgeräumt. Die Dienste von Battle.net, Epic, EA, Ubisoft und GOG kennt tidyplay schon.
3. Laufen nur noch Wine-/Proton-Hilfsprozesse, bekommen sie 5 Sekunden, um sich sauber zu beenden (Spielstände!). Danach wird die cgroup per `cgroup.kill` komplett beendet.

Ohne systemd gibt es einen Fallback über Prozessgruppe und `WINEPREFIX`.

## Einstellungen (alles optional)

`~/.config/tidyplay/config.toml` gilt für alle Spiele, `~/.config/tidyplay/games/<id>.toml` nur für eines:

```toml
proton = "GE-Proton"          # oder "proton-cachyos", Ordnername, Pfad
umu_id = "umu-1091500"        # spielspezifische Fixes aus der umu-Datenbank
store = "gog"
args = ["-skipintro"]
mangohud = true
memory_high = "12G"           # weiche RAM-Grenze für dieses Spiel
cleanup_also = ["Dienst.exe"]  # weitere Hilfsdienste, die nicht als laufendes Spiel zählen

[env]
DXVK_HUD = "fps"
```

Die Sprache lässt sich mit `language = "de"` oder `language = "en"` festlegen, nur in der `config.toml`. Einträge im Startmenü richten sich immer nach dem System.

## Dateien

| Pfad | Inhalt |
|---|---|
| `~/.local/share/tidyplay/prefixes/` | ein Prefix pro Spiel |
| `~/.local/share/tidyplay/icons/` | extrahierte Spiel-Icons |
| `~/.local/share/tidyplay/saves/` | behaltene Spielstände deinstallierter Spiele |
| `~/.local/state/tidyplay/logs/` | Log des letzten Starts pro Spiel |
| `~/.config/tidyplay/` | Einstellungen |

## Grenzen

tidyplay läuft mit allem, was unter Proton läuft. Programme, die eigene Windows-Treiber brauchen, gehen nicht, und große Pakete wie Microsoft Office oder Adobe machen oft Probleme. Spiele, die Proton grundsätzlich blockieren (z.B. Kernel-Anti-Cheat ohne Linux-Freigabe), laufen auch mit tidyplay nicht. Wie ein Spiel unter Proton läuft, zeigt [ProtonDB](https://www.protondb.com).

## Lizenz

Wahlweise [MIT](LICENSE-MIT) oder [Apache 2.0](LICENSE-APACHE).

Die Fenster (`tidyplay-ui`) sind mit [Slint](https://slint.dev) gebaut, genutzt unter der [Slint Royalty-free License](https://slint.dev/terms-and-conditions#royalty-free).
