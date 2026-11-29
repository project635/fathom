#!/bin/bash
# CI check: Fathom's memory bandwidth must agree with an independent
# STREAM-style reference (stream_ref.c) on the same machine. A clearly lower
# Fathom number means the benchmark kernel is not using the hardware fully.
#   check-memory.sh <fathom-bench binary>
set -euo pipefail
BENCH=${1:?usage: check-memory.sh <fathom-bench>}
HERE=$(cd "$(dirname "$0")" && pwd)
MIN=0.85   # Fathom may not be more than 15% below the reference

gcc -O3 -march=native -fopenmp "$HERE/stream_ref.c" -o /tmp/stream_ref
# Best of two reference runs, so a noisy neighbour does not fail the build.
ref=$( (/tmp/stream_ref; /tmp/stream_ref) | sort -k1,1 -k2,2nr | awk '!seen[$1]++')
echo "Reference (GB/s):"; echo "$ref"

out=$("$BENCH" --only memory.read,memory.copy 2>&1)
echo "Fathom:"; echo "$out"
fathom_read=$(awk '/Memory: Read/ {print $(NF-1)}' <<<"$out")
fathom_copy=$(awk '/Memory: Copy/ {print $(NF-1)}' <<<"$out")
ref_read=$(awk '$1=="read" {print $2}' <<<"$ref")
ref_copy=$(awk '$1=="copy" {print $2}' <<<"$ref")

fail=0
for k in read copy; do
  f=$([[ $k == read ]] && echo "$fathom_read" || echo "$fathom_copy")
  r=$([[ $k == read ]] && echo "$ref_read" || echo "$ref_copy")
  ratio=$(awk -v f="$f" -v r="$r" 'BEGIN {printf "%.2f", f / r}')
  ok=$(awk -v x="$ratio" -v m="$MIN" 'BEGIN {print (x >= m) ? "ok" : "LOW"}')
  printf '%-5s Fathom %8s  reference %8s  ratio %s  %s\n' "$k" "$f" "$r" "$ratio" "$ok"
  [[ $ok == ok ]] || fail=1
done
exit $fail
