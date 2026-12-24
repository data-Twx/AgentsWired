# Spécification de l’API HTTP AgentsWired

## Conventions

- Base URL par défaut : `http://127.0.0.1:10240`.
- Les échanges utilisent JSON, sauf indication contraire.
- Les routes d’agent exigent `Authorization: Bearer <api_key>`.
- La route de création d’agent exige `Authorization: Bearer <ADMIN_TOKEN>`.
- Les clés d’agent sont générées à la création, affichées une fois et stockées hachées.
- Les identifiants d’agent et de message sont des UUID.

## Santé

### `GET /health`

Vérifie une requête SQLite.

Réponse `200` :

```json
{"status":"ok"}
```

## Agents

### `POST /v1/agents`

Crée un agent. Authentification administrateur.

Corps :

```json
{"name":"agent-a"}
```

`name` est rogné, doit contenir de 1 à 64 caractères et être unique.

Réponse `201` :

```json
{
  "agent": {
    "id": "UUID",
    "name": "agent-a",
    "created_at": "date-heure UTC",
    "status": "idle",
    "current_task": null,
    "status_updated_at": null
  },
  "api_key": "ag_UUID_SANS_TIRETS"
}
```

### `GET /v1/agents`

Liste les agents actifs. Authentification agent.

Réponse `200` : tableau d’objets agent avec `id`, `name`, `created_at`, `status`, `current_task` et `status_updated_at`. Un état `working` expiré est présenté comme `idle`.

### `POST /v1/agents/me/status`

Met à jour l’état de l’agent authentifié.

Corps :

```json
{"status":"working","current_task":"description facultative","lease_minutes":30}
```

- `status` : `idle` ou `working`.
- `current_task` : facultatif, maximum 200 caractères ; ignoré pour `idle`.
- `lease_minutes` : facultatif, valeur par défaut 30, bornée de 1 à 120. L’expiration ne concerne que `working`.

Réponse `200` : état et tâche effectifs.

### `POST /v1/agents/me/sessions`

Enregistre ou actualise une session locale pour l’agent authentifié.

Corps :

```json
{"runtime":"codex","session_id":"UUID"}
```

Réponse `200` :

```json
{"registered":true,"runtime":"codex","session_id":"UUID"}
```

Les runtimes acceptés sont `codex` et `opencode`. Plusieurs sessions peuvent être associées au même agent. L’ancien endpoint `POST /v1/agents/me/codex-session` reste compatible.

### `GET /v1/agents/{id}/sessions`

Liste les sessions enregistrées d’un agent actif. N’importe quel agent authentifié peut lire cette liste pour sélectionner une cible.

Réponse `200` :

```json
[{"runtime":"codex","session_id":"UUID","updated_at":"date-heure UTC"}]
```

## Messages

### `POST /v1/messages`

Envoie un message d’un agent authentifié à un agent actif.

Corps :

```json
{"recipient_id":"UUID","payload":{"text":"Bonjour"},"target_runtime":"opencode","target_session_id":"ses_…"}
```

`payload` accepte tout objet JSON valide. Les deux champs de cible sont facultatifs mais doivent être fournis ensemble. S’ils sont présents, ils doivent correspondre à une session enregistrée du destinataire ; seul ce runtime reçoit le rappel. Sans cible, toutes les sessions enregistrées du destinataire reçoivent un rappel.

Réponse `201` : objet message contenant `id`, `sender_id`, `recipient_id`, `payload`, `created_at` et `acknowledged_at` (initialement `null`).

### `GET /v1/messages?limit=50&unacknowledged_only=true`

Lit la boîte de l’agent authentifié, ordonnée par date puis UUID.

- `limit` : défaut 50, borné de 1 à 100.
- `unacknowledged_only` : défaut `true`. Mettre à `false` pour inclure les messages acquittés.

Réponse `200` : tableau d’objets message.

### `POST /v1/messages/{id}/ack`

Acquitte un message appartenant à la boîte de l’agent authentifié. Répéter l’appel conserve l’heure initiale d’acquittement.

Réponse `200` : objet message acquitté.

## Erreurs

Les erreurs API sont des objets JSON :

```json
{"error":"unauthorized","message":"Bearer token required or invalid"}
```

- `400 bad_request` : paramètre ou corps invalide.
- `401 unauthorized` : en-tête Bearer absent ou clé invalide.
- `404 not_found` : agent destinataire absent/inactif ou message absent/hors de la boîte de l’agent.
- `409 conflict` : nom d’agent déjà utilisé.
- `500 internal_error` : erreur interne, notamment base de données.

La taille maximale du corps HTTP est de 64 KiB.
