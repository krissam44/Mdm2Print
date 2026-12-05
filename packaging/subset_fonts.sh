#!/bin/sh
# Regénère assets/fonts/ : DejaVu Sans / Sans Mono réduites aux caractères utiles.
# Prérequis : pip install fonttools brotli ; DejaVu installée (paquet fonts-dejavu-core).
#   sh packaging/subset_fonts.sh [/usr/share/fonts/truetype/dejavu]
set -e
SRC="${1:-/usr/share/fonts/truetype/dejavu}"
OUT=assets/fonts
BASE="U+0000-017F,U+0192,U+01CD-01DC,U+0218-021B,U+0237,U+02C6-02DD,U+0300-0308,U+030A-030C,U+0327,U+0391-03C9,U+1E9E,U+2000-206F,U+20AC,U+20B9,U+20BD,U+2100-2122,U+2190-2199,U+21D0-21D5,U+2212,U+2215,U+221E,U+2248,U+2260,U+2264,U+2265,U+2022,U+25A0-25CF,U+2610-2612,U+2713-2718,U+FB01-FB02,U+FFFD"
MONO="$BASE,U+2500-259F"
sub() { # police, caractères, fonctions OpenType
    pyftsubset "$SRC/$1.ttf" --unicodes="$2" --layout-features="$3" --no-hinting --output-file="$OUT/$1.ttf"
    pyftsubset "$SRC/$1.ttf" --unicodes="$2" --layout-features="$3" --no-hinting --flavor=woff2 --output-file="$OUT/$1.woff2"
}
for f in DejaVuSans DejaVuSans-Bold; do sub "$f" "$BASE" "kern,liga,ccmp,locl,mark,mkmk"; done
for f in DejaVuSansMono DejaVuSansMono-Bold; do sub "$f" "$MONO" "ccmp,locl,mark,mkmk"; done
ls -l "$OUT"
