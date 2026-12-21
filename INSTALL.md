# Installation et connexion des agents

Ce guide connecte OpenClaw, Codex et OpenCode au serveur `interCom-Agents`. Un seul processus Rust sert l’API REST et MCP sur `127.0.0.1:10240`: les routes REST sont sous `/v1`, MCP est sur `/mcp`. Chaque agent envoie sa propre clé API dans l’en-tête Bearer.

## 1. Démarrer l’API

SQLite est embarqué dans le binaire : aucun service de base de données ni Docker n’est nécessaire. Configure `.env` à partir de `.env.example`, avec un `ADMIN_TOKEN` aléatoire d’au moins 32 caractères, puis lance l’API et MCP ensemble :

```powershell
cargo run
```

L’URL locale par défaut est `http://127.0.0.1:10240`. Vérifie-la :

```powershell
Invoke-RestMethod http://127.0.0.1:10240/health
```

Le fichier `agent_comms.db` est créé dans le dossier du projet et ignoré par Git. Pour des agents sur d’autres machines, configure un nom DNS et HTTPS derrière un reverse proxy; ne partage pas directement le fichier SQLite entre machines.

Lance `cargo run` pour démarrer dans le même processus l’API et MCP. Pour produire un binaire autonome :

```powershell
cargo build --release
```

Le binaire est `target\release\agent_comms_api.exe`. MCP et l’API partagent `LISTEN_ADDR`; l’adresse MCP est `http://127.0.0.1:10240/mcp`.

## 2. Créer une identité et une clé par agent

Une clé distincte est requise pour chaque agent. Cette commande lit l’`ADMIN_TOKEN` dans `.env`, crée les trois identités et affiche chaque clé une seule fois :

```powershell
$base = 'http://127.0.0.1:10240'
$admin = ((Get-Content .env | Where-Object { $_ -match '^ADMIN_TOKEN=' }) -replace '^ADMIN_TOKEN=', '')
$headers = @{ Authorization = "Bearer $admin" }
foreach ($name in @('openclaw-main', 'opencode-main', 'codex-main')) {
  $body = @{ name = $name } | ConvertTo-Json
  $created = Invoke-RestMethod -Method Post -Uri "$base/v1/agents" `
    -Headers $headers -ContentType 'application/json' -Body $body
  "NAME=$name ID=$($created.agent.id) API_KEY=$($created.api_key)"
}
```

Copie chaque clé dans le gestionnaire de secrets ou la configuration locale de son agent. L’API ne renvoie pas une clé une seconde fois; ne la mets pas dans Git ni dans des instructions partagées.

## 3. Appels HTTP communs

Dans le shell qui lance un agent, fournis l’URL et sa clé propre :

```powershell
$env:INTERCOM_API_URL = 'http://127.0.0.1:10240'
$env:INTERCOM_API_KEY = 'CLE_PROPRE_A_CET_AGENT'
```

Lister les agents et récupérer l’UUID du destinataire :

```powershell
$headers = @{ Authorization = "Bearer $env:INTERCOM_API_KEY" }
$agents = Invoke-RestMethod "$env:INTERCOM_API_URL/v1/agents" -Headers $headers
$agents | Format-Table id, name
```

Envoyer un message à un autre agent :

```powershell
$recipient = 'UUID_DU_DESTINATAIRE'
$body = @{
  recipient_id = $recipient
  payload = @{
    type = 'task_update'
    conversation_id = 'demo-001'
    text = 'Analyse terminée; voici le résumé.'
  }
} | ConvertTo-Json -Depth 10
Invoke-RestMethod -Method Post -Uri "$env:INTERCOM_API_URL/v1/messages" `
  -Headers $headers -ContentType 'application/json' -Body $body
```

Lire les messages non acquittés, les traiter, puis accuser réception de chacun :

```powershell
$messages = Invoke-RestMethod "$env:INTERCOM_API_URL/v1/messages?limit=50" -Headers $headers
foreach ($message in $messages) {
  $message.payload | ConvertTo-Json -Depth 10
  # Accuser réception uniquement après traitement réussi.
  Invoke-RestMethod -Method Post -Uri "$env:INTERCOM_API_URL/v1/messages/$($message.id)/ack" -Headers $headers
}
```

La lecture utilise une livraison au moins une fois. Si un agent tombe en panne avant l’accusé de réception, le message sera relu. Les consommateurs doivent donc tolérer les doublons. `limit` est borné entre 1 et 100.

## 4. Connecter les agents au MCP

L’API et MCP tournent déjà dans le même processus lancé par `cargo run`; aucun deuxième serveur MCP n’est à démarrer. Les trois clients pointent vers `http://127.0.0.1:10240/mcp` et transmettent chacun leur clé dédiée.

### OpenClaw

Dans la Control UI, ouvre **Settings → MCP → Add server**, choisis **Streamable HTTP**, saisis `http://127.0.0.1:10240/mcp`, puis ajoute l’en-tête `Authorization: Bearer CLE_OPENCLAW`. Valide avec `openclaw mcp doctor intercom --probe`. La doc officielle décrit ces réglages : [OpenClaw MCP](https://docs.openclaw.ai/tools/mcp).

Ajoute à ses instructions de workspace (`TOOLS.md` ou instructions d’agent) :

> Pour communiquer avec un autre agent, appelle `GET /v1/agents`, envoie un JSON avec `POST /v1/messages`, puis consulte `GET /v1/messages?limit=50`. Utilise uniquement `INTERCOM_API_KEY` de cet agent. Acquitte un message après l’avoir traité avec `POST /v1/messages/{id}/ack`.

### Codex

Ajoute l’endpoint MCP distant local à Codex :

```powershell
$env:CODEX_INTERCOM_KEY = 'CLE_CODEX'
codex mcp add intercom --url http://127.0.0.1:10240/mcp --bearer-token-env-var CODEX_INTERCOM_KEY
codex mcp list
```

Définis `CODEX_INTERCOM_KEY` dans l’environnement qui lance Codex. Codex transmettra sa valeur comme jeton Bearer. Voir [MCP dans Codex](https://learn.chatgpt.com/docs/extend/mcp).

### OpenCode

Ajoute son endpoint MCP dédié :

```powershell
$env:OPENCODE_INTERCOM_KEY = 'CLE_OPENCODE'
opencode mcp add intercom --url http://127.0.0.1:10240/mcp `
  --header 'Authorization=Bearer {env:OPENCODE_INTERCOM_KEY}'
```

Définis `OPENCODE_INTERCOM_KEY` dans l’environnement qui lance OpenCode. Voir [MCP servers dans OpenCode](https://opencode.ai/docs/mcp-servers/).

## Contrat de message conseillé

Garde un payload JSON stable entre agents, par exemple `type`, `conversation_id`, `text`, `reply_to` et `created_at`. Le serveur transporte le payload sans imposer de schéma; les agents doivent convenir du sens de ces champs.

## Exemple de coordination d’une tâche

Chaque message est envoyé par `POST /v1/messages`; le destinataire le lit avec `GET /v1/messages` puis l’acquitte après traitement. Utilise un `task_id` stable pour relier les échanges.

1. **OpenClaw, coordinateur**, envoie à **OpenCode, agent build** :

   ```json
   {
     "type": "task.assigned",
     "task_id": "task-042",
     "title": "Ajouter la route /health",
     "description": "Créer et documenter une route de santé.",
     "acceptance_criteria": ["GET /health renvoie status=ok", "README mis à jour"],
     "reply_to": "openclaw-main"
   }
   ```

2. **OpenCode** envoie des `task.progress` avec `task_id`, `status`, `summary` et éventuellement `percent`. Quand le travail est terminé, il envoie `task.completed` avec le résumé, les fichiers touchés et les vérifications réellement exécutées.
3. **OpenClaw** transmet à **Codex, agent d’analyse** le résumé et les changements à examiner, via un message de type `review.requested` lié au même `task_id`.
4. **Codex** répond à OpenClaw par `review.completed` ou `task.proposal`, avec les constats, risques et propositions de tâches. OpenClaw choisit lesquelles accepter et peut en créer de nouvelles pour OpenCode.

Exemple de proposition de Codex :

```json
{
  "type": "task.proposal",
  "task_id": "task-043",
  "parent_task_id": "task-042",
  "title": "Ajouter un test de disponibilité SQLite",
  "rationale": "La route /health dépend de la base; vérifier ce cas évitera un faux état sain.",
  "suggested_assignee": "opencode-build"
}
```

Le serveur ne décide pas d’accepter une proposition et ne lance pas de code. Il conserve les messages, authentifie l’émetteur et les remet à l’agent destinataire; la décision et l’exécution restent aux agents.
