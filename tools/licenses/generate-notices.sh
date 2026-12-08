#!/bin/bash
# Erzeugt THIRD-PARTY-NOTICES.html (Lizenzhinweise aller ausgelieferten Abhängigkeiten).
# Voraussetzung: cargo-about 0.9.3 (cargo install cargo-about --locked --version 0.9.3)
# Aufruf aus dem Projektordner:  bash tools/licenses/generate-notices.sh [pfad/zu/cargo-about]
set -e
ABOUT="${1:-cargo-about}"
"$ABOUT" generate --workspace -c about.toml tools/licenses/about.hbs -o target/notices-auto.html
# Handgeschriebene Hinweise (eingebettete Schriften/Icons) vor </body> einfügen
sed '/<\/body>/,$d' target/notices-auto.html > THIRD-PARTY-NOTICES.html
cat tools/licenses/manual-notices.html >> THIRD-PARTY-NOTICES.html
echo '</body></html>' >> THIRD-PARTY-NOTICES.html
echo "THIRD-PARTY-NOTICES.html erzeugt"
