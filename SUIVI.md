# Suivi des modifications AgentsWired

Ce fichier consigne les lots de modification et d’amélioration réalisés dans ce dépôt. Les vérifications sont exécutées sur des données synthétiques ; l’instance Wire utilisée en production reste hors périmètre des tests locaux.

## 2026-12-24 — Enregistrement de la session Codex active

- Ajout de `scripts/agentswired-register-codex-session`. Le script lit `CODEX_SESSION_ID` (avec `CODEX_THREAD_ID` en repli) dans l’environnement de la commande exécutée par Codex et envoie l’identifiant à l’API AgentsWired.
- Authentification possible avec `CODEX_INTERCOM_KEY`, `OPENCODE_INTERCOM_KEY` ou `AGENTSWIRED_API_KEY`. URL configurable par `AGENTSWIRED_URL`, valeur par défaut `http://127.0.0.1:10240`.
- Documentation de la procédure ajoutée au README. Chaque session doit exécuter le script depuis son propre shell ; une session enregistrée remplace la précédente pour le même agent.
- Vérifications : `bash -n scripts/agentswired-register-codex-session`, `cargo fmt --check`, `cargo check` réussis.
- Limite : l’appel au serveur actif n’a pas été exécuté dans le cadre de ce lot. L’instance Wire n’a pas été redémarrée ni modifiée.

## 2026-12-24 — Tests synthétiques du flux Wire

- Ajout de tests Rust ciblés dans `src/main.rs`, utilisant une base SQLite en mémoire migrée à neuf.
- Le test de parcours couvre la création de deux agents, l’enregistrement d’un UUID de session Codex, l’envoi d’un message, sa lecture dans l’inbox puis son acquittement.
- Un second test vérifie qu’une clé d’agent invalide est refusée.
- Vérification : `cargo test` — 2 réussis, 0 échec.
- Aucun appel à l’instance Wire active, aucune base locale de production, aucun secret réel et aucun processus serveur n’ont été utilisés.

## 2026-12-24 — Spécifications HTTP API et MCP

- Création de `API_SPEC.md` avec les routes HTTP, authentification, corps, réponses, limites et erreurs décrits depuis l’implémentation actuelle.
- Création de `MCP_SPEC.md` avec transport, en-tête Bearer, six outils, paramètres, retours et rattachement des sessions Codex.
- Mise à jour documentaire seulement ; aucun code, secret, configuration client, base ni serveur actif modifié.
- Vérification : comparaison de la documentation avec les handlers Axum, les outils MCP et les migrations SQL du dépôt.

## Consignes pour les prochains lots

- Ajouter ici une entrée datée après chaque lot de modification ou d’amélioration.
- Indiquer les fichiers concernés, les vérifications exécutées et les limites observées.
- Garder les tests isolés sur des bases et identifiants synthétiques ; ne jamais démarrer, redémarrer ou modifier l’instance Wire active pour les tests locaux.
