#!/bin/bash
# Baut die fertigen Pakete nach dist/. Gedacht für Ubuntu 24.04, damit die Programme
# auch auf älteren Systemen laufen (ältere glibc). Braucht: cargo, gcc, pkg-config,
# libfontconfig-dev, rpm, file, curl, python3.
set -euo pipefail
cd "$(dirname "$0")/.."

UMU=1.4.4
UMU_SHA256=eb590691841f7fad3fc3ad8fd5db4ccb87849fe7948e62b28ece7a4ee48cc851
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGET=${CARGO_TARGET_DIR:-target}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

cargo build --release --locked

# umu-launcher unverändert beilegen
GH=https://github.com/Open-Wine-Components/umu-launcher
curl -fsSL "$GH/releases/download/$UMU/umu-launcher-$UMU-zipapp.tar" -o "$WORK/umu.tar"
echo "$UMU_SHA256  $WORK/umu.tar" | sha256sum -c -
tar -C "$WORK" -xf "$WORK/umu.tar"
curl -fsSL "https://raw.githubusercontent.com/Open-Wine-Components/umu-launcher/$UMU/LICENSE" -o "$WORK/LICENSE-umu-launcher"

S="$WORK/tidyplay"
mkdir -p "$S" dist
install -m755 "$TARGET/release/tidyplay" "$TARGET/release/tidyplay-ui" "$WORK/umu/umu-run" "$S/"
install -m644 LICENSE-MIT LICENSE-APACHE README.md README.de.md packaging/tidyplay-open.desktop "$S/"
install -m644 "$WORK/LICENSE-umu-launcher" "$S/"
python3 packaging/licenses.py > "$S/LICENSES-THIRD-PARTY.txt"
cat > "$S/NOTICE" <<EOF
umu-run is umu-launcher $UMU, unmodified, licensed under the GPL-3.0 (LICENSE-umu-launcher).
Source code: $GH/tree/$UMU

tidyplay-ui is made with Slint (https://slint.dev), Slint Royalty-free License 2.0.
EOF

tar -C "$WORK" --owner=0 --group=0 -czf dist/tidyplay-linux-x86_64.tar.gz tidyplay
rpmbuild -bb --quiet --define "_topdir $WORK/rpm" --define "stage $S" --define "ver $VERSION" packaging/tidyplay.spec
cp "$WORK"/rpm/RPMS/x86_64/tidyplay-*.rpm dist/tidyplay.x86_64.rpm
(cd dist && sha256sum tidyplay-linux-x86_64.tar.gz tidyplay.x86_64.rpm > SHA256SUMS && cat SHA256SUMS)
