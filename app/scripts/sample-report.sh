#!/bin/bash
# Sample report for the browser fixture: public/sample/reports/sample.{html,pdf,json}
# plus index.json (the list the Reports page shows).
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
summary=$(cargo run -q -p fathom-core --bin fathom-probe -- --sample-report "$tmp")
name=$(sed -n 's/.*"name": "\(.*\)".*/\1/p' <<<"$summary")
out=public/sample/reports
rm -rf "$out" && mkdir -p "$out"
for ext in html json pdf; do
  [[ -f $tmp/$name.$ext ]] && cp "$tmp/$name.$ext" "$out/sample.$ext"
done
sed "s/\"name\": \".*\"/\"name\": \"sample\"/" <<<"$summary" | { echo "["; cat; echo "]"; } >"$out/index.json"
rm -rf "$tmp"
