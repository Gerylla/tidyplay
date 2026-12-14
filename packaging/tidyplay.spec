# Packt die schon gebauten Programme, siehe build.sh
%global debug_package %{nil}
%global __brp_mangle_shebangs %{nil}
%global _build_id_links none

Name:           tidyplay
Version:        %{ver}
Release:        1
Summary:        Runs Windows games and programs through Proton and leaves nothing behind
License:        (MIT OR Apache-2.0) AND GPL-3.0-only
URL:            https://github.com/Gerylla/tidyplay
Requires:       python3
Requires:       xdg-utils
Recommends:     libnotify

%description
tidyplay starts Windows games and programs on Linux through Proton, each in its
own systemd scope, and cleans up everything that is left when you quit.
It includes umu-launcher, which is used unless the system has its own.

%install
install -Dm755 %{stage}/tidyplay %{buildroot}/usr/bin/tidyplay
install -Dm755 %{stage}/tidyplay-ui %{buildroot}/usr/bin/tidyplay-ui
install -Dm755 %{stage}/umu-run %{buildroot}/usr/lib/tidyplay/umu-run
install -Dm644 %{stage}/tidyplay-open.desktop %{buildroot}/usr/share/applications/tidyplay-open.desktop
install -d %{buildroot}/usr/share/licenses/tidyplay
install -m644 %{stage}/LICENSE* %{stage}/NOTICE %{buildroot}/usr/share/licenses/tidyplay/

%files
/usr/bin/tidyplay
/usr/bin/tidyplay-ui
/usr/lib/tidyplay
/usr/share/applications/tidyplay-open.desktop
/usr/share/licenses/tidyplay
