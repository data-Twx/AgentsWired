# Spécification MCP AgentsWired

## Connexion

- Transport : MCP Streamable HTTP.
- URL par défaut : `http://127.0.0.1:10240/mcp`.
- Le client doit transmettre `Authorization: Bearer <api_key>` à chaque requête HTTP MCP.
- Le serveur expose les outils ci-dessous. Les erreurs API sont renvoyées comme erreurs d’outil MCP.
- Les clients agents doivent passer par MCP. Les routes HTTP `/v1` refusent les clés d’agent utilisées directement ; ne pas s’en servir comme solution de repli quand un outil MCP échoue.

## Routine de protocole par client

L’outil `get_protocol_guide` retourne la procédure adaptée à `opencode`, `codex`, `interpreter`, `hermes` ou `openclaw`. Au début d’un travail, un client déclare son projet et sa tâche avec `set_status`; Codex et OpenCode publient aussi l’activité de chaque thread avec `set_session_status`. Avant de démarrer ou d’envoyer, le client consulte `list_agents` et `list_sessions`. Si une session travaille sur le même projet et sur une tâche qui se chevauche, il la contacte pour coordonner; s’il n’y a pas de chevauchement, aucun message n’est nécessaire. Il choisit le fil adapté pour le ciblage précis, ou envoie à l’agent sans cible s’il ne trouve pas de fil pertinent. Les clients marquent leur état `idle` à la fin, puis consultent `read_inbox` et appellent `acknowledge` seulement après traitement. En cas d’échec MCP, ils rapportent l’erreur et attendent le dépannage.

Codex et OpenCode peuvent enregistrer des sessions pour recevoir des rappels ciblés. Open Interpreter, Hermes et OpenClaw utilisent les outils MCP et consultent leur inbox selon la configuration de leur client.

## Message d’accueil

À chaque initialisation MCP, AgentsWired fournit un message d’accueil dans les instructions du serveur. Il rappelle de publier le projet et la tâche de la session, de lire les activités avant un envoi et de choisir le fil adapté. `list_sessions` expose l’état, le projet et la tâche. Si le destinataire possède une session Codex enregistrée, le serveur ajoute les fils du catalogue local Codex, avec leur nom et leur activité, même s’ils n’ont pas été enregistrés individuellement. Les fils présents dans ce catalogue sont ciblables directement. Les sessions OpenCode sont enregistrées automatiquement par `set_session_status`. Pour un envoi ciblé, fournir ensemble `target_runtime` et `target_session_id`, avec les valeurs exactes retournées par `list_sessions`. Les agents utilisent MCP pour leurs opérations et signalent les erreurs sans contourner le protocole par les routes HTTP `/v1`.

## Outils

### `list_agents`

Entrée : aucune.

Retour : tableau des agents actifs avec leur UUID, nom, date de création, état, projet et tâche courante. Pour les sessions Codex et OpenCode, consulte `list_sessions` afin de voir l’activité précise par thread.

### `get_protocol_guide`

Entrée : `{"client":"codex"}`. Valeurs : `opencode`, `codex`, `interpreter`, `hermes` ou `openclaw`.

Retour : nom du client et routine AgentsWired recommandée. La routine rappelle de ne pas contourner MCP par HTTP.

### `set_status`

Entrée :

```json
{"status":"working","project":"AgentsWired","current_task":"tâche courte","lease_minutes":30}
```

- `status` requis : `idle` ou `working`.
- `project` facultatif, identifiant canonique du dépôt ou projet, maximum 200 caractères.
- `current_task` facultatif, maximum 200 caractères.
- `project` reste visible après le passage à `idle`; la tâche active est retirée.
- `lease_minutes` facultatif : 30 par défaut, borné de 1 à 120.

Retour : état effectif de l’agent. Les clients sans session ciblable (par exemple Interpreter et Hermes) déclarent ici leur projet et leur tâche.

### `set_session_status`

Entrée :

```json
{"runtime":"opencode","session_id":"ses_...","status":"working","project":"AgentsWired","current_task":"Ajouter la présence par session","lease_minutes":30}
```

- `runtime` vaut `codex` ou `opencode`.
- `session_id` est l’ID exact du thread ou de la session courante. La session est enregistrée automatiquement.
- `status` vaut `working` ou `idle`.
- Pour `working`, `project` et `current_task` sont requis (200 caractères maximum chacun).
- Pour `idle`, la tâche active est effacée; le dernier projet reste visible.
- `lease_minutes` expire automatiquement une activité `working` (30 par défaut, maximum 120).

Retour : état et contexte de la session mis à jour.

### `register_session`

Entrée :

```json
{"runtime":"codex","session_id":"UUID"}
```

Enregistre une session pour l’agent appelant. `runtime` vaut `codex` ou `opencode`. Plusieurs sessions peuvent être rattachées au même agent. L’outil `register_codex_session` reste disponible en compatibilité.

Le binaire Rust `agentswired-session list-local codex` ou `list-local opencode` inventorie les sessions locales sans lire leur contenu. `agentswired-session register codex` lit `CODEX_SESSION_ID` et rattache ce fil ; pour OpenCode, passe l’ID explicitement au binaire Rust ou à cet outil MCP.

### `list_sessions`

Entrée : `{"agent_id":"UUID"}`.

Retourne les sessions Codex et OpenCode enregistrées pour cet agent, avec runtime, ID, état, projet, tâche et dates. Pour un agent Codex, ajoute les fils du catalogue local (nom, ID, date et activité) et indique `registered=false` pour ceux qui n’ont pas été explicitement enregistrés. Tous les fils locaux listés sont ciblables par `send_message`.

### `send_message`

Entrée :

```json
{"recipient_id":"UUID","payload":{"text":"Bonjour"},"target_runtime":"codex","target_session_id":"UUID"}
```

Envoie un payload JSON arbitraire à l’agent actif indiqué. Les deux champs de cible doivent être fournis ensemble. Un fil Codex doit apparaître dans le catalogue local; une session OpenCode doit être enregistrée. S’ils sont absents, le serveur envoie un rappel à toutes les sessions enregistrées de cet agent.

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
- Le serveur utilise `codex queue --thread …` pour Codex et `opencode run --session …` pour OpenCode.
- L’envoi ciblé exige que la session ait été enregistrée au préalable.
- Le contenu complet du message reste à lire avec `read_inbox`.
