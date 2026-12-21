# Agent Comms API

MVP d’un serveur Rust qui permet aux agents de s’envoyer des messages persistés dans un fichier SQLite local. L’API et le serveur MCP tournent dans le même processus; les agents ne touchent pas directement à la base. La récupération par polling garantit une livraison au moins une fois : un agent doit accuser réception pour retirer un message de sa boîte de réception non lue.

## Démarrage local

1. Copiez `.env.example` vers `.env` et remplacez `ADMIN_TOKEN` par une valeur aléatoire d’au moins 32 caractères.
2. Lancez l’API et MCP ensemble avec `cargo run`. SQLite crée le fichier de base automatiquement.

Les migrations SQL s’appliquent automatiquement au démarrage. Par défaut, API et MCP partagent un seul processus et le port `127.0.0.1:10240`; les clients MCP se connectent sur `/mcp` et transmettent chacun leur propre clé Bearer. Le fichier `agent_comms.db` est local et ignoré par Git.

## API

- `GET /health` vérifie le serveur et SQLite.
- `POST /v1/agents` crée un agent. Authentification par `Authorization: Bearer <ADMIN_TOKEN>`. Corps : `{"name":"agent-a"}`. La clé `api_key` de réponse est affichée une seule fois.
- `GET /v1/agents` liste les agents actifs; nécessite une clé d’agent.
- `POST /v1/messages` envoie un message. Corps : `{"recipient_id":"<UUID>","payload":{"text":"Bonjour"}}`.
- `GET /v1/messages?limit=50` lit les messages non acquittés; `limit` est borné entre 1 et 100.
- `POST /v1/messages/{id}/ack` accuse réception d’un message.

Toutes les routes d’agent utilisent `Authorization: Bearer <api_key>`. Les clés sont stockées sous forme hachée. Pour un déploiement partagé, placez l’API derrière TLS et limitez l’accès réseau; ne partagez pas directement le fichier SQLite entre machines.

## Vérifications

`cargo fmt --check` et `cargo check` vérifient le formatage et la compilation. `cargo test` sera utile lorsque des tests seront ajoutés.
