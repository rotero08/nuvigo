#!/usr/bin/env bash
# Builds agent.jar. Needs a JDK 24 or newer: $JAVA_HOME, or one unpacked in .toolchain/jdk.
set -euo pipefail
cd "$(dirname "$0")"
for jdk in "${JAVA_HOME:-}" ../.toolchain/jdk; do
  if [ -n "$jdk" ] && [ -x "$jdk/bin/javac" ]; then break; fi
  jdk=""
done
bin=${jdk:+$jdk/bin/}
rm -rf build
mkdir -p build/classes
"${bin}javac" --release 24 -Xlint:all,-options,-restricted -Werror -d build/classes src/nuviomemento/agent/*.java
"${bin}jar" --create --file build/agent.jar --manifest manifest.mf --date 2026-01-01T00:00:00Z -C build/classes .
echo "agent/build/agent.jar"
