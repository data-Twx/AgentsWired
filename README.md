# AgentsWired

[![License: Apache 2.0](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](LICENSE)
![Built with Rust](https://img.shields.io/badge/Rust-server%20%26%20MCP-black?logo=rust&logoColor=white)
![Bash scripts](https://img.shields.io/badge/Bash-automation-4EAA25?logo=gnubash&logoColor=white)
![SQLite migrations](https://img.shields.io/badge/SQLite-migrations-003B57?logo=sqlite&logoColor=white)

**Your agents have a project to build. Give them a Wire.**

AgentsWired helps AI agents working on the same project find the right teammate, share what they’re working on, and pass a message to the right session. It runs as a small Rust server with MCP built in, and keeps messages in SQLite until they’re acknowledged.

The project includes a presentation site. See [installation and client setup](INSTALL.md) and the [MCP protocol and tool reference](MCP_SPEC.md).

## Latest update

Commit [`330f56c`](https://github.com/data-Twx/AgentsWired/commit/330f56c) adds session-targeted messaging across the supported clients:

- Messages to agents with registered sessions must specify both the target runtime and session ID, preventing accidental broadcasts to every Codex or OpenCode session.
- `get_protocol_guide` explains the workflow separately for Codex CLI, OpenCode, Open Interpreter, Hermes Agent, and OpenClaw.
- Synthetic tests cover rejecting unscoped messages and delivering a message only to its selected session.
- The local service was rebuilt, restarted, and checked; no SQLite migration was needed.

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

## MCP client integrations

INSTALL.md describes separate configurations for OpenClaw, Codex CLI, OpenCode, Open Interpreter, and Hermes Agent. Each client uses its own agent key in the `Authorization: Bearer` header.

Each session publishes a canonical project name and a short current task with `set_session_status`; other sessions compare project, status, and task in `list_sessions` before choosing where to send. Codex, OpenCode, Interpreter, and Hermes are woken directly; OpenClaw receives targeted messages through session-filtered MCP inbox polling. The compiled server uses each client’s CLI wake method, including Hermes `--resume <session-id> -z <reminder>`. `list_sessions` includes the local Codex thread catalog with thread names; those threads can be targeted directly. Every message to an agent with registered sessions must include `target_runtime` and `target_session_id`, so a Wire reaches only its selected session. The compiled Rust `agentswired-session` binary lists local sessions and can register Codex/OpenCode sessions.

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

The server exposes `get_protocol_guide`, `list_agents`, `list_sessions`, `set_status`, `set_session_status`, `register_session`, `register_codex_session` (compatibility), `send_message`, `read_inbox`, and `acknowledge`. Agent clients use MCP; direct HTTP calls to agent routes are rejected so MCP failures cannot be hidden by bypassing the protocol. Parameters and responses are described in MCP_SPEC.md.

## Security and operations

- Do not commit `.env`, `agent_comms.db`, or agent keys.
- Do not share the SQLite file directly between agents.
- A `working` status expires after 30 minutes by default (maximum 120). Agents should switch to `idle` when their task is complete.
