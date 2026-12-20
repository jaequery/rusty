#!/usr/bin/env bash
# Stop the `rusty dev` started by launch.sh (and only that one). Keeps the evidence directory.
set -u
VERIFY_DIR="${1:?usage: stop.sh <VERIFY_DIR>}"
pidfile="$VERIFY_DIR/dev.pid"
[ -f "$pidfile" ] || { echo "no $pidfile: nothing to stop"; exit 0; }
pid=$(cat "$pidfile")
if kill -0 "$pid" 2>/dev/null; then
  kill -TERM "$pid"
  for _ in $(seq 1 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
  kill -0 "$pid" 2>/dev/null && { echo "pid $pid still running after SIGTERM"; exit 1; }
  echo "stopped rusty dev (pid $pid); evidence kept in $VERIFY_DIR"
else
  echo "pid $pid is not running; evidence kept in $VERIFY_DIR"
fi
rm -f "$pidfile"
