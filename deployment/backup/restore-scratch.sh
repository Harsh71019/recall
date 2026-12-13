#!/bin/sh
# Restores the latest pgBackRest backup into a scratch PostgreSQL cluster for
# `recall-worker --verify-restore`. Run it on the host that can read the
# pgBackRest repository, as the postgres user.
#
#   RECALL_RESTORE_COMMAND=/opt/recall/restore-scratch.sh
#   RECALL_RESTORE_CLEANUP_COMMAND=/opt/recall/cleanup-scratch.sh
#   RECALL_RESTORE_DATABASE_URL=postgres://recall:...@127.0.0.1:55433/recall
set -eu

STANZA=${RECALL_PGBACKREST_STANZA:-recall}
DATA=${RECALL_RESTORE_PGDATA:-/var/lib/recall-restore/data}
PORT=${RECALL_RESTORE_PORT:-55433}
BIN=${RECALL_PG_BIN:-/usr/lib/postgresql/17/bin}

"$BIN/pg_ctl" -D "$DATA" -m immediate stop >/dev/null 2>&1 || true
rm -rf "$DATA"
mkdir -p "$DATA"
chmod 700 "$DATA"

# Replays archived WAL to the end, then promotes. archive-mode=off keeps the
# scratch copy from pushing WAL into the real repository.
pgbackrest --stanza="$STANZA" --pg1-path="$DATA" --archive-mode=off \
  --type=default --target-action=promote restore

cat >>"$DATA/postgresql.auto.conf" <<CONF
port = $PORT
listen_addresses = '127.0.0.1'
archive_mode = off
CONF

"$BIN/pg_ctl" -D "$DATA" -w -t 3600 -l "$DATA/../scratch.log" start

# The server accepts read-only connections during replay; wait for promotion so
# the check sees the whole restore.
for _ in $(seq 1 3600); do
  if [ "$("$BIN/psql" -h 127.0.0.1 -p "$PORT" -d postgres -Atc 'SELECT pg_is_in_recovery()')" = f ]; then
    echo "Restored $STANZA to $DATA on port $PORT"
    exit 0
  fi
  sleep 1
done
echo "The scratch cluster did not finish recovery within an hour" >&2
exit 1
