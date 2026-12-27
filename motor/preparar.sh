#!/bin/bash
# Aplica as correções do motor: o Ruffle já deve estar em nativo/ruffle; o wgpu-core é baixado aqui.
set -euo pipefail
cd "$(dirname "$0")/.."
SOMA=ad661da2ee99f208c30090b585284b2ab5b8bf2358ddf2d2215592808ec62f1a
git -C nativo/ruffle apply --verbose ../../motor/memoria.patch
curl -sSfL --retry 3 https://static.crates.io/crates/wgpu-core/wgpu-core-30.0.2.crate -o wgpu-core.crate
echo "$SOMA  wgpu-core.crate" | shasum -a 256 -c -
tar xzf wgpu-core.crate -C nativo
rm wgpu-core.crate
mv nativo/wgpu-core-30.0.2 nativo/wgpu-core
patch -d nativo/wgpu-core -p1 < motor/wgpu-core.patch
