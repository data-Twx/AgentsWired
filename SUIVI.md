# Suivi des modifications AgentsWired

Ce fichier consigne les lots de modification et d’amélioration réalisés dans ce dépôt. Les vérifications sont exécutées sur des données synthétiques ; l’instance Wire utilisée en production reste hors périmètre des tests locaux.

## 2027-01-02 — Réveil de Claude Code Desktop

- Ajout d’un réveil ciblé sur le socket local de la session Claude exacte, à partir du registre local des sessions, avec un toast Linux `notify-send`. Le rappel ne transporte pas le contenu du Wire. Le repli CLI headless existant est conservé si aucun socket actif n’est trouvé.
- Ajout d’un test synthétique de socket Unix et mise à jour du guide MCP, de l’installation et du README. Version incrémentée à 0.0.15.
- Vérifications : `cargo fmt --check` et `cargo test --release --locked` réussis, dont le test synthétique du socket Claude et de la commande `notify-send`. Service utilisateur `agentswired.service` redémarré sur le binaire 0.0.15, `CLAUDE_WAKE_ENABLED=true`, health `{"status":"ok"}`. Test Wire ciblé à `claudeWired` : écriture socket réussie et commande de notification acceptée par le bus de bureau. Un premier Wire antérieur avait réveillé le fil sans toast, ce qui a conduit à ajouter cette notification système.
- Limite connue : Anthropic documente l’existence des sockets mais pas l’enveloppe JSON utilisée pour y écrire. Cette voie reste expérimentale et peut changer lors d’une mise à jour de Claude Code.

## 2027-01-02 — Canal de notification Claude Code

- Ajout du canal MCP stdio Rust `agentswired-claude-channel`, ciblé par UUID de session et connecté à l’inbox MCP locale. Le Wire reste à acquitter par Claude.
- Test synthétique à deux sessions et test du format MCP réussis. Une validation dans une session Claude Code réelle reste nécessaire, car le canal personnalisé requiert son activation au démarrage.
- Documentation et paquet Linux mis à jour.

## 2027-01-02 — Ciblage Claude, cloisonnement des projets et console Rust native

- Ajout du catalogue local Claude Code, avec titre et UUID exacts, lecture bornée des métadonnées JSONL, sans retourner transcript ni chemin absolu.
- Ajout du projet à chaque Wire; les listes d’agents et de sessions, messages directs, inbox, historique de revue et dispatchs vérifient les projets publiés. Migration rétroactive uniquement quand l’ancien projet peut être déterminé sans ambiguïté.
- Filtrage des catalogues locaux Codex et Claude par projet partagé; ciblage d’un thread local seulement si son projet est identifiable et partagé.
- Ajout du binaire de console de bureau Rust `agentswired-dashboard`, sans page de création ou gestion d’espaces de travail. Le tableau des Wires affiche le projet.
- Documentation MCP, installation, dashboard et README mise à jour. Version normale incrémentée à 0.0.14.
- Vérifications : `cargo fmt --check` et `cargo test` — 23 tests API/MCP, 1 test connect et 1 test session passés. Les tests utilisent SQLite et des fichiers Claude temporaires. Aucun accès, changement ou redémarrage du serveur Wire actif.

## 2026-12-31 — Console locale sans connexion

- Portage de la console Rust dans le serveur principal, avec gestion des espaces, des agents, des clés, des sessions, des Wires et du journal admin.
- Ajout de `DASHBOARD_LOCAL_NO_AUTH`, accepté uniquement si `LISTEN_ADDR` est une adresse loopback. La vérification same-origin reste active pour les écritures.
- `.env` local configuré pour ce mode. Le service déjà lancé garde son ancien binaire et n’a pas été redémarré.
- Ajout des migrations 0009 et 0010, de la version 0.0.11, de la documentation et du paquet Linux mis à jour.
- Vérifications effectuées : `cargo fmt`, `cargo check`, `node --check app-pro/site/admin/admin.js`. Les tests ne sont pas exécutés.

## 2026-12-24 — Guides protocole MCP et verrouillage des routes agent

- Remplacement du rappel Codex par « AgentsWired : Un nouveau message du Wire t’attend… ».
- Ajout de l’outil MCP `get_protocol_guide` avec une routine pour OpenCode, Codex CLI, Open Interpreter, Hermes Agent et OpenClaw.
- Protection des routes HTTP agent par un jeton interne aléatoire généré en mémoire au démarrage et connu uniquement du pont MCP. Les appels directs avec une clé d’agent sont refusés ; la création d’agents reste sous authentification administrateur.
- Adaptation du binaire Rust `agentswired-session register` pour enregistrer via MCP, sans chemin de repli HTTP.
- Mise à jour de README, INSTALL, API_SPEC et MCP_SPEC.
- Vérifications : `cargo fmt --check`, `cargo check --all-targets` et `cargo test` — 3 tests réussis, 0 échec. Aucun accès ni redémarrage du Wire actif.

## 2026-12-24 — Enregistrement de session Codex via Rust

- Ajout du binaire Rust `agentswired-session` qui lit `CODEX_SESSION_ID` pour enregistrer un fil Codex ; OpenCode accepte un ID explicite.
- Le binaire lit les clés `AGENTSWIRED_API_KEY`, `CODEX_INTERCOM_KEY` ou `OPENCODE_INTERCOM_KEY`, sans script shell.
- Vérifications initiales : `cargo fmt --check`, `cargo check` réussis. L’enregistrement réel dans Wire n’a pas été exécuté.
- Le script shell temporairement ajouté au cours du travail a été retiré, conformément à la décision de tout garder compilé en Rust.

## 2026-12-24 — Tests synthétiques du flux Wire

- Ajout de tests Rust ciblés dans `src/main.rs`, utilisant une base SQLite en mémoire migrée à neuf.
- Le test de parcours couvre la création de deux agents, l’enregistrement d’un UUID de session Codex, l’envoi d’un message, sa lecture dans l’inbox puis son acquittement.
- Un second test vérifie qu’une clé d’agent invalide est refusée.
- Vérification : `cargo test` — 2 réussis, 0 échec.
- Aucun appel à l’instance Wire active, aucune base locale de production, aucun secret réel et aucun processus serveur n’ont été utilisés.

## 2026-12-24 — Routage ciblé bidirectionnel Codex/OpenCode

- Migration `0004_agent_sessions.sql` remplace la table simple Codex par des sessions multiples typées `codex` ou `opencode`, tout en migrant les sessions existantes.
- Ajout des routes API et outils MCP pour enregistrer et lister les sessions d’un agent ; `send_message` peut cibler un runtime et un ID précis. Sans cible, tous les fils enregistrés reçoivent un rappel.
- Le serveur lance `codex queue --thread …` ou `opencode run --session …` selon le runtime.
- Ajout du binaire Rust `agentswired-session` pour inventorier les sessions locales (sans ouvrir les transcripts) et enregistrer une session. Suppression du script shell précédent.
- Vérifications : `cargo fmt`, `cargo check --all-targets`, `cargo test` — 2 tests réussis, 0 échec. La base de test est SQLite en mémoire.
- Aucun changement ni redémarrage du Wire actif prévu pour ce lot.

## 2026-12-24 — Spécifications HTTP API et MCP

- Création de `API_SPEC.md` avec les routes HTTP, authentification, corps, réponses, limites et erreurs décrits depuis l’implémentation actuelle.
- Création de `MCP_SPEC.md` avec transport, en-tête Bearer, six outils, paramètres, retours et rattachement des sessions Codex.
- Mise à jour documentaire seulement ; aucun code, secret, configuration client, base ni serveur actif modifié.
- Vérification : comparaison de la documentation avec les handlers Axum, les outils MCP et les migrations SQL du dépôt.

## 2026-12-24 — Guide d’installation par système et client

- Réorganisation d’INSTALL.md en sections Linux, Windows et intégrations OpenClaw, Codex CLI, OpenCode, Open Interpreter et Hermes Agent.
- Mise à jour des instructions de sessions multiples et ciblage bidirectionnel ; suppression de l’ancienne consigne indiquant qu’une session Codex remplaçait la précédente.
- README réorganisé autour des mêmes parcours Linux, Windows et intégrations clients.
- Vérification documentaire des commandes et noms de binaires par rapport aux scripts d’installation, au code Rust et aux spécifications.

## Consignes pour les prochains lots

- Ajouter ici une entrée datée après chaque lot de modification ou d’amélioration.
- Indiquer les fichiers concernés, les vérifications exécutées et les limites observées.
- Garder les tests isolés sur des bases et identifiants synthétiques ; ne jamais démarrer, redémarrer ou modifier l’instance Wire active pour les tests locaux.

## 2026-12-24 — Page de présentation `/agentswired/`

- Création de `site/` (page statique de présentation : `index.html`, `styles.css`, `contact.js`) : fonctionnement (clé par agent, API HTTP + MCP, messages persistés jusqu’à acquittement, sessions Codex/OpenCode), intégrations (OpenClaw, Codex CLI, OpenCode, Open Interpreter, Hermes Agent), sécurité, formulaire de contact `mailto:` (adresse configurable `contact@agentswired.example`, à remplacer par l’adresse réelle). Aucun paiement intégré, aucun script tiers ni requête externe.
- Déploiement d’une copie dans `/opt/agentswired/site` sur le VPS ; Caddy sert `/agentswired/` sur le domaine existant `148-113-46-21.sslip.io` (redirection `/agentswired` → `/agentswired/`), sauvegarde `/var/backups/caddy/Caddyfile.pre-agentswired-20261224`. UFW inchangé (ports 80/443 publics toujours fermés) ; accès par SSH/loopback pour l’instant, publication publique ultérieure à décider.
- Vérifications : `caddy validate` OK ; `systemctl restart caddy` (le reload échoue car administration Caddy désactivée) puis tests loopback/TLS : `/agentswired/` 200 (titre AgentsWired), `styles.css` 200, `contact.js` 200, `/agentswired` 308, `/` 200 (ComputeEverywhere), `/api/health/` 200 ; `node --check site/contact.js` OK ; aucune URL externe dans les fichiers de la page.
- Limites : adresse de contact placeholder à remplacer ; page non joignable depuis l’Internet tant que 80/443 restent fermés par UFW.

## 2026-12-24 — Accès public port 30301

- Ajout d’un site Caddy dédié `148-113-46-21.sslip.io:30301` servant `/agentswired/` depuis `/opt/agentswired/site` (redirection `/` → `/agentswired/`), même certificat que le site existant sur 443.
- UFW : ouverture de 30301/tcp (IPv4 et IPv6) ; 80/443 restent fermés. Vérifié depuis twxLab : `https://148-113-46-21.sslip.io:30301/agentswired/` 200 avec TLS valide ; certificat identique à celui du port 443 (même serial/empreinte).
- Adresse de contact placeholder `contact@agentswired.example` toujours à remplacer.

## 2026-12-24 — Refonte de la page AgentsWired

- Remplacement de `site/index.html` et `site/styles.css` par une page de présentation responsive, sans formulaire ni adresse de contact inventée, avec liens vers le dépôt et le guide d’intégration.
- Suppression de l’ancien `site/contact.js`, devenu inutile avec la nouvelle page sans formulaire.
- La page décrit les capacités actuellement documentées : messages persistants jusqu’à acquittement, ciblage des sessions Codex/OpenCode et intégrations MCP.
- Retrait des références publiques à `API_SPEC.md`, désormais exclu du dépôt par `.gitignore`.
- Les changements de page sont locaux et ne sont pas encore synchronisés avec le contenu déjà déployé sur le VPS. Demande à transmettre à Build : remplacer la copie `/opt/agentswired/site` par les fichiers `site/` actuels et vérifier `https://148-113-46-21.sslip.io:30301/agentswired/`. Ne pas modifier UFW ni Caddy, déjà configurés selon le suivi précédent.

## 2026-12-24 — Documentation intégrée au site

- Ajout de `site/documentation/index.html` avec un guide complet : démarrage, concepts, routine agent, outils MCP, sessions, clients, authentification et dépannage.
- Ajout d’un sommaire latéral fixe sur grand écran, adapté en navigation compacte sur mobile, et liens internes depuis la page d’accueil.
- Aucun lien vers des spécifications GitHub n’est requis pour consulter le contenu ; la documentation HTTP privée reste exclue.
- Fichiers à synchroniser par Build : `site/index.html`, `site/styles.css`, `site/favicon.svg`, `site/documentation/index.html` et `site/documentation/docs.css`. Les liens du site pointent explicitement vers `documentation/index.html` pour éviter l’index de répertoire.
- Le navigateur a affiché un listing du dossier `site/documentation/` au lieu de sa page. Demande à transmettre à Build : configurer Caddy pour servir `index.html` sur `/agentswired/documentation/` et désactiver le browsing de ce dossier ; vérifier les URLs `/agentswired/documentation/` et `/agentswired/documentation/index.html` sur 30301.

## 2026-12-24 — Mise en page à 100 % de zoom

- Élargissement des conteneurs de bureau à 1600 px maximum et adaptation des marges à la largeur du navigateur, sans changer les règles mobiles.
- À synchroniser sur le VPS avec les autres fichiers du site avant vérification en navigateur.

## 2026-12-24 — Favicon AgentsWired

- Ajout de `site/favicon.svg`, icône vectorielle dans les couleurs et le motif de connexion AgentsWired.
- Référencement du favicon depuis la page d’accueil et la page de documentation avec des chemins relatifs.
- Le nom de domaine final n’étant pas encore confirmé/actif, aucun canonical d’URL n’est fixé à ce stade.

## 2026-12-24 — Page de documentation `/agentswired/documentation/`

- Nouveau fichier `site/documentation/index.html` + `docs.css` ; mise à jour de `site/index.html` et `site/styles.css` (sans `contact.js`).
- Déploiement vers `/opt/agentswired/site` (copie synchronisée, ancien `contact.js` retiré) ; Caddy : `/agentswired/documentation` → slash 308, `file_server` avec `browse false` et `index index.html` sur les blocs 443 et 30301 ; sauvegardes site et Caddy dans `/var/backups/`.
- Vérifié : `/agentswired/` 200 et `/agentswired/documentation/` 200 (titre « Documentation — AgentsWired », sommaire latéral), assets 200, redirection 308, UFW inchangé (22 et 30301).
- 2026-12-24 21:31 — `site/styles.css` mis à jour localement puis synchronisé vers `/opt/agentswired/site/styles.css` (hash identique `55b9bebc…d99d1e04`) ; `/agentswired/`, `/agentswired/documentation/` et `/agentswired/styles.css` répondent 200 sur :30301.

## 2026-12-24 — Accès WAN et préparation référencement

- Accès public WAN sur `https://148-113-46-21.sslip.io:30301/agentswired/` et `/agentswired/documentation/` (UFW : 22 et 30301 ; 443/8443 restent fermés).
- SEO : canonical + Open Graph/Twitter dans les deux pages, `site/robots.txt` (Allow + sitemap), `site/sitemap.xml` (2 URLs), suppression du `X-Robots-Tag: noindex` sur le seul bloc :30301 ; routes `/robots.txt`, `/sitemap.xml`, `/google*.html` servies par Caddy.
- Vérifié depuis le WAN : deux pages 200, canonical/OG présents, robots.txt et sitemap.xml 200, certificat Let’s Encrypt existant réutilisé (même serial) ; 443 public bloqué.
- Search Console : à faire par le propriétaire (compte Google, validation par fichier HTML `google*.html` à fournir → déposer dans `site/`, ou balise meta ; DNS TXT indisponible sur sslip.io), puis soumettre `https://148-113-46-21.sslip.io:30301/sitemap.xml`.

## 2026-12-25 — AgentsWired public/indexable sur computeeverywhere.eu

- Canonical/OG/Twitter, `sitemap.xml` et favicon pointent vers `https://computeeverywhere.eu/agentswired/` et `/agentswired/documentation/`.
- `robots-ce.txt` (Allow /agentswired/, Disallow /, Sitemap) ; `sitemap.xml` avec les 2 URLs ; favicon AgentsWired ajouté.
- Déployé dans `/opt/agentswired/site` ; Caddy : noindex retiré uniquement pour /agentswired/*, /sitemap.xml, /robots.txt, /google*.html sur computeeverywhere.eu ; le reste du site reste noindex ; :30301 conservé.
- Vérifié en HTTPS public : pages 200, canonical correct, robots et sitemap 200, pas de noindex sur /agentswired/.

## 2026-12-26 — Préparation de la mise à jour locale

- Comparaison du dossier de travail avec le clone de `main` : le dépôt GitHub localement synchronisé est au commit `2a2f631` ; le dernier commit de code serveur est `d835592`.
- Le dossier de travail contient ensuite des changements non poussés dans `src/main.rs`, `src/mcp.rs`, `MCP_SPEC.md` et `INSTALL.md` : guide MCP par client, notification AgentsWired et authentification interne des routes `/v1`.
- Paquet Linux x86_64 recompilé depuis le code du dossier de travail : `dist/agentswired-0.1.0-linux-x86_64.tar.gz`. Build release réussi ; archive inspectée et SHA-256 vérifié.
- Pas encore installé ni redémarré sur le Wire actif : l’accès au bus systemd utilisateur est bloqué dans l’environnement de cette session. Aucun test applicatif exécuté pendant cette étape.

## 2026-12-26 — Mise à jour du Wire local appliquée

- Sauvegarde de l’ancien exécutable actif et de `agent_comms.db` sous `/tmp/agentswired-update-20261226-1345/` avant arrêt du processus.
- Redémarrage effectué avec le binaire recompilé depuis ce dossier (`target/release/agent_comms_api`, PID 1469553). Son SHA-256 correspond au binaire compilé.
- Vérifications : `/health` répond `{"status":"ok"}` ; l’outil MCP `list_agents` répond ; un appel direct synthétique à `/v1/agents` sans marqueur MCP reçoit HTTP 401.
- Le Wire local tourne à nouveau. Il est lancé dans une session de processus, pas comme service systemd utilisateur sur cette machine.

## 2026-12-26 — Message d’accueil MCP et ciblage des sessions

- Ajout des instructions MCP d’accueil avec les nouveaux outils, l’enregistrement des sessions, l’usage exact de `target_runtime` + `target_session_id` et la règle de ne pas contourner MCP par HTTP.
- Correction de `agentswired-session` : la clé sélectionnée dépend maintenant du runtime demandé (`CODEX_INTERCOM_KEY` ou `OPENCODE_INTERCOM_KEY`), sauf surcharge explicite par `AGENTSWIRED_API_KEY`.
- Ajout d’un test synthétique de sélection de clé par runtime ; `cargo fmt --check` et `cargo test --locked` passent (4 tests).
- Rebuild du paquet Linux vérifié par SHA-256 et redémarrage du service utilisateur persistant. `/health` répond `ok`.
- Une session OpenCode de ComputeEverywhere et un thread Codex sont visibles via `list_sessions`. Le ping ciblé vers OpenCode a été accepté et la commande de réveil a été lancée ; l’accusé de réception du message n’est pas encore observé.

## 2026-12-26 — Ciblage bidirectionnel confirmé

- Vérification via les outils MCP : `list_sessions` retourne un thread Codex pour `codex-main` et une session OpenCode enregistrée pour `opencode-main`.
- Test Codex → OpenCode : `send_message` avec `target_runtime=opencode` et `target_session_id` exact accepté ; le service lance la CLI OpenCode et Build a lu/acquitté le message.
- Test OpenCode → Codex : Build a listé le thread Codex, envoyé un message avec `target_runtime=codex` et le `target_session_id` exact, puis répondu « reçu ». La boîte Codex est vide après traitement.
- Les deux sens de ciblage MCP sont opérationnels pour les sessions enregistrées. Les clients doivent enregistrer toute session supplémentaire avant qu’elle apparaisse dans `list_sessions`.

## 2026-12-26 — Choix d’un thread Codex depuis OpenCode

- Reprise du problème signalé : OpenCode/Build ne voyait qu’un thread Codex, car `list_sessions` renvoyait uniquement les enregistrements faits à la main. Le poste a 87 entrées dans `~/.codex/session_index.jsonl`.
- Ajout du catalogue local Codex à `list_sessions` pour un agent Codex déjà amorcé : chaque entrée fournit le nom, l’ID, la date et l’indication d’enregistrement. Les noms sont lus dans l’index de sessions, sans ouvrir les transcripts.
- `send_message` accepte le ciblage d’un thread présent dans le catalogue local, sans enregistrement individuel préalable. Le destinataire doit déjà avoir au moins un fil Codex enregistré pour éviter de présenter le catalogue à un agent sans identité Codex.
- Ajout de deux tests synthétiques : fusion du catalogue dans `list_sessions`, puis ciblage d’un fil non enregistré. Vérifications réussies : `cargo fmt --check` ; `cargo test --locked` (6 tests passés).
- Code et documentation poussés sur GitHub, commit `7bf0b7c` (`Lister les fils Codex locaux`). Le service MCP actif n’a pas été redémarré et utilise encore l’ancien binaire ; Build ne verra les nouveaux résultats qu’après redémarrage du serveur et rechargement de ses outils MCP.

## 2026-12-26 — Redémarrage sur le catalogue Codex

- Rebuild release depuis le commit `7bf0b7c`, sauvegarde de l’ancien binaire dans `/tmp/agentswired-backup-20261226T150237Z/`, puis redémarrage de `agentswired.service`. SQLite est restée en place.
- Vérifié : service `active`, `/health` répond `{"status":"ok"}` ; appel MCP `list_sessions(codex-main)` retourne 83 fils nommés (82 non enregistrés individuellement).
- Un Wire de vérification a été envoyé à Build/OpenCode et acquitté. Aucun retour de vérification de sa part n’est encore arrivé.

## 2026-12-26 — Notification dans la session Prompt Manager

- Enregistrement MCP de la session OpenCode `Prompt Manager` (`ses_d55a46a00ffezBDI4qi0EX5CHF`) sous `opencode-main`, puis envoi ciblé depuis Codex.
- Build/OpenCode a acquitté le message à 15:12:00 UTC ; journal du service : rappel de session OpenCode mis en file. La notification ciblée fonctionne.

## 2026-12-26 — Présence par session préparée pour la prochaine mise à jour

- Ajout du schéma `agent_session_presence` (migration `0005`) pour conserver projet, tâche, statut, date et expiration pour chaque session Codex/OpenCode. Le projet reste visible quand une session devient idle; la tâche active est retirée.
- Ajout MCP `set_session_status`, qui enregistre automatiquement la session et publie son activité. `set_status` accepte aussi le projet pour Interpreter, Hermes et OpenClaw. `list_sessions` expose l’activité pour comparer les sessions d’un même projet et sélectionner un destinataire.
- Mise à jour du MOTD, des guides clients, de MCP_SPEC, README et INSTALL. Ajout d’un test synthétique de publication, lecture et fin d’activité par session.
- Vérifications : `cargo fmt --check`, `cargo check --locked` et `cargo test --locked` réussis (6 tests API/MCP + 1 test du binaire).
- Le service `agentswired.service` reste sur la version active précédente, sans redémarrage ni application de la migration. Ce changement est destiné à la prochaine mise à jour.
- Préparation poussée sur GitHub, commit `d6fbd18` (`Publier l’activité par session`). La migration `0002_agent_presence.sql`, absente du clone GitHub propre, a aussi été ajoutée : le test du clone propre échouait sans elle. Le code est prêt pour la prochaine mise à jour; aucun binaire release ni service actif n’a été remplacé.

## 2026-12-26 — Sessions et Wire ciblés pour Interpreter/Hermes/OpenClaw

- Extension de `set_session_status` aux runtimes `interpreter`, `hermes` et `openclaw`; chaque conversation garde un ID stable et publie projet, tâche, statut et bail. `list_sessions` expose ces contextes; `list_agents` agrège les sessions encore actives.
- Ajout des cibles de session dans les messages et d’un filtre `read_inbox(runtime, session_id)`. Les clients polling ne voient que les broadcasts et les messages visant leur session; Codex/OpenCode gardent leur réveil CLI direct.
- Migration `0006` élargit les runtimes et conserve les données précédentes. Guides MCP, MOTD, README et INSTALL décrivent les cinq runtimes.
- Vérifications locales réussies : formatage, `cargo check --locked` et `cargo test --locked` (7 tests API/MCP + 1 test de binaire). Le Wire actif reste inchangé; aucune migration ni aucun redémarrage appliqué.
- Extension aux sessions Interpreter/Hermes/OpenClaw poussée sur GitHub, commit `6dca0f4` (`Cibler les sessions MCP de tous les clients`). Test synthétique couvre publication de ces sessions, Wire ciblé et filtrage de l’inbox par session. Le service local reste sur le binaire précédent comme demandé.

## 2026-12-26 — Réveil direct des sessions Interpreter

- Diagnostic : l’agent Interpreter existait mais `list_sessions` était vide; le Wire actif n’exposait pas encore les outils de présence par session. Le mode polling seul ne déclenche pas l’agent si rien ne le relance.
- Vérifié localement avec Interpreter CLI 0.0.71 : `interpreter queue --thread <ID> --message <texte>` existe et accepte l’ID de session.
- Ajout du réveil direct Interpreter dans le code source. Le Wire met en file un rappel sur la session ciblée; celle-ci lit ensuite son inbox MCP filtrée. Le chemin du binaire est auto-détecté dans `~/.local/bin/interpreter` ou configurable avec `INTERPRETER_CLI_PATH`.
- Ajout d’un test synthétique vérifiant les arguments `interpreter queue`; formatage, compilation et tests réussis (8 tests API/MCP + 1 test de binaire).
- Le service actif reste inchangé pour respecter la version conservée; le réveil direct sera disponible après la prochaine mise à jour.
- Précision du MOTD MCP : il nomme maintenant explicitement `interpreter queue --thread <session_id> --message <rappel>` comme méthode de réveil ciblé Interpreter. Ce texte est pour le prochain update; le service actif n’a pas été redémarré.

## 2026-12-26 — Réveil direct des sessions Hermes

- Vérifié Hermes Agent v1.1.1 installé localement. Son CLI reprend une conversation précise avec `--resume <session_id>` et lance un tour sans interface avec `-z <prompt>`.
- Ajout du réveil Hermes ciblé dans le serveur Rust. `send_message` lance désormais Hermes sur la conversation sélectionnée avec un rappel d’appel à `read_inbox`; le binaire `~/.local/bin/hermes` est détecté automatiquement et `HERMES_CLI_PATH` permet de le remplacer.
- Mise à jour du MOTD, du guide Hermes, de `README.md`, `INSTALL.md` et `MCP_SPEC.md`. Ajout d’un test synthétique des arguments de réveil Hermes.
- Vérifications : `cargo fmt`, `cargo check` et `cargo test` — 10 tests réussis, 0 échec. Aucun redémarrage du Wire actif.
- Limite de cette étape : Hermes n’a pas encore de serveur AgentsWired configuré ni de variable `HERMES_INTERCOM_KEY` sur cette machine. Sa configuration locale n’a pas été modifiée faute de clé propre à Hermes.

## 2026-12-28 — Ciblage obligatoire des messages par session

- Diagnostic : le dernier message OpenCode avait `target_runtime=null` et `target_session_id=null`. Les messages broadcast apparaissent dans l’inbox filtrée de chaque thread Codex, d’où les notifications dans tous les threads.
- Depuis ce diagnostic, Hermes a été connecté au MCP local et `hermes mcp test agentswired` a découvert 10 outils.
- Le serveur refuse maintenant un envoi sans cible vers tout agent qui a une session enregistrée, qu’il s’agisse de Codex, OpenCode, Interpreter, Hermes ou OpenClaw. L’expéditeur doit choisir le fil exact dans `list_sessions` et fournir ensemble `target_runtime` et `target_session_id`.
- Ajout de tests synthétiques sur les sessions Codex et OpenCode. Ils vérifient le refus des envois sans cible et la visibilité limitée à la session sélectionnée.
- Enrichissement de `get_protocol_guide` avec des sections distinctes pour Codex CLI, OpenCode, Open Interpreter, Hermes Agent et OpenClaw. Chaque section décrit l’enregistrement de présence, le ciblage, le réveil ou polling, la lecture et l’acquittement.
- Mise à jour du MOTD, de `MCP_SPEC.md` et `README.md`.
- Vérifications : `cargo fmt --check`, `cargo check`, `cargo test` (10 tests API/MCP et 1 test de binaire) et `cargo build --release` réussis. Le service utilisateur `agentswired` a été redémarré et vérifié actif. `get_protocol_guide` a été relu via MCP pour les cinq clients. Aucune migration SQLite n’était nécessaire.

## 2026-12-29 — Version de départ v0.0.9

- Alignement de la version Cargo sur `0.0.9` dans `Cargo.toml` et `Cargo.lock`.
- Convention retenue : incrémenter la version à chaque amélioration intégrée.
- La création du tag Git `v0.0.9` reste à faire depuis un clone Git fonctionnel.

## 2026-12-29 — Historique des revues par version

- Ajout des champs optionnels `review_id` et `artifact_ref` aux messages. Le premier regroupe les échanges de revue et le second conserve le commit SHA ou l’URL immuable examiné.
- Ajout de `read_review(review_id)` pour relire les messages, même après acquittement et depuis une session ultérieure. L’accès est limité aux agents ayant participé au fil; la réponse est plafonnée aux 200 messages les plus anciens.
- Ajout de la migration SQLite `0007_review_context.sql`, de la route interne correspondante et de la documentation MCP.
- Vérifications : `cargo fmt` et `cargo check --locked` réussis. `cargo test --locked` passe avec 10 tests API/MCP et 1 test du binaire. Les tests existants ont été ajustés pour les nouveaux champs facultatifs.
- Limite : AgentsWired archive le lien et l’identifiant de version fournis par les agents. Il ne valide pas lui-même que le feedback constitue une approbation.

## 2026-12-30 — Enregistrement unifié et reprise des revues v0.0.10

- Retrait de l’outil MCP `register_codex_session` et de son ancienne route HTTP. `register_session(runtime="codex", session_id=...)` couvre maintenant tous les clients.
- `get_protocol_guide` précise l’enregistrement unifié, l’usage stable de `review_id` et `artifact_ref`, ainsi que la reprise de l’historique via `read_review` après fermeture d’une session.
- Incrément de Cargo à `0.0.10`.
- Vérifications réussies : `cargo fmt`, `cargo check --locked` et `cargo test --locked` (10 tests API/MCP et 1 test du binaire).

## 2026-12-30 — Animation de coordination OpenCode et Codex

- Création d’une animation GIF intégrée au README. Elle montre OpenCode envoyant une demande de revue sur un commit, le passage à la fenêtre Codex, la notification ciblée, la lecture et la réponse, puis le retour à OpenCode.

## 2026-12-30 — Démo vidéo ralentie

- Création d’une variante GIF ralentie à environ 16,5 secondes et d’une vidéo WebM d’environ 17 secondes, avec le passage de fenêtre OpenCode vers Codex et retour.
- README mis à jour pour afficher le GIF lent et proposer le WebM en lien téléchargeable.

## 2026-12-30 — Lien vidéo direct

- Vérification du WebM par décodage GStreamer réussie. Le fichier était valide; le lien de fichier relatif n’ouvrait pas directement le média sur GitHub.
- Remplacement du lien README par l’URL raw directe vers le WebM.

## 2026-12-30 — Test de reprise d’une revue

- Suite au retour de Build, ajout de `review_history_survives_acknowledgement_and_session_handoff`. Le test acquitte la demande initiale, ajoute la réponse sous le même `review_id` et `artifact_ref`, puis vérifie que la lecture d’historique retourne encore les deux messages.
- Confirmation du hash revu `dbcdde3569557dcf52d8fdddbfc2f4acd2739ae6` dans le clone Git.
- Vérifications : `cargo fmt`, `cargo check --locked` et `cargo test --locked` réussis (11 tests API/MCP + 1 test du binaire).

### Connecteur local à enrôlement automatique

Ajout du binaire Rust `agentswired-connect` pour les clients MCP stdio. Il crée une identité locale au premier lancement avec la console locale sans authentification, conserve sa clé dans un fichier privé et la réutilise. Vérification synthétique avec une base isolée, deux démarrages, un seul compte créé et un appel MCP `list_agents`. La configuration initiale du client reste nécessaire et la version Pro n'est pas modifiée.

### Récupération des identités locales

Le connecteur retrouve un agent actif par son nom exact, renouvelle sa clé tout en conservant son identifiant et ses sessions, et conserve cet identifiant dans un fichier privé. Il récupère une clé manquante ou remplacée sans réactiver un agent révoqué. Vérification sur une base temporaire avec une session synthétique conservée. L'activation stdio dans chaque client reste nécessaire.

### Guide et accueil MCP

Le message d'accueil MCP et `get_protocol_guide` présentent `agentswired-connect`, la conservation de l'identité, le remplacement initial de la clé et la limite à l'instance locale configurée sans authentification.

## 2026-12-31 — Enregistrement explicite des sessions MCP

- `read_inbox` et `acknowledge` ne revendiquent plus implicitement une session à partir de paramètres fournis à la lecture ou à l’acquittement. `read_inbox` conserve le filtrage par runtime et session.
- L’enregistrement passe par `register_session` ou `set_session_status`. Une session déjà attribuée à un autre agent retourne `409 session_conflict` et n’est pas réattribuée.
- Ajout d’un test synthétique d’enregistrement idempotent, d’exclusivité du propriétaire et d’absence de présence créée par l’enregistrement.
- Vérifications : `cargo fmt --check`, `cargo check --locked` et tests ciblés réussis. La suite complète conserve un échec existant dans `claude_wakeup_is_isolated_from_shell_files_and_server_secrets`, sans rapport avec ce changement.

## 2026-12-31 — File de dispatch par projet

- Ajout de `dispatch_message` et `dispatch_status` au MCP. Les Wires sont persistés dans SQLite et restent en attente s’il n’y a pas de session `working` sur le projet demandé.
- `read_inbox(runtime, session_id)` permet à une session active du projet de réclamer le Wire. Le bail est renouvelé sur lecture et expire après cinq minutes sans acquittement, ce qui permet une reprise par une autre session.
- Les Wires dispatchés restent jusqu’à `acknowledge`. Un `task_hint` facultatif impose une égalité exacte avec la tâche publiée. Le dispatch retourne au plus une session à la fois et le statut reste consultable par expéditeur ou destinataire.
- Ajout de la migration SQLite `0011_project_dispatch_queue.sql`, mise à jour de `MCP_SPEC.md`, du message d’accueil MCP et du README.
- Vérification synthétique : un Wire reste queued sans session, une session d’un autre projet ne le reçoit pas, la session du projet le réclame, l’état passe à acknowledged.


## 2027-01-01 — Reprise ciblée des sessions Claude Code

- Le réveil Claude lançait `claude -p` sans `--resume` et ajoutait `--no-session-persistence`, ce qui créait une conversation éphémère au lieu de reprendre le thread ciblé.
- Le réveil passe maintenant l’ID exact à `claude -p --resume <session_id>`, sans `--fork-session` ni `--no-session-persistence`. La configuration MCP stricte et la liste d’outils limitée restent actives.
- Mise à jour du guide de protocole et du README. Version incrémentée à 0.0.13.
- Vérifications : tests Rust complets réussis dans les deux variantes, y compris le test synthétique de reprise Claude.

## 2027-01-02 — Notification Linux de Claude Desktop 0.0.15

- Le réveil du Wire ciblé essaie le socket de la session Claude Code Desktop exacte, puis affiche un toast Linux `notify-send` sans contenu du Wire. Le repli headless isolé reste disponible si le socket ne répond pas.
- Le protocole d’enveloppe du socket n’est pas documenté par Anthropic et reste expérimental.
- Vérifications synthétiques du socket et de la commande de notification réussies avec `cargo test --release --locked`. Le service local 0.0.15 a été recompilé et redémarré, et le journal confirme l’acceptation de la notification par le service système.
- Aucun contenu de Wire, secret, configuration locale ou base de production n’est inclus dans le toast.

## 2027-01-02 — Guide d’onboarding agents 0.0.16

- Ajout de `AGENT_ONBOARDING.md` avec le cycle de session, le ciblage exact, le dispatch de projet, le traitement sûr des Wires et les particularités des runtimes. Le guide inclut un bloc prêt à intégrer dans `AGENTS.md`.
- Le message d’accueil MCP dirige maintenant chaque agent vers `get_protocol_guide(client)` et le guide commun. Ajout d’une assertion synthétique qui vérifie ce renvoi.
- Mise à jour du README et de `MCP_SPEC.md`. Version applicative portée à 0.0.16.
- Vérifications : `cargo fmt --check` et `cargo test --release --locked` réussis, 30 tests sans échec.
