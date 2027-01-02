#!/usr/bin/env bash
set -euo pipefail

readonly OLLAMA_BASE_URL="${OLLAMA_BASE_URL:?Set OLLAMA_BASE_URL in .vscode/tasks.json or the environment}"
readonly OLLAMA_DEFAULT_MODEL="${OLLAMA_DEFAULT_MODEL:?Set OLLAMA_DEFAULT_MODEL in .vscode/tasks.json or the environment}"
readonly OLLAMA_KEEP_ALIVE="${OLLAMA_KEEP_ALIVE:?Set OLLAMA_KEEP_ALIVE in .vscode/tasks.json or the environment}"

started_pid=""

cleanup() {
  if [[ -n $started_pid ]]; then
    kill "$started_pid" 2>/dev/null || true
    wait "$started_pid" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM

tags_json=""
if tags_json=$(curl -sf "$OLLAMA_BASE_URL/api/tags"); then
  ready=1
else
  ollama serve >/dev/null 2>&1 &
  started_pid=$!

  ready=0
  for _ in $(seq 1 30); do
    if tags_json=$(curl -sf "$OLLAMA_BASE_URL/api/tags"); then
      ready=1
      break
    fi
    sleep 0.5
  done
fi

if [[ $ready -ne 1 ]]; then
  echo "error: Ollama did not respond at $OLLAMA_BASE_URL within 15s" >&2
  exit 1
fi

OLLAMA_MODEL=$(curl -sf "$OLLAMA_BASE_URL/api/ps" | jq -r '.models[0].name // empty')

if [[ -z $OLLAMA_MODEL ]]; then
  if ! printf '%s\n' "$tags_json" | jq -e --arg m "$OLLAMA_DEFAULT_MODEL" 'any(.models[]; .name == $m)' >/dev/null; then
    echo "error: model '${OLLAMA_DEFAULT_MODEL}' is not installed (run: ollama pull ${OLLAMA_DEFAULT_MODEL})" >&2
    exit 1
  fi
  echo "warning: no model is currently running, using default model '${OLLAMA_DEFAULT_MODEL}'" >&2
  OLLAMA_MODEL="$OLLAMA_DEFAULT_MODEL"
fi

payload=$(jq -nc --arg model "$OLLAMA_MODEL" --arg keep_alive "$OLLAMA_KEEP_ALIVE" \
  '{model: $model, keep_alive: $keep_alive}')

curl -sf "${OLLAMA_BASE_URL}/api/generate" \
  -H "Content-Type: application/json" \
  -d "$payload" >/dev/null

echo "Ollama ready: ${OLLAMA_MODEL}"

cargo run --manifest-path apps/agent/Cargo.toml -- --ollama-base-url "$OLLAMA_BASE_URL" --ollama-model "$OLLAMA_MODEL" "$@"
