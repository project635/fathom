#!/bin/bash
# Rebuild the GPU benchmark's SPIR-V from the GLSL sources next to it.
# Needs glslang-tools and spirv-tools (Debian/Ubuntu package names).
set -euo pipefail
cd "$(dirname "$0")"
for s in fp32 fp64 copy; do
  glslangValidator -V --target-env vulkan1.1 "$s.comp" -o "$s.spv"
  spirv-val --target-env vulkan1.1 "$s.spv"
done
