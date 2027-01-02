# ai-tavern

Local AI assistant with a Rust agent service (`apps/agent`) and a React + TanStack Start + Nitro web app (`apps/web`).

## Structure

- `apps/agent/` — Rust HTTP/SSE server and interactive CLI powered by Ollama
- `apps/web/` — Web UI (React, Vite+, TanStack Start, Nitro) proxying `/api/*` to the agent service

## Prerequisites

- [mise](https://mise.jdx.dev/) (manages Rust, Node.js, pnpm, and repo linters)
- [Ollama](https://ollama.com/) running locally with a model pulled (e.g. `ollama pull qwen3.5:9b-16k`)

## Setup

Install the locked toolchain and web dependencies:

```bash
mise install
pnpm --dir apps/web install
```

## Running Locally

### 1. Web UI + Agent Server

Start the agent in server-only mode (Terminal 1):

```bash
OLLAMA_BASE_URL=http://127.0.0.1:11434 \
OLLAMA_MODEL=qwen3.5:9b-16k \
mise run dev:server
```

Or use the helper script (auto-starts Ollama if needed and picks the running or default model):

```bash
OLLAMA_BASE_URL=http://127.0.0.1:11434 \
OLLAMA_DEFAULT_MODEL=qwen3.5:9b-16k \
OLLAMA_KEEP_ALIVE=30m \
./scripts/run-agent.sh --serve-only
```

Start the web dev server (Terminal 2):

```bash
mise run dev:web
```

Open `http://localhost:5173`.

### 2. Interactive CLI (with background HTTP server)

```bash
OLLAMA_BASE_URL=http://127.0.0.1:11434 \
OLLAMA_MODEL=qwen3.5:9b-16k \
mise run dev
```

Or via `./scripts/run-agent.sh`.

## Environment Variables

| Variable | Default | Used by | Description |
| --- | --- | --- | --- |
| `OLLAMA_BASE_URL` | — (required) | `apps/agent` | Base URL for the Ollama server |
| `OLLAMA_MODEL` | — (required) | `apps/agent` | Model name to send requests to |
| `BIND_ADDR` | `127.0.0.1:3000` | `apps/agent` | Listen address for the agent HTTP server |
| `AGENT_URL` | `http://127.0.0.1:3000` | `apps/web` | Agent base URL used by Nitro `/api/*` routes |

## Checks & Build

```bash
mise run check        # Run all agent + web checks and tests
mise run check:agent  # cargo fmt, clippy, and cargo test
mise run check:web    # vp check (format, lint, typecheck) and vp test run
mise run build:web    # Production build (client + SSR + Nitro)
```
