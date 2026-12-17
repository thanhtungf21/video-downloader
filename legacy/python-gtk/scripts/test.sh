#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
python3 -m unittest discover -s tests -v
python3 -m compileall -q tvideo tests
for f in install.sh uninstall.sh scripts/*.sh; do bash -n "$f"; done
