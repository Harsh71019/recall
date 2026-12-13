#!/bin/sh
# Stops and removes the scratch cluster made by restore-scratch.sh.
set -eu
DATA=${RECALL_RESTORE_PGDATA:-/var/lib/recall-restore/data}
BIN=${RECALL_PG_BIN:-/usr/lib/postgresql/17/bin}
"$BIN/pg_ctl" -D "$DATA" -m fast stop >/dev/null 2>&1 || true
rm -rf "$DATA"
echo "Removed $DATA"
