#!/bin/sh
set -eu
mkdir -p target
xml=target/virtual-pointer.xml
curl -fsSL https://raw.githubusercontent.com/swaywm/wlr-protocols/master/unstable/wlr-virtual-pointer-unstable-v1.xml -o "$xml"
echo "3ff6d540be0bc5228195bf072bde42117ea17945a5c2061add5d3cf97d6bb524  $xml" | sha256sum -c -
wayland-scanner client-header "$xml" target/virtual-pointer.h
wayland-scanner private-code "$xml" target/virtual-pointer.c
cc -Itarget pointer.c target/virtual-pointer.c -lwayland-client -o target/pointer
