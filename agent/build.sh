#!/usr/bin/env bash
# usage: JDK=/path/to/jdk KILN_HOME=/path/to/kiln/data ./build.sh
set -euo pipefail

cd "$(dirname "$0")"
JDK=${JDK:-$HOME/.jdks/temurin-25}
HOME_DIR=${KILN_HOME:-$HOME/.local/share/kiln}
ASM=$(find -L "$HOME_DIR/libraries/org/ow2/asm/asm" -name 'asm-9.*.jar' | sort -V | tail -1)
OUT=build
rm -rf $OUT && mkdir -p $OUT/core

"$JDK/bin/javac" --release 8 -nowarn -cp "$ASM" -d $OUT/core $(find src -name '*.java')
mkdir -p $OUT/core/kiln/fonts
cp ../app/assets/fonts/inter-*.ttf $OUT/core/kiln/fonts/

printf 'Manifest-Version: 1.0\nPremain-Class: kiln.agent.Agent\nCan-Redefine-Classes: false\n' > $OUT/manifest.txt
"$JDK/bin/jar" --create --file ../app/assets/kiln-agent.jar --manifest $OUT/manifest.txt -C $OUT/core .
cp "$ASM" ../app/assets/asm.jar
echo "built app/assets/kiln-agent.jar ($(basename "$ASM"))"
