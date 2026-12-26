#!/bin/sh
# Compile et installe Schola Sumeriana pour l'utilisateur courant (Linux).
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}

cargo install --locked --path "$root"
bin=$(command -v schola-sumeriana || echo "${CARGO_HOME:-$HOME/.cargo}/bin/schola-sumeriana")

install -Dm644 "$root/assets/icon.png" \
    "$data/icons/hicolor/256x256/apps/schola-sumeriana.png"
mkdir -p "$data/applications"
# Le chemin complet évite de dépendre du PATH de la session graphique.
sed "s|^Exec=.*|Exec=\"$bin\"|" "$root/packaging/linux/schola-sumeriana.desktop" \
    > "$data/applications/schola-sumeriana.desktop"

echo "Installé : $bin"
echo "Schola Sumeriana apparaît maintenant dans le menu des applications."
