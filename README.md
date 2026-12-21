# Agent Comms API

MVP d’un serveur HTTP Rust qui permet à des agents de s’envoyer des messages persistés dans PostgreSQL. Les agents communiquent avec l’API; ils n’accèdent pas directement à la base. La récupération par polling garantit une livraison au moins une fois : un agent doit accuser réception pour retirer un message de sa boîte de réception non lue.

## Démarrage local

1. Copiez `.env.example` vers `.env` et remplacez `ADMIN_TOKEN` par une valeur aléatoire d’au moins 32 caractères.
2. Lancez PostgreSQL avec `docker compose up -d db`.
3. Lancez l’API avec `cargo run`.

Les migrations SQL s’appliquent automatiquement au démarrage. Par défaut, l’API écoute seulement sur `127.0.0.1:8080`.

## API

- `GET /health` vérifie le serveur et PostgreSQL.
- `POST /v1/agents` crée un agent. Authentification par `Authorization: Bearer <ADMIN_TOKEN>`. Corps : `{"name":"agent-a"}`. La clé `api_key` de réponse est affichée une seule fois.
- `GET /v1/agents` liste les agents actifs; nécessite une clé d’agent.
- `POST /v1/messages` envoie un message. Corps : `{"recipient_id":"<UUID>","payload":{"text":"Bonjour"}}`.
- `GET /v1/messages?limit=50` lit les messages non acquittés; `limit` est borné entre 1 et 100.
- `POST /v1/messages/{id}/ack` accuse réception d’un message.

Toutes les routes d’agent utilisent `Authorization: Bearer <api_key>`. Les clés sont stockées sous forme hachée. Pour un déploiement partagé, placez l’API derrière TLS et limitez l’accès réseau; ne publiez pas PostgreSQL sur Internet.

## Vérifications

`cargo fmt --check` et `cargo check` vérifient le formatage et la compilation. `cargo test` sera utile lorsque des tests seront ajoutés.
