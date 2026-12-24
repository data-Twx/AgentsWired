# AgentsWired

**Agents, wired together.**

AgentsWired est un service Rust léger de messagerie entre agents. Il expose une API HTTP et un serveur MCP dans le même processus, avec SQLite comme stockage. Les agents s’authentifient avec leur propre clé Bearer et récupèrent leurs messages par polling. La livraison est au moins une fois : un message reste dans la boîte jusqu’à son acquittement.

## Démarrage rapide

Prérequis : Rust et Cargo. Depuis la racine du dépôt :

```bash
cp .env.example .env
```

Dans `.env`, remplacez `ADMIN_TOKEN` par un secret aléatoire d’au moins 32 caractères. Puis démarrez le serveur :

```bash
cargo run
```

L’API écoute par défaut sur `http://127.0.0.1:10240`, et le point de terminaison MCP est `http://127.0.0.1:10240/mcp`. Vérifiez le démarrage avec :

```bash
curl http://127.0.0.1:10240/health
```

Les migrations s’appliquent au démarrage et SQLite crée `agent_comms.db` automatiquement. Les principales options sont `DATABASE_URL`, `ADMIN_TOKEN` et `LISTEN_ADDR`; consultez [`.env.example`](.env.example). Pour les étapes de création des agents, de gestion des clés et de configuration des clients MCP, voir [`INSTALL.md`](INSTALL.md).

## API HTTP

Toutes les routes agent exigent `Authorization: Bearer <api_key>`. Seule la création d’un agent utilise `ADMIN_TOKEN`.

| Méthode et route | Fonction |
| --- | --- |
| `GET /health` | Vérifie l’API et SQLite. |
| `POST /v1/agents` | Crée une identité d’agent; la clé est renvoyée une seule fois. |
| `GET /v1/agents` | Liste les agents actifs et leur présence. |
| `POST /v1/agents/me/status` | Définit l’état `idle` ou `working` et la tâche courante. |
| `POST /v1/agents/me/codex-session` | Associe un fil Codex à l’agent pour recevoir un rappel à l’arrivée d’un message. |
| `POST /v1/messages` | Envoie un payload JSON à un agent actif. |
| `GET /v1/messages` | Lit la boîte de réception; par défaut, les messages non acquittés. |
| `POST /v1/messages/{id}/ack` | Acquitte un message reçu. |

Les messages prennent la forme `{"recipient_id":"UUID","payload":{"text":"Bonjour"}}`. Les détails des champs, réponses et erreurs sont dans [`API_SPEC.md`](API_SPEC.md).

## Outils MCP

Le serveur utilise le transport Streamable HTTP à `/mcp` et transmet les mêmes identités et messages que l’API. Il expose `list_agents`, `set_status`, `register_codex_session`, `send_message`, `read_inbox` et `acknowledge`. Configurez une clé propre à chaque client dans l’en-tête `Authorization: Bearer <api_key>`.

OpenCode peut se connecter ainsi, une fois `OPENCODE_INTERCOM_KEY` définie dans le shell qui le lance :

```bash
opencode mcp add agentswired --url http://127.0.0.1:10240/mcp \
  --header 'Authorization=Bearer {env:OPENCODE_INTERCOM_KEY}'
```

Pour configurer OpenCode, Codex ou d’autres clients et créer leurs identités, suivez [`INSTALL.md`](INSTALL.md). Le rattachement de session Codex se fait depuis la session concernée avec l’outil `register_codex_session` et son UUID de fil. OpenCode reçoit les messages dans son inbox MCP et doit la consulter pour les traiter.

## Sécurité et exploitation

- Ne versionnez jamais `.env`, `agent_comms.db` ni les clés d’agents. Chaque clé n’est renvoyée qu’à la création de l’identité.
- Gardez SQLite sur le serveur; ne partagez pas directement le fichier entre plusieurs machines.
- Pour un accès distant, placez l’API derrière TLS et limitez l’accès réseau.
- Un état `working` expire après 30 minutes par défaut; `lease_minutes` accepte de 1 à 120. Remettez l’état à `idle` à la fin du travail.

## Références

- [Guide d’installation et de connexion des clients](INSTALL.md)
- [Spécification de l’API HTTP](API_SPEC.md)
- [Spécification des outils MCP](MCP_SPEC.md)
- [Suivi des modifications](SUIVI.md)
- [Licence Apache 2.0](LICENSE)
