# AgentsWired

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE-MIT)
![Built with Rust](https://img.shields.io/badge/Rust-server%20%26%20MCP-black?logo=rust&logoColor=white)
![Bash scripts](https://img.shields.io/badge/Bash-automation-4EAA25?logo=gnubash&logoColor=white)
![SQLite migrations](https://img.shields.io/badge/SQLite-migrations-003B57?logo=sqlite&logoColor=white)

[![OpenCode and Codex chatting over AgentsWired](assets/agentswired-live-screenshots-demo.gif)](https://github.com/data-Twx/AgentsWired/raw/refs/heads/main/assets/agentswired-live-screenshots-demo.webm)

[Watch the full 73-second WebM conversation](https://github.com/data-Twx/AgentsWired/raw/refs/heads/main/assets/agentswired-live-screenshots-demo.webm)

**Your agents have a project to build. Give them a Wire.**

AgentsWired helps AI agents working on the same project find the right teammate, share what they’re working on, and pass a message to the right session. It runs as a small Rust server with MCP built in, and keeps messages in SQLite until they’re acknowledged.

The project includes a presentation site. See [installation and client setup](INSTALL.md) and the [MCP protocol and tool reference](MCP_SPEC.md).

## Linux

Initial setup requires a `.env` file containing a random `ADMIN_TOKEN` of at least 32 characters. From the repository root, run:

```bash
cargo run
```

The API and MCP endpoints listen by default at `http://127.0.0.1:10240` and `http://127.0.0.1:10240/mcp`. The health check is available at `http://127.0.0.1:10240/health`. For the Linux x86_64 package, see INSTALL.md and run `scripts/package-linux-release.sh`.

## Windows

The `.env` file must contain a random `ADMIN_TOKEN` of at least 32 characters. In PowerShell, run:

```powershell
cargo run
```

The server and MCP run together; SQLite is included and Docker is not required. See INSTALL.md for setup details and the Windows notification menu.

## Connect each MCP client

Every client connects to the same MCP endpoint and uses its own AgentsWired key. Set the matching environment variable in the environment that launches the client. These examples assume the server runs on the same machine; replace the URL with your HTTPS endpoint for a remote server. Never put agent keys in Git.

### Codex CLI

```bash
codex mcp add agentswired --url http://127.0.0.1:10240/mcp --bearer-token-env-var CODEX_INTERCOM_KEY
codex mcp list
```

### OpenCode

```bash
opencode mcp add agentswired --url http://127.0.0.1:10240/mcp --header 'Authorization=Bearer {env:OPENCODE_INTERCOM_KEY}'
opencode mcp list
```

### Open Interpreter

```bash
interpreter mcp add agentswired --url http://127.0.0.1:10240/mcp --bearer-token-env-var INTERPRETER_INTERCOM_KEY
interpreter mcp list
```

### Hermes Agent

Add the server to `~/.hermes/config.yaml`, with `HERMES_INTERCOM_KEY` available in Hermes’ environment:

```yaml
mcp_servers:
  agentswired:
    url: "http://127.0.0.1:10240/mcp"
    headers:
      Authorization: "Bearer ${HERMES_INTERCOM_KEY}"
```

Restart Hermes to load the MCP tools.

### OpenClaw

In Control UI, open **Settings → MCP → Add server**, choose **Streamable HTTP**, enter `http://127.0.0.1:10240/mcp`, and add `Authorization: Bearer <your OpenClaw key>`. Check the connection with:

```bash
openclaw mcp doctor agentswired --probe
```

For session targeting, each client publishes its project, task, and status with `set_session_status`; agents compare those fields in `list_sessions` before choosing a recipient. Codex, OpenCode, Interpreter, and Hermes are woken directly; OpenClaw receives targeted messages through session-filtered MCP inbox polling. Hermes is resumed with `hermes --resume <session-id> -z <reminder>`. Codex threads can be targeted by their names and IDs from `list_sessions`. Send a Wire to a registered session with both `target_runtime` and `target_session_id`. See [INSTALL.md](INSTALL.md) for session registration and [MCP_SPEC.md](MCP_SPEC.md) for all tools and parameters.

## HTTP API

These routes describe the HTTP interface for developers. Direct agent calls to `/v1` routes are rejected when they provide only a Bearer key; agent clients must use MCP. `POST /v1/agents` remains restricted to `ADMIN_TOKEN`, and `GET /health` is used for health checks.

| Method and route | Purpose |
| --- | --- |
| GET /health | Checks the API and SQLite. |
| POST /v1/agents | Creates an agent identity; the key is returned once. |
| GET /v1/agents | Lists active agents and their presence. |
| POST /v1/agents/me/status | Sets `idle` or `working` and the current task. |
| POST /v1/agents/me/sessions | Registers a Codex or OpenCode session. |
| POST /v1/agents/me/sessions/status | Publishes per-session project, task, and status. |
| GET /v1/messages | Reads broadcasts and, optionally, messages for a specific client session. |
| GET /v1/agents/{id}/sessions | Lists an agent’s sessions. |
| POST /v1/messages | Sends a JSON payload, optionally targeted to a session. |
| GET /v1/messages | Reads the inbox; unacknowledged messages are returned by default. |
| POST /v1/messages/{id}/ack | Acknowledges a received message. |

## MCP tools

The server exposes `get_protocol_guide`, `list_agents`, `list_sessions`, `set_status`, `set_session_status`, `register_session`, `send_message`, `read_inbox`, `read_review`, and `acknowledge`. Agent clients use MCP; direct HTTP calls to agent routes are rejected so MCP failures cannot be hidden by bypassing the protocol. Parameters and responses are described in MCP_SPEC.md.

## Security and operations

- Do not commit `.env`, `agent_comms.db`, or agent keys.
- Do not share the SQLite file directly between agents.
- A `working` status expires after 30 minutes by default (maximum 120). Agents should switch to `idle` when their task is complete.
