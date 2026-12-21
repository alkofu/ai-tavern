#!/usr/bin/env bash
set -euo pipefail

readonly OLLAMA_BASE_URL="http://127.0.0.1:11434"
readonly OLLAMA_MODEL="${OLLAMA_MODEL:?Set OLLAMA_MODEL in .vscode/tasks.json or the environment}"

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

if command -v jq >/dev/null 2>&1; then
  if ! printf '%s\n' "$tags_json" | jq -e --arg m "$OLLAMA_MODEL" 'any(.models[]; .name == $m)' >/dev/null; then
    echo "error: model '${OLLAMA_MODEL}' is not installed (run: ollama pull ${OLLAMA_MODEL})" >&2
    exit 1
  fi
fi

curl -sf "${OLLAMA_BASE_URL}/api/generate" \
  -H "Content-Type: application/json" \
  -d "{\"model\":\"${OLLAMA_MODEL}\",\"keep_alive\":\"${OLLAMA_KEEP_ALIVE}\"}" >/dev/null

echo "Ollama ready: ${OLLAMA_MODEL}"

cargo run -- --ollama-base-url "$OLLAMA_BASE_URL" --ollama-model "$OLLAMA_MODEL" "$@"
