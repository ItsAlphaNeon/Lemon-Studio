#!/usr/bin/env bash
# Copyright (C) 2026 ItsAlphaNeon
# SPDX-License-Identifier: GPL-3.0-or-later
# This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

# Builds Lemon Studio's Windows installers (docs/installers.md): the .msi (Package.wxs, UI.wxs) and the setup .exe
# that runs it (Bundle.wxs, theme.xml). Needs WiX 6.0.2 and its Util and BootstrapperApplications extensions:
#
#   dotnet tool install --global wix --version 6.0.2
#   wix extension add -g WixToolset.Util.wixext/6.0.2 WixToolset.BootstrapperApplications.wixext/6.0.2
#
# (WiX 7 asks for its maintainers' licence to be accepted; 6.0.2 doesn't.) The art is tools/package/art.py's, kept in
# the repository.
#
#   build.sh <program.exe> <version> <stable|nightly> <plugins> <out>
#
# <plugins> holds VST3/ and CLAP/ (the release workflow's plugins folder). Writes <out>/LemonStudio.msi and
# <out>/LemonStudio-Setup.exe (a nightly's: LemonStudioNightly.msi, LemonStudioNightly-Setup.exe).
set -euo pipefail

if [ $# -ne 5 ]; then
  echo "usage: $0 <program.exe> <version> <stable|nightly> <plugins> <out>" >&2
  exit 2
fi
program=$1 version=$2 channel=$3 plugins=$4 out=$5
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)

case "$channel" in
  stable) base=LemonStudio icon="$root/crates/os-app/assets/lemonstudio.ico" ;;
  nightly) base=LemonStudioNightly icon="$root/crates/os-app/assets/lemonstudio-nightly.ico" ;;
  *) echo "channel must be stable or nightly, not $channel" >&2; exit 2 ;;
esac

# Windows Installer compares the first three numbers of a version, each at most 255.255.65535. A tagged release's
# version (0.1.0) is one as it is. A nightly's YEAR.MONTH.DAY.N becomes YY.MONTH.(DAY*100+N): 2026.11.29.1 is
# 26.11.2901, so each nightly's is higher than the one before (N stays under 100).
if [ "$channel" = nightly ]; then
  IFS=. read -r y m d n <<<"$version"
  if [ -z "${n:-}" ] || [ "$n" -ge 100 ]; then
    echo "a nightly's version is YEAR.MONTH.DAY.N with N under 100, not $version" >&2
    exit 2
  fi
  msiversion="$((y % 100)).$((10#$m)).$((10#$d * 100 + n))"
else
  msiversion=${version%%[-+]*}
fi

# Absolute paths: WiX reads a relative one from the .wxs file's folder, not this one's, and harvests nothing from a
# folder it doesn't find (a warning only, and an installer with no plugins in it).
program="$(cd "$(dirname "$program")" && pwd)/$(basename "$program")"
plugins=$(cd "$plugins" && pwd)
for kind in VST3 CLAP; do
  if [ -z "$(ls -A "$plugins/$kind" 2>/dev/null)" ]; then
    echo "no $kind plugins in $plugins/$kind" >&2
    exit 2
  fi
done

# One of the CLAP plugins, which the installers look for to tell whether Lemon plugins are installed already.
probe=$(cd "$plugins/CLAP" && ls -1 | head -n 1)

# WiX is a Windows program: give it Windows paths.
win() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }

mkdir -p "$out"
out=$(cd "$out" && pwd)
art="$here/art/$channel"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The setup .exe's look. A nightly's card is night blue (art.py's SKY_CARD), and the check boxes and links are drawn on
# it, so their background is that colour; its quieter text is art.py's SKY_DIM and SKY_FAINT, which read better on it
# than Pith's greys. (theme.xml's colours are blue, green, red.)
theme="$here/theme.xml"
if [ "$channel" = nightly ]; then
  sed -e 's/Background="333333"/Background="4e1e18"/g' \
    -e 's/Foreground="a3a3a3"/Foreground="eac8c3"/g' -e 's/Foreground="8a8a8a"/Foreground="cfa39d"/g' \
    "$theme" >"$work/theme.xml"
  theme="$work/theme.xml"
fi

# The program goes in under its own name, LemonStudio(Nightly).exe; Package.wxs names it.
wix build -arch x64 -ext WixToolset.Util.wixext \
  -d Channel="$channel" -d Version="$version" -d MsiVersion="$msiversion" \
  -d ProgramFile="$(win "$program")" -d Plugins="$(win "$plugins")" -d Probe="$probe" -d Art="$(win "$art")" -d Icon="$(win "$icon")" \
  -intermediatefolder "$(win "$work/msi")" \
  -o "$(win "$out/$base.msi")" \
  "$(win "$here/Package.wxs")" "$(win "$here/UI.wxs")"

wix build -arch x64 -ext WixToolset.Util.wixext -ext WixToolset.BootstrapperApplications.wixext \
  -d Channel="$channel" -d Version="$version" -d Msi="$(win "$out/$base.msi")" -d Probe="$probe" -d Art="$(win "$art")" -d Icon="$(win "$icon")" -d Theme="$(win "$theme")" \
  -bindpath "$(win "$here")" \
  -intermediatefolder "$(win "$work/exe")" \
  -o "$(win "$out/$base-Setup.exe")" \
  "$(win "$here/Bundle.wxs")"

rm -f "$out/$base.wixpdb" "$out/$base-Setup.wixpdb"
echo "built $out/$base.msi and $out/$base-Setup.exe ($version, as $msiversion for Windows Installer)"
