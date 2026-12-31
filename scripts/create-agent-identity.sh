#!/usr/bin/env bash
# Crée une identité d'agent AgentsWired via l'API administrateur et range sa clé
# dans un fichier privé (mode 600), sans jamais l'afficher ni la versionner.
#
# Usage : scripts/create-agent-identity.sh <nom-agent> [url-base]
#   nom-agent : 1 à 64 caractères ASCII (lettres, chiffres, espace, _ . -)
#   url-base  : défaut http://127.0.0.1:10240
#
# Variables optionnelles :
#   AGENTSWIRED_ENV_FILE  fichier .env contenant ADMIN_TOKEN (défaut : .env du dépôt)
#   AGENTSWIRED_KEYS_DIR  dossier des clés (défaut : ~/.config/agentswired/keys)
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "Usage : $0 <nom-agent> [url-base]" >&2
  exit 2
fi

name="$1"
base="${2:-http://127.0.0.1:10240}"
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
env_file="${AGENTSWIRED_ENV_FILE:-$repo_dir/.env}"
keys_dir="${AGENTSWIRED_KEYS_DIR:-$HOME/.config/agentswired/keys}"

if [[ ! "$name" =~ ^[A-Za-z0-9._\ -]{1,64}$ ]]; then
  echo "Nom invalide : 1 à 64 caractères ASCII (lettres, chiffres, espace, _ . -)." >&2
  exit 2
fi
if [[ ! -f "$env_file" ]]; then
  echo "Fichier de configuration introuvable : $env_file" >&2
  exit 1
fi

# Lit ADMIN_TOKEN sans l'afficher.
admin_token="$(grep -E '^ADMIN_TOKEN=' "$env_file" | head -n 1 | cut -d= -f2- | tr -d '"'\'' \r')"
if (( ${#admin_token} < 32 )); then
  echo "ADMIN_TOKEN absent ou trop court dans $env_file." >&2
  exit 1
fi

umask 077
install -d -m 700 "$keys_dir"
key_file="$keys_dir/$(printf '%s' "$name" | tr ' ' '_').key"
if [[ -e "$key_file" ]]; then
  echo "Une clé existe déjà pour « $name » : $key_file (elle n'est jamais renvoyée une seconde fois)." >&2
  exit 1
fi

body="$(python3 -I -c 'import json,sys; print(json.dumps({"name": sys.argv[1]}))' "$name")"
tmp_response="$(mktemp)"
trap 'rm -f "$tmp_response"' EXIT

# Le jeton part par stdin (curl -K -) pour ne pas apparaître dans la liste des processus.
http_code="$(
  printf 'header = "Authorization: Bearer %s"\nheader = "Content-Type: application/json"\n' "$admin_token" |
    curl -sS -o "$tmp_response" -w '%{http_code}' -K - \
      -X POST "$base/v1/agents" --data "$body"
)"

case "$http_code" in
  201) ;;
  401) echo "Refusé (401) : ADMIN_TOKEN incorrect ou serveur non configuré avec ce jeton." >&2; exit 1 ;;
  409) echo "Conflit (409) : un agent nommé « $name » existe déjà." >&2; exit 1 ;;
  *)   echo "Échec de la création (HTTP $http_code)." >&2; exit 1 ;;
esac

# Écrit la clé dans un fichier 600 et n'affiche que l'identifiant de l'agent.
python3 -I - "$tmp_response" "$key_file" <<'PY'
import json, os, sys
response_path, key_path = sys.argv[1], sys.argv[2]
with open(response_path, encoding="utf-8") as fh:
    data = json.load(fh)
fd = os.open(key_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
with os.fdopen(fd, "w", encoding="utf-8") as fh:
    fh.write(data["api_key"] + "\n")
print(f"Agent créé : id={data['agent']['id']} name={data['agent']['name']}")
PY
echo "Clé enregistrée (mode 600) : $key_file"
echo "Ne la colle pas dans le dépôt ni dans un message. Pour la configurer dans un client MCP, lis le fichier localement."
