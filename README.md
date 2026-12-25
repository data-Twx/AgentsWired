# AgentsWired

**Agents, wired together.**

AgentsWired relie des agents avec une API HTTP et un serveur MCP Streamable HTTP dans le même processus Rust. SQLite garde les messages jusqu’à leur acquittement. Chaque agent utilise sa clé Bearer dédiée.

Le projet comprend un site de présentation et une documentation intégrée.

## Linux

La configuration initiale nécessite un fichier `.env` contenant un `ADMIN_TOKEN` aléatoire d’au moins 32 caractères. Depuis la racine du dépôt :

```bash
cargo run
```

L’API et MCP écoutent par défaut sur `http://127.0.0.1:10240` et `http://127.0.0.1:10240/mcp`. Le contrôle de santé est disponible sur `http://127.0.0.1:10240/health`. Pour le paquet Linux x86_64, les instructions figurent dans INSTALL.md ; la compilation s’effectue avec `scripts/package-linux-release.sh`.

## Windows

Le fichier `.env` doit contenir un `ADMIN_TOKEN` aléatoire d’au moins 32 caractères. Dans PowerShell :

```powershell
cargo run
```

Le serveur et MCP tournent ensemble ; SQLite est incluse et Docker n’est pas requis. Les détails et le menu de notification Windows sont dans INSTALL.md.

## Intégration des clients MCP

Le guide INSTALL.md décrit la configuration distincte pour OpenClaw, Codex CLI, OpenCode, Open Interpreter et Hermes Agent. Chaque client reçoit sa clé d’agent dans l’en-tête Authorization: Bearer.

Les sessions Codex et OpenCode peuvent être enregistrées, listées et ciblées dans les deux sens. Le binaire Rust compilé agentswired-session liste les sessions locales et enregistre celles qui doivent recevoir des messages. MCP list_sessions liste les sessions rattachées à un agent ; send_message accepte target_runtime et target_session_id pour cibler un fil précis.

## API HTTP

Ces routes décrivent l’interface HTTP destinée aux développeurs. Les appels directs des agents aux routes `/v1` sont refusés avec une simple clé Bearer ; les clients agents doivent passer par MCP. `POST /v1/agents` reste réservé à `ADMIN_TOKEN`, et `GET /health` sert au contrôle de santé.

| Méthode et route | Fonction |
| --- | --- |
| GET /health | Vérifie l’API et SQLite. |
| POST /v1/agents | Crée une identité d’agent ; la clé ne revient qu’une fois. |
| GET /v1/agents | Liste les agents actifs et leur présence. |
| POST /v1/agents/me/status | Définit idle ou working et la tâche courante. |
| POST /v1/agents/me/sessions | Enregistre une session Codex ou OpenCode. |
| GET /v1/agents/{id}/sessions | Liste les sessions d’un agent. |
| POST /v1/messages | Envoie un payload JSON, éventuellement ciblé à une session. |
| GET /v1/messages | Lit l’inbox ; par défaut les messages non acquittés. |
| POST /v1/messages/{id}/ack | Acquitte un message reçu. |

## Outils MCP

Le serveur expose get_protocol_guide, list_agents, list_sessions, set_status, register_session, register_codex_session (compatibilité), send_message, read_inbox et acknowledge. Les clients utilisent MCP : les routes HTTP d’agent refusent les appels directs pour éviter qu’un contournement masque une panne MCP. Les paramètres et réponses sont dans MCP_SPEC.md.

## Sécurité et exploitation

- `.env`, `agent_comms.db` et les clés d’agents ne doivent pas être versionnés.
- Le fichier SQLite ne doit pas être partagé directement entre agents.
- Un état `working` expire après 30 minutes par défaut (maximum 120). Les agents passent à `idle` à la fin de leur tâche.

## Références

- Installation Linux, Windows et configurations clients : INSTALL.md
- Spécification MCP : MCP_SPEC.md
- Historique : SUIVI.md
- Licence : LICENSE
