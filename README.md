# AgentsWired

**Agents, wired together.**

AgentsWired relie des agents avec une API HTTP et un serveur MCP Streamable HTTP dans le même processus Rust. SQLite garde les messages jusqu’à leur acquittement. Chaque agent utilise sa clé Bearer dédiée.

## Linux

Depuis la racine du dépôt, configure .env avec un ADMIN_TOKEN aléatoire de 32 caractères minimum, puis :

```bash
cargo run
```

API et MCP écoutent par défaut sur http://127.0.0.1:10240 et http://127.0.0.1:10240/mcp. Vérifie avec curl http://127.0.0.1:10240/health. Pour le paquet Linux x86_64, voir INSTALL.md et lancer scripts/package-linux-release.sh.

## Windows

Configure .env avec un ADMIN_TOKEN aléatoire de 32 caractères minimum, puis dans PowerShell :

```powershell
cargo run
```

Le serveur et MCP tournent ensemble ; SQLite est incluse et Docker n’est pas requis. Les détails et le menu de notification Windows sont dans INSTALL.md.

## Intégration des clients adoptés

Le guide INSTALL.md décrit la configuration distincte pour OpenClaw, Codex CLI, OpenCode, Open Interpreter et Hermes Agent. Chaque client reçoit sa clé d’agent dans l’en-tête Authorization: Bearer. Pour les clients distants, expose Wire derrière HTTPS.

Les sessions Codex et OpenCode peuvent être enregistrées, listées et ciblées dans les deux sens. Le binaire Rust compilé agentswired-session liste les sessions locales et enregistre celles qui doivent recevoir des messages. MCP list_sessions liste les sessions rattachées à un agent ; send_message accepte target_runtime et target_session_id pour cibler un fil précis.

## API HTTP

Toutes les routes agent exigent Authorization: Bearer <api_key>. Seule la création d’un agent utilise ADMIN_TOKEN.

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

Le serveur expose list_agents, list_sessions, set_status, register_session, register_codex_session (compatibilité), send_message, read_inbox et acknowledge. Les paramètres et réponses sont dans API_SPEC.md et MCP_SPEC.md.

## Sécurité et exploitation

- Ne versionne pas .env, agent_comms.db ou les clés d’agents.
- Garde SQLite sur le serveur ; ne partage pas directement son fichier entre machines.
- Un état working expire après 30 minutes par défaut (maximum 120). Déclare idle en fin de tâche.
- L’instance Wire en cours d’utilisation doit rester distincte des tests synthétiques sur SQLite en mémoire.

## Références

- Installation Linux, Windows et configurations clients : INSTALL.md
- Spécification API : API_SPEC.md
- Spécification MCP : MCP_SPEC.md
- Historique : SUIVI.md
- Licence : LICENSE
