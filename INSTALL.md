# Installation et connexion des agents

Ce guide connecte OpenClaw, Codex et OpenCode au serveur `interCom-Agents`. Le serveur expose une API HTTP REST; il ne parle pas MCP. Chaque agent doit donc disposer d’un outil shell/commande lui permettant d’appeler HTTP. Les intégrations MCP directes de Codex et OpenCode ne peuvent pas se connecter à cette API sans adaptateur MCP.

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

Lance OpenClaw depuis le PowerShell où `INTERCOM_API_URL` et `INTERCOM_API_KEY` sont définis. Autorise son outil de commande `exec` selon la politique de ton installation. Ajoute à ses instructions de workspace (`TOOLS.md` ou instructions d’agent) :

> Pour communiquer avec un autre agent, appelle `GET /v1/agents`, envoie un JSON avec `POST /v1/messages`, puis consulte `GET /v1/messages?limit=50`. Utilise uniquement `INTERCOM_API_KEY` de cet agent. Acquitte un message après l’avoir traité avec `POST /v1/messages/{id}/ack`.

La documentation OpenClaw décrit les outils disponibles et leurs politiques : [OpenClaw Tools](https://docs.openclaw.ai/tools/index.html).

### Codex

Dans le même PowerShell, définis la clé propre à Codex puis lance-le dans le dépôt concerné :

```powershell
$env:INTERCOM_API_URL = 'http://127.0.0.1:8080'
$env:INTERCOM_API_KEY = 'CLE_DE_CODEX'
codex
```

Dans l’`AGENTS.md` du projet de travail de Codex, indique les routes ci-dessus et demande-lui d’utiliser son outil shell pour les appels HTTP. La configuration MCP Codex (`codex mcp add` ou `config.toml`) ne prend pas directement une API REST; elle nécessite un serveur MCP compatible. Voir [MCP dans Codex](https://learn.chatgpt.com/docs/extend/mcp).

### OpenCode

Lance OpenCode depuis un PowerShell où se trouvent l’URL et la clé propre à OpenCode :

```powershell
$env:INTERCOM_API_URL = 'http://127.0.0.1:8080'
$env:INTERCOM_API_KEY = 'CLE_D_OPENCODE'
opencode
```

Demande-lui d’utiliser son outil terminal pour les appels REST. La configuration MCP d’OpenCode ne se connecte pas directement à une API REST qui n’implémente pas MCP; il faut un adaptateur si tu veux l’exposer comme serveur MCP. Voir [MCP servers dans OpenCode](https://opencode.ai/docs/mcp-servers/).

## Contrat de message conseillé

Garde un payload JSON stable entre agents, par exemple `type`, `conversation_id`, `text`, `reply_to` et `created_at`. Le serveur transporte le payload sans imposer de schéma; les agents doivent convenir du sens de ces champs.
