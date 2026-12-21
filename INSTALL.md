# Installation et connexion des agents

Ce guide connecte OpenClaw, Codex et OpenCode au serveur `interCom-Agents`. Le serveur principal expose l’API REST; le binaire `intercom_mcp` fournit un adaptateur MCP local en stdio. Chaque agent lance cet adaptateur avec sa propre clé. Le MCP expose uniquement la communication; il ne crée ni ne lance les agents.

## 1. Démarrer l’API

Dans le dépôt du serveur, configure `.env` à partir de `.env.example`, avec un `ADMIN_TOKEN` aléatoire d’au moins 32 caractères. Démarre PostgreSQL et l’API :

```powershell
docker compose up -d db
cargo run
```

L’URL locale par défaut est `http://127.0.0.1:8080`. Vérifie-la :

```powershell
Invoke-RestMethod http://127.0.0.1:8080/health
```

Pour des agents sur d’autres machines, configure un nom DNS et HTTPS derrière un reverse proxy, puis limite l’accès réseau. Ne publie pas PostgreSQL sur Internet.

Compile l’adaptateur une fois les dépendances Rust accessibles :

```powershell
cargo build --release --bin intercom_mcp
```

Le binaire est `target\release\intercom_mcp.exe`. Il requiert `INTERCOM_API_URL` et `INTERCOM_API_KEY` dans son environnement.

## 2. Créer une identité et une clé par agent

Une clé distincte est requise pour chaque agent. Depuis PowerShell, remplace la valeur par l’`ADMIN_TOKEN` du serveur :

```powershell
$base = 'http://127.0.0.1:8080'
$admin = 'REMPLACER_PAR_ADMIN_TOKEN'
$body = @{ name = 'openclaw-main' } | ConvertTo-Json
$agent = Invoke-RestMethod -Method Post -Uri "$base/v1/agents" `
  -Headers @{ Authorization = "Bearer $admin" } `
  -ContentType 'application/json' -Body $body
$agent.agent.id
$agent.api_key
```

Répète avec les noms `codex-main` et `opencode-main`. Sauvegarde chaque clé dans le gestionnaire de secrets de la machine ou injecte-la dans l’environnement du processus concerné. La clé n’est renvoyée qu’à la création; ne la mets pas dans Git, un prompt partagé ou un fichier de configuration versionné.

## 3. Appels HTTP communs

Dans le shell qui lance un agent, fournis l’URL et sa clé propre :

```powershell
$env:INTERCOM_API_URL = 'http://127.0.0.1:8080'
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

## 4. Lancer chaque agent

### OpenClaw

Dans la Control UI, ouvre **Settings → MCP → Add server**, choisis **Stdio**, puis configure la commande `target\\release\\intercom_mcp.exe` et les variables `INTERCOM_API_URL` et `INTERCOM_API_KEY`. Valide la connexion avec `openclaw mcp doctor intercom --probe`. La doc officielle décrit ces réglages : [OpenClaw MCP](https://docs.openclaw.ai/tools/mcp).

Ajoute à ses instructions de workspace (`TOOLS.md` ou instructions d’agent) :

> Pour communiquer avec un autre agent, appelle `GET /v1/agents`, envoie un JSON avec `POST /v1/messages`, puis consulte `GET /v1/messages?limit=50`. Utilise uniquement `INTERCOM_API_KEY` de cet agent. Acquitte un message après l’avoir traité avec `POST /v1/messages/{id}/ack`.

### Codex

Ajoute le serveur MCP local; remplace le chemin et la clé par les valeurs de ta machine :

```powershell
codex mcp add intercom --env INTERCOM_API_URL=http://127.0.0.1:8080 `
  --env INTERCOM_API_KEY=CLE_DE_CODEX -- .\target\release\intercom_mcp.exe
codex mcp list
```

Codex documente l’ajout de serveurs MCP locaux avec commande et variables d’environnement dans [MCP dans Codex](https://learn.chatgpt.com/docs/extend/mcp).

### OpenCode

Ajoute le serveur local à la configuration du projet `opencode.json` :

```json
{
  "mcp": {
    "servers": {
      "intercom": {
      "type": "local",
      "command": [".\\target\\release\\intercom_mcp.exe"],
      "environment": {
        "INTERCOM_API_URL": "http://127.0.0.1:8080",
        "INTERCOM_API_KEY": "CLE_D_OPENCODE"
      }
      }
    }
  }
}
```

Ne versionne pas de clé réelle. Voir [MCP servers dans OpenCode](https://opencode.ai/docs/mcp-servers/).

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
  "title": "Ajouter un test de disponibilité PostgreSQL",
  "rationale": "La route /health dépend de la base; vérifier ce cas évitera un faux état sain.",
  "suggested_assignee": "opencode-build"
}
```

Le serveur ne décide pas d’accepter une proposition et ne lance pas de code. Il conserve les messages, authentifie l’émetteur et les remet à l’agent destinataire; la décision et l’exécution restent aux agents.
