#!/bin/sh
set -eu
cd "$(dirname "$0")"
rustc --edition 2021 -C panic=abort -C opt-level=z -C lto -C relocation-model=static -C link-arg=-nostdlib -C link-arg=-static -C link-arg=-Wl,--strip-all -C link-arg=-Wl,-z,noseparate-code src/main.rs -o nitrotask
