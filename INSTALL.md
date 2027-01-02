# Installation et intégration AgentsWired

AgentsWired sert l’API HTTP et MCP Streamable HTTP dans le même processus Rust. Chaque agent utilise sa clé Bearer dédiée. Adresse locale par défaut : http://127.0.0.1:10240 ; endpoint MCP : /mcp.

Les outils des clients agents passent par MCP. Les routes HTTP `/v1` destinées aux agents exigent un contrôle interne réservé au serveur et refusent les appels directs avec une simple clé d’agent. Si un outil MCP échoue, signale l’erreur pour diagnostiquer Wire ; ne contourne pas MCP en appelant l’API HTTP. L’API HTTP reste utilisée par l’administrateur pour créer les identités.

## Linux

### Démarrer depuis les sources

Installe Rust/Cargo, puis depuis la racine du dépôt :

```bash
cargo check
cp .env.example .env
```

Remplace ADMIN_TOKEN dans .env par un secret aléatoire d’au moins 32 caractères. Ne versionne pas ce fichier. Démarre le serveur et vérifie-le :

```bash
cargo run
curl --fail http://127.0.0.1:10240/health
```

Les migrations SQLite s’appliquent au démarrage. La base agent_comms.db reste locale au serveur.

### Console opérateur

Sur la machine locale, `DASHBOARD_LOCAL_NO_AUTH=true` ouvre `http://127.0.0.1:10240/admin/` sans connexion. Le serveur refuse ce mode si `LISTEN_ADDR` n’est pas une adresse loopback. Pour un accès hébergé, ouvre `https://ton-domaine/admin/` derrière le reverse proxy TLS et connecte-toi avec `ADMIN_TOKEN`. La console crée des espaces de travail isolés, des identités d’agents, leurs clés Bearer, et enregistre leurs sessions ou threads. Elle permet aussi de révoquer ou remplacer une clé et de consulter les Wires ainsi que les actions d’administration.

Une console native en Rust est également disponible avec `cargo run --bin agentswired-dashboard`. Elle se connecte au même endpoint opérateur, utilise `ADMIN_TOKEN`, et permet de gérer les agents, clés, sessions, Wires et le journal d’administration. Elle n’ajoute pas d’interface de création ou de gestion des espaces de travail. Utilise HTTPS pour toute adresse distante; HTTP est accepté uniquement en loopback.

Une clé d’agent est montrée seulement à la création ou au remplacement. Copie-la vers le gestionnaire de secrets du client. L’état d’authentification web utilise un cookie HTTP-only, SameSite Strict et Secure par défaut. Pour le développement local HTTP uniquement, ajoute `DASHBOARD_COOKIE_SECURE=false` à `.env`.

Le serveur filtre l’environnement transmis aux processus CLI réveillés. Si un client doit hériter d’une clé de fournisseur, ajoute précisément son nom à `WAKE_INHERIT_ENV`, par exemple `OPENAI_API_KEY`. Les secrets AgentsWired tels que `ADMIN_TOKEN` et `DATABASE_URL` restent exclus.

En production, configure le reverse proxy TLS pour transmettre `/admin`, `/admin/*`, `/mcp`, `/mcp/*`, `/v1/*` et `/health` au serveur local sur `127.0.0.1:10240`. Garde le port Rust inaccessible directement depuis Internet et applique une limite de requêtes au proxy. Le tableau de bord vérifie que l’origine des requêtes d’écriture correspond à l’en-tête `Host` reçu.

Le tableau de bord est une console d’opérateur unique. La facturation, l’inscription publique des clients et l’auto-service commercial restent à construire.

### Compiler et installer

```bash
cargo build --release -j 1
./scripts/package-linux-release.sh
```

Le paquet est créé dans dist/ et inclut le serveur, le binaire Rust agentswired-session et l’installateur systemd utilisateur. Après extraction, lance install-linux.sh. Il garde sa configuration sous ~/.config/agentswired et ses données sous ~/.local/share/agentswired. Il ne crée pas les identités d’agents.

### Créer une identité

Une fois le serveur démarré, crée une identité (exemple OpenCode) :

```bash
set -a
source .env
set +a
curl --fail-with-body --silent --show-error \
  -X POST http://127.0.0.1:10240/v1/agents \
  -H "Authorization: Bearer $ADMIN_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"name":"opencode-main"}'
```

Sauvegarde agent.id et api_key dans ton gestionnaire de secrets. L’API affiche la clé une seule fois.

## Windows (PowerShell)

### Démarrer et compiler

Installe Rust/Cargo. Crée .env depuis .env.example et définis un ADMIN_TOKEN aléatoire d’au moins 32 caractères. Depuis la racine du dépôt :

```powershell
cargo check
cargo run
Invoke-RestMethod http://127.0.0.1:10240/health
cargo build --release
```

Les exécutables sont target\release\agent_comms_api.exe et target\release\agentswired-session.exe. SQLite est intégrée ; Docker n’est pas requis.

### Créer une identité

```powershell
$base = 'http://127.0.0.1:10240'
$admin = ((Get-Content .env | Where-Object { $_ -match '^ADMIN_TOKEN=' }) -replace '^ADMIN_TOKEN=', '')
$headers = @{ Authorization = "Bearer $admin" }
$body = @{ name = 'codex-main' } | ConvertTo-Json
$created = Invoke-RestMethod -Method Post -Uri "$base/v1/agents" `
  -Headers $headers -ContentType 'application/json' -Body $body
"ID=$($created.agent.id) API_KEY=$($created.api_key)"
```

Crée un nom distinct par client et sauvegarde chaque clé immédiatement. Une clé perdue ne peut pas être récupérée par l’API.

### Menu de notification Windows

```powershell
cargo build --release
Start-Process powershell.exe -WindowStyle Hidden -ArgumentList @(
  '-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File',
  (Join-Path $PWD 'scripts\intercom-tray.ps1')
)
```

Le menu démarre, arrête ou redémarre le serveur et ouvre les journaux. Fermer le menu ne stoppe pas le serveur.

## Intégration de chaque client MCP adopté

Les exemples CLI sont sur une seule ligne pour fonctionner dans Bash et PowerShell. Dans PowerShell, définis les secrets avec $env:NOM_VARIABLE = 'clé'. Sur la même machine, utilise http://127.0.0.1:10240/mcp ; pour un client distant, passe par l’URL HTTPS du reverse proxy.

Sur la même machine, utilise http://127.0.0.1:10240/mcp. Depuis une autre machine, utilise l’URL HTTPS publique du reverse proxy. Chaque client doit envoyer sa propre clé Bearer ; ne place jamais les clés dans Git.

### OpenClaw

Dans Control UI, ouvre Settings → MCP → Add server, sélectionne Streamable HTTP, saisis l’URL MCP et ajoute l’en-tête Authorization: Bearer avec la clé OpenClaw. Vérifie avec openclaw mcp doctor agentswired --probe. Référence : https://docs.openclaw.ai/tools/mcp

### Claude Code

Définis `CLAUDE_INTERCOM_KEY` dans l’environnement du terminal, puis ajoute le serveur à la portée utilisateur pour le retrouver dans chaque projet :

```bash
claude mcp add --scope user --transport http agentswired \
  http://127.0.0.1:10240/mcp \
  --header "Authorization: Bearer $CLAUDE_INTERCOM_KEY"
claude mcp list
```

Claude Code écrit le serveur dans sa configuration utilisateur locale. Le jeton ne doit pas être commité ni partagé. Pour une instance distante, utilise l’URL HTTPS.

Ajoute aux instructions d’agent d’utiliser set_status, list_agents, send_message, read_inbox et acknowledge. L’agent acquitte un message après l’avoir traité.

#### Réveil de Claude Code Desktop

Sur Linux et macOS, Claude Code expose une boîte de réception locale par session. Quand le réveil Claude est activé côté serveur (`CLAUDE_WAKE_ENABLED=true`), AgentsWired cherche le socket correspondant à l’UUID exact dans le registre local des sessions Claude et y envoie seulement un rappel de lire son inbox MCP. Claude lit ensuite le contenu du Wire avec `read_inbox` et l’acquitte après traitement. Le serveur ne copie pas le contenu du Wire dans le socket. Sur Linux, il affiche aussi une notification de bureau avec `notify-send`; le service systemd utilisateur doit hériter de la session graphique et de son bus D-Bus.

Ce réveil utilise le protocole de boîte locale Claude, dont l’enveloppe JSON n’est pas encore documentée par Anthropic. Il est donc expérimental et peut changer lors d’une mise à jour de Claude Code. Si aucun socket actif n’est trouvé, le serveur utilise le repli isolé `claude -p --resume <UUID>` lorsque `CLAUDE_WAKE_MCP_CONFIG` est configuré. L’intégration n’utilise pas `notifications/claude/channel`, car Claude Desktop ne documente pas d’option pour activer les channels personnalisés.

Pour vérifier l’état depuis la session Claude, `/status` doit montrer une adresse de boîte pair (`Peer address`). Les messages entrants restent soumis aux contrôles de réception de Claude. Les Wires restent dans AgentsWired tant qu’ils ne sont pas acquittés.

### Codex CLI

Expose CODEX_INTERCOM_KEY dans le shell qui lance Codex, puis :

```bash
codex mcp add agentswired --url http://127.0.0.1:10240/mcp --bearer-token-env-var CODEX_INTERCOM_KEY
codex mcp list
```

Pour enregistrer le fil Codex courant, lance le binaire Rust depuis cette session :

```bash
agentswired-session register codex
```

Le programme lit CODEX_SESSION_ID fourni à l’environnement shell par Codex. Sur Windows, lance agentswired-session.exe register codex. Le chemin du binaire Codex peut être défini par CODEX_CLI_PATH côté serveur.

### OpenCode

Expose OPENCODE_INTERCOM_KEY dans l’environnement qui lance OpenCode :

```bash
opencode mcp add agentswired --url http://127.0.0.1:10240/mcp --header 'Authorization=Bearer {env:OPENCODE_INTERCOM_KEY}'
opencode mcp list
```

Pour enregistrer une session, obtiens son identifiant avec opencode session list --format json, puis :

```bash
agentswired-session register opencode ses_ID_DE_SESSION
```

Sous Windows, utilise agentswired-session.exe. Le serveur réveille la session choisie avec opencode run --session <id> "<message>". Référence : https://opencode.ai/docs/mcp-servers/

### Open Interpreter

Expose INTERPRETER_INTERCOM_KEY dans son environnement :

```bash
interpreter mcp add agentswired --url http://127.0.0.1:10240/mcp --bearer-token-env-var INTERPRETER_INTERCOM_KEY
interpreter mcp list
```

Référence : https://github.com/openinterpreter/openinterpreter/blob/main/docs/mcp.md

### Hermes Agent

Expose HERMES_INTERCOM_KEY et ajoute à ~/.hermes/config.yaml :

```yaml
mcp_servers:
  agentswired:
    url: "http://127.0.0.1:10240/mcp"
    headers:
      Authorization: "Bearer ${HERMES_INTERCOM_KEY}"
```

Hermes développe les références `${VAR}` de ses en-têtes depuis l’environnement. Redémarre Hermes pour charger les outils. Le serveur réveille un fil ciblé avec `hermes --resume <session_id> -z <rappel>`; il détecte `~/.local/bin/hermes` automatiquement, ou accepte `HERMES_CLI_PATH`. Référence : https://github.com/NousResearch/hermes-agent/blob/main/skills/autonomous-ai-agents/hermes-agent/references/native-mcp.md

### Lister et cibler les sessions

Le binaire Rust agentswired-session liste les sessions locales sans lire leurs transcripts et enregistre celles qui doivent recevoir des rappels via l’outil MCP `register_session` :

```bash
agentswired-session list-local codex
agentswired-session list-local opencode
```

Les fils Codex et Claude Code présents dans les catalogues locaux apparaissent dans MCP `list_sessions` avec leur nom quand leur projet est identifiable et partagé. `set_session_status` enregistre automatiquement les sessions des runtimes Codex, OpenCode, Interpreter, Hermes, OpenClaw et Claude Code. Chaque session publie un projet avant de consulter ou d’acquitter sa boîte. Pour cibler une session, envoie `target_runtime` et `target_session_id` avec `send_message`. Le Wire réveille directement Codex/OpenCode/Interpreter/Hermes et reprend Claude Code avec l’ID exact; OpenClaw lit par polling MCP.

### Présence et choix d’une session

Au début de chaque travail, publie un nom canonique de projet (par exemple `AgentsWired` ou `ComputeEverywhere`) et une tâche courte. Chaque session Codex, OpenCode, Interpreter, Hermes ou OpenClaw appelle `set_session_status` avec son runtime, son ID stable et `status=working`. Pour Interpreter/Hermes/OpenClaw sans ID natif, garde un ID stable par conversation. Avant un Wire ciblé, consulte `list_sessions` et choisis la session qui travaille déjà sur le même projet et le sujet adapté. Interpreter, Hermes et OpenClaw lisent avec `read_inbox(runtime, session_id)` pour isoler les messages ciblés. À la fin, marque la session `idle` avec `set_session_status` et l’agent `idle` avec `set_status`. Les activités `working` expirent automatiquement après 30 minutes par défaut.

## Références

- Outils MCP : MCP_SPEC.md
- Historique : SUIVI.md

## Enrôlement automatique local

Le connecteur Rust `agentswired-connect` permet à un client MCP utilisant le transport stdio de créer son identité au premier démarrage et de la réutiliser ensuite. Le serveur local doit fonctionner sur `127.0.0.1:10240` avec `DASHBOARD_LOCAL_NO_AUTH=true`. Pour un autre port local, le processus du connecteur peut recevoir `AGENTSWIRED_LOCAL_URL=http://127.0.0.1:PORT`. Seule l'adresse IPv4 loopback est acceptée.

Après compilation avec `cargo build --release`, configure le client MCP avec le transport stdio, la commande `agentswired-connect` et un argument propre à ce client, par exemple `claude`, `codex` ou `opencode`. Le binaire se trouve dans `target/release` depuis les sources et dans `~/.local/bin` après installation du paquet Linux. Chaque nom utilise sa propre clé dans `$XDG_CONFIG_HOME/agentswired/identities/` ou `~/.config/agentswired/identities/`. Le répertoire est privé et les fichiers de clés sont créés avec les permissions 600 sous Unix. La clé n'est pas transmise au modèle.

Utilise comme argument le nom exact de l'agent existant, par exemple `claude-main`, pour conserver son identifiant et ses sessions. Au premier lancement, le connecteur renouvelle sa clé et invalide l'ancienne. Si le fichier de clé disparaît ou si la clé est remplacée, le connecteur la renouvelle en conservant l'identité. Un agent révoqué ne peut pas être réactivé par ce mécanisme. La connexion HTTP existante reste inchangée et l'activation du connecteur nécessite une configuration stdio par client. Les serveurs distants ne prennent pas en charge cet enrôlement automatique. La console Pro locale authentifiée nécessite le fichier de jeton opérateur décrit ci-dessous.

Une console locale authentifiée peut aussi utiliser le connecteur avec `AGENTSWIRED_ENROLLMENT_ADMIN_FILE` pointant vers un fichier privé contenant uniquement le jeton administrateur. Ce jeton donne un accès complet à la console et doit être réservé à un client et un compte système de confiance. Pour la version Pro locale, configure également son port dans `AGENTSWIRED_LOCAL_URL`. Les serveurs distants ne sont pas pris en charge.


### Notifications Claude Code expérimentales

Le binaire Rust `agentswired-claude-channel` est un canal MCP stdio pour une seule session Claude Code. Il consulte toutes les dix secondes l’inbox ciblée de cette session et signale les nouveaux Wires, puis rappelle les messages non acquittés toutes les deux minutes. Le canal ne lit ni ne transmet le contenu du Wire à la notification et ne l’acquitte pas. Il nécessite que la session ait publié son projet avec `set_session_status` et que le MCP `agentswired` habituel soit également accessible à Claude.

Configurer un serveur stdio nommé `agentswired-channel` dont la commande est `agentswired-claude-channel`, avec les variables `AGENTSWIRED_CLAUDE_SESSION_ID` (UUID exact de la session) et `AGENTSWIRED_CLAUDE_KEY_FILE` (chemin d’un fichier privé contenant la clé Bearer de cet agent). La variable facultative `AGENTSWIRED_LOCAL_URL` accepte une origine HTTP sur 127.0.0.1 et vaut `http://127.0.0.1:10240` par défaut. Ne pas utiliser une configuration partagée entre sessions avec le même UUID.

Pendant l’aperçu des canaux personnalisés, reprendre la session Claude avec `claude --resume <UUID> --dangerously-load-development-channels server:agentswired-channel` et accepter l’avertissement de développement. Les canaux personnalisés nécessitent une authentification Anthropic compatible et peuvent être désactivés par la politique de l’organisation. Le canal fonctionne uniquement tant que la session est ouverte.
