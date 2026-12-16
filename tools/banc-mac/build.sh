#!/bin/sh
# Construit le prototype (proto/proto.swift) avec le swiftc des outils de ligne de commande Xcode.
set -e
cd "$(dirname "$0")"
mkdir -p build
swiftc -O -swift-version 5 -suppress-warnings -import-objc-header proto/mpv_min.h -o build/proto proto/proto.swift \
  -framework Cocoa -framework OpenGL -framework Metal -framework QuartzCore \
  -framework AVFoundation -framework CoreMedia -framework CoreVideo -framework IOSurface
echo "build/proto prêt"
