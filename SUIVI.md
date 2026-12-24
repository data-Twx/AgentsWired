# Suivi des modifications AgentsWired

Ce fichier consigne les lots de modification et d’amélioration réalisés dans ce dépôt. Les vérifications sont exécutées sur des données synthétiques ; l’instance Wire utilisée en production reste hors périmètre des tests locaux.

## 2026-12-24 — Enregistrement de session Codex via Rust

- Ajout du binaire Rust `agentswired-session` qui lit `CODEX_SESSION_ID` pour enregistrer un fil Codex ; OpenCode accepte un ID explicite.
- Le binaire lit les clés `AGENTSWIRED_API_KEY`, `CODEX_INTERCOM_KEY` ou `OPENCODE_INTERCOM_KEY`, sans script shell.
- Vérifications initiales : `cargo fmt --check`, `cargo check` réussis. L’enregistrement réel dans Wire n’a pas été exécuté.
- Le script shell temporairement ajouté au cours du travail a été retiré, conformément à la décision de tout garder compilé en Rust.

## 2026-12-24 — Tests synthétiques du flux Wire

- Ajout de tests Rust ciblés dans `src/main.rs`, utilisant une base SQLite en mémoire migrée à neuf.
- Le test de parcours couvre la création de deux agents, l’enregistrement d’un UUID de session Codex, l’envoi d’un message, sa lecture dans l’inbox puis son acquittement.
- Un second test vérifie qu’une clé d’agent invalide est refusée.
- Vérification : `cargo test` — 2 réussis, 0 échec.
- Aucun appel à l’instance Wire active, aucune base locale de production, aucun secret réel et aucun processus serveur n’ont été utilisés.

## 2026-12-24 — Routage ciblé bidirectionnel Codex/OpenCode

- Migration `0004_agent_sessions.sql` remplace la table simple Codex par des sessions multiples typées `codex` ou `opencode`, tout en migrant les sessions existantes.
- Ajout des routes API et outils MCP pour enregistrer et lister les sessions d’un agent ; `send_message` peut cibler un runtime et un ID précis. Sans cible, tous les fils enregistrés reçoivent un rappel.
- Le serveur lance `codex queue --thread …` ou `opencode run --session …` selon le runtime.
- Ajout du binaire Rust `agentswired-session` pour inventorier les sessions locales (sans ouvrir les transcripts) et enregistrer une session. Suppression du script shell précédent.
- Vérifications : `cargo fmt`, `cargo check --all-targets`, `cargo test` — 2 tests réussis, 0 échec. La base de test est SQLite en mémoire.
- Aucun changement ni redémarrage du Wire actif prévu pour ce lot.

## 2026-12-24 — Spécifications HTTP API et MCP

- Création de `API_SPEC.md` avec les routes HTTP, authentification, corps, réponses, limites et erreurs décrits depuis l’implémentation actuelle.
- Création de `MCP_SPEC.md` avec transport, en-tête Bearer, six outils, paramètres, retours et rattachement des sessions Codex.
- Mise à jour documentaire seulement ; aucun code, secret, configuration client, base ni serveur actif modifié.
- Vérification : comparaison de la documentation avec les handlers Axum, les outils MCP et les migrations SQL du dépôt.

## 2026-12-24 — Guide d’installation par système et client

- Réorganisation d’INSTALL.md en sections Linux, Windows et intégrations OpenClaw, Codex CLI, OpenCode, Open Interpreter et Hermes Agent.
- Mise à jour des instructions de sessions multiples et ciblage bidirectionnel ; suppression de l’ancienne consigne indiquant qu’une session Codex remplaçait la précédente.
- README réorganisé autour des mêmes parcours Linux, Windows et intégrations clients.
- Vérification documentaire des commandes et noms de binaires par rapport aux scripts d’installation, au code Rust et aux spécifications.

## Consignes pour les prochains lots

- Ajouter ici une entrée datée après chaque lot de modification ou d’amélioration.
- Indiquer les fichiers concernés, les vérifications exécutées et les limites observées.
- Garder les tests isolés sur des bases et identifiants synthétiques ; ne jamais démarrer, redémarrer ou modifier l’instance Wire active pour les tests locaux.
