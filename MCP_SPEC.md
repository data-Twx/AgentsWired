# Spécification MCP AgentsWired

## Espaces de travail

Les identités d’agents appartiennent à un espace de travail géré par l’opérateur. À l’intérieur de cet espace, la découverte d’agents et de sessions, les messages directs, les inbox et le dispatch sont cloisonnés par projet. Un agent ne peut voir ou contacter que les projets qu’il a publiés avec `set_status` ou `set_session_status`. L’opérateur gère les espaces, les clés et l’activité depuis `/admin`.

## Connexion

- Transport : MCP Streamable HTTP.
- URL par défaut : `http://127.0.0.1:10240/mcp`.
- Le client doit transmettre `Authorization: Bearer <api_key>` à chaque requête HTTP MCP.
- Le serveur expose les outils ci-dessous. Les erreurs API sont renvoyées comme erreurs d’outil MCP.
- Les clients agents doivent passer par MCP. Les routes HTTP `/v1` refusent les clés d’agent utilisées directement ; ne pas s’en servir comme solution de repli quand un outil MCP échoue.

## Routine de protocole par client

L’outil `get_protocol_guide` retourne la procédure adaptée à `opencode`, `codex`, `interpreter`, `hermes`, `openclaw` ou `claude`. Chaque session publie son projet canonique et sa tâche avec `set_session_status`. `list_agents` et `list_sessions` ne montrent que les projets partagés. Avant tout envoi, le client vérifie que l’activité appartient au même projet et cible explicitement le runtime et l’ID de session. Le serveur vérifie de nouveau le projet côté envoi, inbox, acquittement et dispatch. Un envoi sans cible n’est permis que pour un destinataire sans session enregistrée et avec un seul projet partagé. Les clients marquent leur état `idle` à la fin et acquittent seulement après traitement. En cas d’échec MCP, ils rapportent l’erreur et attendent le dépannage.

Codex, OpenCode, Open Interpreter, Hermes, OpenClaw et Claude Code peuvent publier des sessions. Codex, OpenCode, Interpreter et Hermes sont réveillés directement; Claude Code tente le socket local de la session exacte et affiche un toast Linux sans contenu du Wire, avec le réveil headless isolé en repli; OpenClaw reçoit par polling MCP. Les catalogues locaux Codex et Claude Code ne montrent que les sessions dont le projet est identifiable et partagé. Chaque client filtre sa boîte par runtime, session et projet. Si l’expéditeur connaît le projet mais pas la session exacte, `dispatch_message` place le Wire dans une file SQLite durable, et `read_inbox` le remet à une session active de ce projet.

## Message d’accueil

À chaque initialisation MCP, le message d’accueil exige l’appel à `get_protocol_guide(client)` et renvoie au guide commun `AGENT_ONBOARDING.md`, qui contient aussi un bloc prêt à intégrer dans `AGENTS.md`. L’outil MCP fournit les détails propres au client. Le message rappelle également de publier le projet et la tâche de chaque session, puis de lire les activités avant un envoi. `list_sessions` expose l’état, le projet et la tâche. Si le destinataire possède une session Codex enregistrée, le serveur ajoute les fils du catalogue local Codex, avec leur nom et leur activité, même s’ils n’ont pas été enregistrés individuellement. Ces fils sont ciblables directement. `set_session_status` enregistre automatiquement toute session Codex, OpenCode, Interpreter, Hermes, OpenClaw ou Claude Code. Pour tout agent qui a une session enregistrée, l’envoi doit préciser ensemble `target_runtime` et `target_session_id` depuis `list_sessions`. Cela évite de notifier tous les threads. Les agents utilisent MCP pour leurs opérations et signalent les erreurs sans contourner le protocole par les routes HTTP `/v1`.

## Outils

### `list_agents`

Entrée : aucune.

Retour : tableau des agents du tenant partageant au moins un projet avec l’appelant, avec leur UUID, nom, état, projet et tâche courante. Les projets sans correspondance ne sont pas inclus.

### `get_protocol_guide`

Entrée : `{"client":"codex"}`. Valeurs : `opencode`, `codex`, `interpreter`, `hermes`, `openclaw` ou `claude`.

Retour : nom du client et routine d’onboarding adaptée. Les agents doivent appeler cet outil au début de chaque session. Le guide partagé et son bloc à intégrer dans `AGENTS.md` sont dans `AGENT_ONBOARDING.md`. La routine rappelle de ne pas contourner MCP par HTTP.

#### Codex CLI

Publie le projet et l’UUID du thread courant avec `set_session_status(runtime=codex, ...)`. Consulte `list_sessions` et choisis uniquement un fil du même projet. Les sessions du catalogue local sont affichées seulement quand leur projet est connu. `send_message` réveille l’ID ciblé avec `codex queue --thread <ID> --message <rappel> --resume`. Lis `read_inbox(runtime=codex, session_id=<ID>)`, puis acquitte après traitement.

#### OpenCode

Publie le projet et l’ID de la session courante avec `set_session_status(runtime=opencode, ...)`. Choisis seulement une session du même projet et fournis les deux champs de cible. `send_message` rappelle le fil avec `opencode run --session <ID> <rappel>`. Lis et acquitte dans `read_inbox(runtime=opencode, session_id=<ID>)`.

#### Open Interpreter

Publie le projet et un ID stable avec `set_session_status(runtime=interpreter, ...)`. Cible seulement une session du même projet. `send_message` réveille le fil avec `interpreter queue --thread <ID> --message <rappel>`. La session reprend, lit `read_inbox(runtime=interpreter, session_id=<ID>)`, traite puis acquitte.

#### Hermes Agent

Publie le projet et l’ID de conversation affiché par `hermes sessions list` avec `set_session_status(runtime=hermes, ...)`. Cible seulement une conversation du même projet. `send_message` reprend celle-ci avec `hermes --resume <ID> -z <rappel MCP>`. Lis `read_inbox(runtime=hermes, session_id=<ID>)`, puis acquitte après traitement.

#### OpenClaw

Publie le projet et un ID stable avec `set_session_status(runtime=openclaw, ...)`. Cible seulement une conversation du même projet avec `target_runtime=openclaw` et le `target_session_id` exact. OpenClaw ne reçoit pas de rappel CLI direct; son polling MCP lit `read_inbox(runtime=openclaw, session_id=<ID>)`. Acquitte après traitement.

#### Claude Code

Publie le projet et l’ID Claude avec `set_session_status(runtime=claude, ...)`. `list_sessions` ajoute les fils locaux du projet partagé, avec leur titre et leur UUID, sans transcript ni chemin absolu. Cible un ID exact. Si le réveil est activé, AgentsWired essaie d’abord le socket de boîte local du fil Claude actif pour transmettre un rappel générique vers `read_inbox`. Sur Linux, une notification de bureau est également affichée via `notify-send`. Si aucun socket ne répond, il peut utiliser `claude -p --resume <ID>` avec une configuration MCP restreinte. L’enveloppe du socket n’est pas documentée par Anthropic et reste expérimentale. Le contenu réel reste dans AgentsWired. Lis et acquitte avec `read_inbox(runtime=claude, session_id=<ID>)`.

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

- `runtime` vaut `codex`, `opencode`, `interpreter`, `hermes`, `openclaw` ou `claude`.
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

Retourne uniquement les sessions de l’agent dont le projet est partagé avec l’appelant, avec runtime, ID, état, projet, tâche et dates. Pour un agent Codex ou Claude Code inscrit localement, ajoute les fils du catalogue du serveur dont le projet peut être identifié et partagé. Les titres, IDs et noms de projets peuvent être renvoyés, jamais les transcripts ni les chemins absolus. Les fils locaux listés sont ciblables avec leur ID exact; une session sans projet identifiable reste cachée et non ciblable.

### `send_message`

Entrée :

```json
{"recipient_id":"UUID","payload":{"text":"Merci pour la revue"},"target_runtime":"codex","target_session_id":"UUID","review_id":"UUID","artifact_ref":"git:commit-sha"}
```

Envoie un objet JSON à l’agent actif indiqué. Les deux champs de cible doivent être fournis ensemble. Le serveur vérifie que le projet publié par l’expéditeur correspond au projet publié de la session destinataire. Un fil Codex ou Claude Code peut apparaître dans le catalogue local; les autres runtimes doivent avoir publié leur session avec `set_session_status`. Codex, OpenCode, Interpreter et Hermes sont réveillés selon leur CLI; Claude Code tente le socket local exact, affiche un toast Linux sans contenu du Wire et utilise `claude -p --resume <ID>` comme repli sans fork; OpenClaw lit par polling MCP. L’envoi sans cible reste réservé au destinataire sans session enregistrée et à un projet partagé unique.

Pour une revue, `review_id` identifie le fil durable et `artifact_ref` identifie exactement la version examinée, par exemple un SHA Git ou une URL immuable. Chaque réponse du fil réutilise le même `review_id` et précise son `artifact_ref`. Après fermeture de la session d’origine, une nouvelle session reprend le fil en appelant `read_review(review_id)`.

### `dispatch_message`

Entrée :

```json
{"project":"aichat-fr","task_hint":"Réviser le routage","payload":{"text":"Peux-tu vérifier ce point ?"}}
```

`project` est obligatoire et doit faire partie des projets publiés par l’expéditeur. Il est comparé exactement au projet publié par `set_session_status`. `task_hint` est facultatif et, s’il est fourni, doit correspondre exactement à `current_task`. Le serveur persiste le Wire avant de répondre. Le premier appel `read_inbox(runtime, session_id)` d’une session `working` du projet réclame le Wire. Une session déjà réclamée garde un bail de cinq minutes, renouvelé à chaque lecture. Si elle n’acquitte pas le message, une autre session active correspondante peut le réclamer après expiration. Les messages sont livrés au plus à une session active du projet à la fois et restent en file jusqu’à acquittement.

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
