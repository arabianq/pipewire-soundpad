#!/usr/bin/env bash
# Requires rsvg-convert (librsvg) and ImageMagick 7.
set -euo pipefail

cd "$(dirname "$0")/../pwsp-gui/assets"
for size in 16 22 24 32 48 64 96 128 256 512; do
    dir="hicolor/${size}x${size}/apps"
    mkdir -p "$dir"
    rsvg-convert -w "$size" -h "$size" hicolor/scalable/apps/ru.arabianq.pwsp.svg -o "$dir/ru.arabianq.pwsp.png"
done

magick hicolor/{16x16,32x32,48x48,64x64}/apps/ru.arabianq.pwsp.png favicon.ico
