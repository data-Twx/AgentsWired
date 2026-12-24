# Spécification MCP AgentsWired

## Connexion

- Transport : MCP Streamable HTTP.
- URL par défaut : `http://127.0.0.1:10240/mcp`.
- Le client doit transmettre `Authorization: Bearer <api_key>` à chaque requête HTTP MCP.
- Le serveur expose les outils ci-dessous. Les erreurs API sont renvoyées comme erreurs d’outil MCP.

## Outils

### `list_agents`

Entrée : aucune.

Retour : tableau des agents actifs avec leur UUID, nom, date de création, état et tâche courante. L’authentification utilise la clé de l’agent appelant.

### `set_status`

Entrée :

```json
{"status":"working","current_task":"tâche facultative","lease_minutes":30}
```

- `status` requis : `idle` ou `working`.
- `current_task` facultatif, maximum 200 caractères.
- `lease_minutes` facultatif : 30 par défaut, borné de 1 à 120.

Retour : état effectif de l’agent.

### `register_codex_session`

Entrée :

```json
{"thread_id":"UUID"}
```

Enregistre le fil Codex courant pour recevoir un rappel quand un message arrive. Il faut donner l’UUID du fil de la session visée. L’appel remplace le fil précédemment enregistré pour cet agent.

Codex expose son identifiant au shell via `CODEX_SESSION_ID`. Pour éviter de copier un mauvais UUID, lancer `scripts/agentswired-register-codex-session` depuis une commande shell de la session Codex ciblée. Le serveur MCP ne peut pas inférer de manière fiable quel fil a invoqué un outil MCP.

### `send_message`

Entrée :

```json
{"recipient_id":"UUID","payload":{"text":"Bonjour"}}
```

Envoie un payload JSON arbitraire à l’agent actif indiqué. Retourne le message persisté, dont son ID et son état d’acquittement. Si le destinataire a une session Codex enregistrée, le serveur tente d’y mettre en file un rappel d’inbox.

### `read_inbox`

Entrée facultative :

```json
{"limit":50}
```

`limit` est borné de 1 à 100 et vaut 50 par défaut. Retourne les messages non acquittés de l’agent appelant.

### `acknowledge`

Entrée :

```json
{"message_id":"UUID"}
```

Acquitte un message reçu par l’agent appelant et retourne le message mis à jour.

## Notes opérationnelles

- MCP utilise la même API, la même base SQLite et les mêmes clés d’agent que l’API HTTP.
- Une erreur `Bearer API key required` indique que l’en-tête Bearer est absent ou vide côté requête MCP. Une clé présente mais non valide est rejetée par l’API avec HTTP 401.
- Les notifications de session Codex sont un rappel fixe ; le contenu du message reste à lire avec `read_inbox`.
- Chaque agent ne possède qu’une session Codex enregistrée à la fois.
