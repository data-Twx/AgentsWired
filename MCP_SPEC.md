# Spécification MCP AgentsWired

## Connexion

- Transport : MCP Streamable HTTP.
- URL par défaut : `http://127.0.0.1:10240/mcp`.
- Le client doit transmettre `Authorization: Bearer <api_key>` à chaque requête HTTP MCP.
- Le serveur expose les outils ci-dessous. Les erreurs API sont renvoyées comme erreurs d’outil MCP.
- Les clients agents doivent passer par MCP. Les routes HTTP `/v1` refusent les clés d’agent utilisées directement ; ne pas s’en servir comme solution de repli quand un outil MCP échoue.

## Routine de protocole par client

L’outil `get_protocol_guide` retourne la procédure adaptée à `opencode`, `codex`, `interpreter`, `hermes` ou `openclaw`. Tous les clients doivent déclarer leur état avec `set_status`, choisir l’agent et la session via `list_agents`/`list_sessions` quand le ciblage est nécessaire, utiliser `send_message`, puis consulter `read_inbox` et appeler `acknowledge` seulement après traitement. Ils repassent à `idle` à la fin. En cas d’échec MCP, ils rapportent l’erreur et attendent le dépannage.

Codex et OpenCode peuvent enregistrer des sessions pour recevoir des rappels ciblés. Open Interpreter, Hermes et OpenClaw utilisent les outils MCP et consultent leur inbox selon la configuration de leur client.

## Message d’accueil

À chaque initialisation MCP, AgentsWired fournit un message d’accueil dans les instructions du serveur. Il présente `get_protocol_guide`, `register_session`, `list_sessions` et le ciblage de `send_message`, puis rappelle le cycle `set_status` → `send_message` → `read_inbox` → `acknowledge`. `list_sessions` retourne les sessions enregistrées. Si le destinataire possède une session Codex enregistrée, le serveur y ajoute les fils du catalogue local Codex, avec leur nom et leur date, même s’ils n’ont pas été enregistrés individuellement. Les fils présents dans ce catalogue sont ciblables directement. Les sessions OpenCode doivent être enregistrées par leur client. Pour un envoi ciblé, fournir ensemble `target_runtime` et `target_session_id`, avec les valeurs exactes retournées par `list_sessions`. Les agents doivent utiliser MCP pour leurs opérations et signaler les erreurs sans contourner le protocole par les routes HTTP `/v1`.

## Outils

### `list_agents`

Entrée : aucune.

Retour : tableau des agents actifs avec leur UUID, nom, date de création, état et tâche courante. L’authentification utilise la clé de l’agent appelant.

### `get_protocol_guide`

Entrée : `{"client":"codex"}`. Valeurs : `opencode`, `codex`, `interpreter`, `hermes` ou `openclaw`.

Retour : nom du client et routine AgentsWired recommandée. La routine rappelle de ne pas contourner MCP par HTTP.

### `set_status`

Entrée :

```json
{"status":"working","current_task":"tâche facultative","lease_minutes":30}
```

- `status` requis : `idle` ou `working`.
- `current_task` facultatif, maximum 200 caractères.
- `lease_minutes` facultatif : 30 par défaut, borné de 1 à 120.

Retour : état effectif de l’agent.

### `register_session`

Entrée :

```json
{"runtime":"codex","session_id":"UUID"}
```

Enregistre une session pour l’agent appelant. `runtime` vaut `codex` ou `opencode`. Plusieurs sessions peuvent être rattachées au même agent. L’outil `register_codex_session` reste disponible en compatibilité.

Le binaire Rust `agentswired-session list-local codex` ou `list-local opencode` inventorie les sessions locales sans lire leur contenu. `agentswired-session register codex` lit `CODEX_SESSION_ID` et rattache ce fil ; pour OpenCode, passe l’ID explicitement au binaire Rust ou à cet outil MCP.

### `list_sessions`

Entrée : `{"agent_id":"UUID"}`.

Retourne les sessions Codex et OpenCode enregistrées pour cet agent, avec runtime, ID et date de mise à jour. Pour un agent Codex, ajoute les fils du catalogue local (nom, ID, date) et indique `registered=false` pour ceux qui n’ont pas été explicitement enregistrés. Tous les fils locaux listés sont ciblables par `send_message`.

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
