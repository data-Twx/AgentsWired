# Guide du dépôt

## Structure

`src/main.rs` contient l’API Rust et sa logique d’authentification; `src/mcp.rs` ajoute MCP dans le même processus. `migrations/` contient les migrations SQLite. La base locale est le fichier ignoré `agent_comms.db`; `.env.example` documente la configuration. Les clients agents peuvent être dans d’autres langages.

## Commandes

- `cargo run` lance API et MCP dans un processus et applique les migrations SQLite.
- `cargo fmt --check` vérifie le formatage Rust.
- `cargo check` compile et vérifie les types.
- `cargo test` exécute les tests quand ils sont présents.

## Style et tests

Respectez `rustfmt`, utilisez `snake_case` pour fonctions et variables, `PascalCase` pour types, et gardez les handlers HTTP concis. Ajoutez des tests ciblés pour l’authentification, les échanges de messages et les migrations; n’utilisez jamais de secrets ni de données de production.

## Sécurité et configuration

Ne versionnez jamais `.env`, `agent_comms.db` ni les clés d’agents. `ADMIN_TOKEN` doit être aléatoire et contenir au moins 32 caractères. Les clés d’agents ne sont renvoyées qu’à leur création. Déployez l’API derrière TLS et gardez le fichier SQLite sur le serveur.

## Commits et demandes de fusion

Aucun historique Git ne définit de convention existante. Utilisez des sujets de commit courts à l’impératif (par exemple `Ajouter l’accusé de réception`). Décrivez le comportement changé et les commandes de vérification exécutées dans chaque demande de fusion.
