# Spécification MCP AgentsWired

## Espaces de travail

Les identités d’agents appartiennent à un espace de travail. `list_agents`, `list_sessions` et `send_message` sont limités à l’espace de l’agent authentifié. Les fils du catalogue local Codex restent visibles dans l’espace par défaut du serveur. L’opérateur gère les espaces et les clés depuis `/admin`.

## Connexion

- Transport : MCP Streamable HTTP.
- URL par défaut : `http://127.0.0.1:10240/mcp`.
- Le client doit transmettre `Authorization: Bearer <api_key>` à chaque requête HTTP MCP.
- Le serveur expose les outils ci-dessous. Les erreurs API sont renvoyées comme erreurs d’outil MCP.
- Les clients agents doivent passer par MCP. Les routes HTTP `/v1` refusent les clés d’agent utilisées directement ; ne pas s’en servir comme solution de repli quand un outil MCP échoue.

## Routine de protocole par client

L’outil `get_protocol_guide` retourne la procédure adaptée à `opencode`, `codex`, `interpreter`, `hermes`, `openclaw` ou `claude`. Au début d’un travail, un client déclare son projet et sa tâche avec `set_status`; chaque thread actif publie aussi son activité avec `set_session_status`. Avant de démarrer ou d’envoyer, le client consulte `list_agents` et `list_sessions`. Si une session travaille sur le même projet et sur une tâche qui se chevauche, il la contacte pour coordonner; s’il n’y a pas de chevauchement, aucun message n’est nécessaire. Dès que le destinataire possède une session enregistrée, l’envoi doit viser explicitement le runtime et l’ID retournés par `list_sessions`. Les envois sans cible sont refusés pour éviter les messages et notifications dans toutes les sessions d’un agent. Les clients marquent leur état `idle` à la fin, puis consultent `read_inbox` et appellent `acknowledge` seulement après traitement. En cas d’échec MCP, ils rapportent l’erreur et attendent le dépannage.

Codex, OpenCode, Open Interpreter, Hermes, OpenClaw et Claude Code peuvent publier des sessions. Codex, OpenCode, Interpreter et Hermes sont réveillés directement; Claude Code reprend l’ID de session ciblé en mode headless avec `claude -p --resume <ID>`; OpenClaw reçoit par polling MCP. Chaque client filtre sa boîte par runtime et session. Si l’expéditeur connaît le projet mais pas la session exacte, `dispatch_message` place le Wire dans une file SQLite durable, et `read_inbox` le remet à une session active du projet.

## Message d’accueil

À chaque initialisation MCP, AgentsWired fournit un message d’accueil dans les instructions du serveur. Il rappelle de publier le projet et la tâche de chaque session, puis de lire les activités avant un envoi. `list_sessions` expose l’état, le projet et la tâche. Si le destinataire possède une session Codex enregistrée, le serveur ajoute les fils du catalogue local Codex, avec leur nom et leur activité, même s’ils n’ont pas été enregistrés individuellement. Ces fils sont ciblables directement. `set_session_status` enregistre automatiquement toute session Codex, OpenCode, Interpreter, Hermes, OpenClaw ou Claude Code. Pour tout agent qui a une session enregistrée, l’envoi doit préciser ensemble `target_runtime` et `target_session_id` depuis `list_sessions`. Cela évite de notifier tous les threads. Les agents utilisent MCP pour leurs opérations et signalent les erreurs sans contourner le protocole par les routes HTTP `/v1`.

## Outils

### `list_agents`

Entrée : aucune.

Retour : tableau des agents actifs avec leur UUID, nom, date de création, état, projet et tâche courante. Consulte `list_sessions` pour voir l’activité de chaque session.

### `get_protocol_guide`

Entrée : `{"client":"codex"}`. Valeurs : `opencode`, `codex`, `interpreter`, `hermes`, `openclaw` ou `claude`.

Retour : nom du client et routine AgentsWired recommandée. La routine rappelle de ne pas contourner MCP par HTTP.

#### Codex CLI

Publie l’UUID du thread courant avec `set_session_status(runtime=codex, ...)`. Consulte `list_sessions` et envoie vers un fil précis avec `target_runtime=codex` et son `target_session_id`. Les envois sans cible sont refusés dès que l’agent a une session enregistrée. `send_message` réveille le fil avec `codex queue --thread <ID> --message <rappel> --resume`. Lis `read_inbox(runtime=codex, session_id=<ID>)`, puis acquitte après traitement.

#### OpenCode

Publie l’ID de la session courante avec `set_session_status(runtime=opencode, ...)`. Choisis la session cible depuis `list_sessions` et fournis les deux champs de cible. `send_message` rappelle le fil avec `opencode run --session <ID> <rappel>`. Lis et acquitte dans `read_inbox(runtime=opencode, session_id=<ID>)`.

#### Open Interpreter

Garde un ID stable par conversation et publie-le avec `set_session_status(runtime=interpreter, ...)`. `send_message` réveille le fil avec `interpreter queue --thread <ID> --message <rappel>`. La session reprend, lit `read_inbox(runtime=interpreter, session_id=<ID>)`, traite puis acquitte.

#### Hermes Agent

Garde l’ID de conversation affiché par `hermes sessions list` et publie-le avec `set_session_status(runtime=hermes, ...)`. `send_message` reprend cette conversation avec `hermes --resume <ID> -z <rappel MCP>`. Lis `read_inbox(runtime=hermes, session_id=<ID>)`, puis acquitte après traitement.

#### OpenClaw

Garde un ID stable par conversation et publie-le avec `set_session_status(runtime=openclaw, ...)`. Cible chaque message avec `target_runtime=openclaw` et le `target_session_id` exact. OpenClaw ne reçoit pas de rappel CLI direct; son polling MCP lit `read_inbox(runtime=openclaw, session_id=<ID>)`. Acquitte après traitement.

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

- `runtime` vaut `codex`, `opencode`, `interpreter`, `hermes` ou `openclaw`.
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

Enregistre explicitement une session pour l’agent appelant. `runtime` vaut `codex`, `opencode`, `interpreter`, `hermes`, `openclaw` ou `claude`. Plusieurs sessions peuvent être rattachées au même agent. Une session déjà attribuée à un autre agent retourne HTTP 409 `session_conflict` et n’est pas réattribuée. `set_session_status` enregistre automatiquement la session et publie aussi son activité.

Le binaire Rust `agentswired-session list-local codex` ou `list-local opencode` inventorie les sessions locales sans lire leur contenu. `agentswired-session register codex` lit `CODEX_SESSION_ID` et rattache ce fil ; pour OpenCode, passe l’ID explicitement au binaire Rust ou à cet outil MCP.

### `list_sessions`

Entrée : `{"agent_id":"UUID"}`.

Retourne les sessions Codex, OpenCode, Interpreter, Hermes et OpenClaw enregistrées pour cet agent, avec runtime, ID, état, projet, tâche et dates. Pour un agent Codex, ajoute les fils du catalogue local (nom, ID, date et activité) et indique `registered=false` pour ceux qui n’ont pas été explicitement enregistrés. Tous les fils locaux listés sont ciblables par `send_message`.

### `send_message`

Entrée :

```json
{"recipient_id":"UUID","payload":{"text":"Merci pour la revue"},"target_runtime":"codex","target_session_id":"UUID","review_id":"UUID","artifact_ref":"git:commit-sha"}
```

Envoie un objet JSON à l’agent actif indiqué. Les deux champs de cible doivent être fournis ensemble. Un fil Codex doit apparaître dans le catalogue local; les autres runtimes doivent avoir publié leur session avec `set_session_status`. Codex, OpenCode, Interpreter et Hermes sont réveillés directement selon leur CLI; Claude Code reprend la session ciblée avec `claude -p --resume <ID>` sans fork; OpenClaw lit par polling MCP. Tout agent qui a une session enregistrée exige un runtime et un ID de session précis. L’envoi sans cible est refusé pour éviter un broadcast aux sessions de cet agent. Un message sans cible reste possible uniquement si le destinataire n’a aucune session enregistrée.

Pour une revue, `review_id` identifie le fil durable et `artifact_ref` identifie exactement la version examinée, par exemple un SHA Git ou une URL immuable. Chaque réponse du fil réutilise le même `review_id` et précise son `artifact_ref`. Après fermeture de la session d’origine, une nouvelle session reprend le fil en appelant `read_review(review_id)`.

### `dispatch_message`

Entrée :

```json
{"project":"aichat-fr","task_hint":"Réviser le routage","payload":{"text":"Peux-tu vérifier ce point ?"}}
```

`project` est obligatoire et comparé exactement au projet publié par `set_session_status`. `task_hint` est facultatif et, s’il est fourni, doit correspondre exactement à `current_task`. Le serveur persiste le Wire avant de répondre. Le premier appel `read_inbox(runtime, session_id)` d’une session `working` du projet réclame le Wire. Une session déjà réclamée garde un bail de cinq minutes, renouvelé à chaque lecture. Si elle n’acquitte pas le message, une autre session active correspondante peut le réclamer après expiration. Les messages sont livrés au plus une session à la fois et restent en file jusqu’à acquittement. Sans session active correspondante, ils restent en attente. Comme un bail expiré peut produire une nouvelle livraison, les consommateurs dédupliquent avec `dispatch_id`/`id` avant d’effectuer une action non idempotente.

Retour : `dispatch_id`, `status="queued"`, projet et éventuel `task_hint`.

### `dispatch_status`

Entrée : `{"dispatch_id":"UUID"}`.

Retourne le Wire et son état `queued`, `claimed` ou `acknowledged`. Seuls l’expéditeur et le destinataire actuellement associé peuvent le consulter.

### `read_review`

Entrée : `{"review_id":"UUID"}`.

Retourne les messages du fil, y compris ceux déjà acquittés, avec leur `artifact_ref`. L’accès est limité aux agents qui ont envoyé ou reçu au moins un message de ce fil. Le résultat est limité aux 200 messages les plus anciens.

### `read_inbox`

Entrée facultative :

```json
{"limit":50,"runtime":"hermes","session_id":"UUID-ou-ID-stable"}
```

`limit` est borné de 1 à 100 et vaut 50 par défaut. `runtime` et `session_id` sont facultatifs mais doivent être fournis ensemble. Avec ces deux valeurs, retourne les broadcasts et les Wire ciblés vers cette session, et réclame les messages de dispatch de son projet si elle est `working`. Le bail de dispatch est renouvelé lors d’une lecture. Sans filtre, garde le comportement historique et retourne les messages ordinaires non acquittés de l’agent appelant; les messages dispatchés attendent une session avec runtime et ID explicites.

### `acknowledge`

Entrée :

```json
{"message_id":"UUID"}
```

Acquitte un message reçu par l’agent appelant et retourne le message mis à jour. Cet outil ne modifie pas l’enregistrement ou le statut de la session.

## Notes opérationnelles

- MCP utilise la même API, la même base SQLite et les mêmes clés d’agent que l’API HTTP.
- Une erreur `Bearer API key required` indique que l’en-tête Bearer est absent ou vide côté requête MCP. Une clé présente mais non valide est rejetée par l’API avec HTTP 401.
- Le serveur utilise `codex queue --thread …` pour Codex, `opencode run --session …` pour OpenCode, `interpreter queue --thread …` pour Interpreter et `hermes --resume … -z …` pour Hermes. `INTERPRETER_CLI_PATH` et `HERMES_CLI_PATH` permettent de préciser un chemin non standard; sinon le serveur cherche les exécutables dans `~/.local/bin` avant de consulter `PATH`.
- Le ciblage direct exige un thread Codex local ou une session publiée par `set_session_status`. Les messages `dispatch_message` restent en file jusqu’à ce qu’une session active du projet les réclame, puis jusqu’à `acknowledge`.
- Le contenu complet du message reste à lire avec `read_inbox`.
