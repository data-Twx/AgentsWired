#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "La création de cette archive requiert Linux x86_64." >&2
  exit 1
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "Cargo est requis pour compiler le binaire." >&2
  exit 1
fi

version="$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)"
if [[ -z "$version" ]]; then
  echo "Version introuvable dans Cargo.toml." >&2
  exit 1
fi

cargo build --locked --release -j 1
binary="$repo_root/target/release/agent_comms_api"
session_binary="$repo_root/target/release/agentswired-session"
dashboard_binary="$repo_root/target/release/agentswired-dashboard"
if [[ ! -x "$binary" ]]; then
  echo "Binaire compilé introuvable : $binary" >&2
  exit 1
fi
if [[ ! -x "$session_binary" ]]; then
  echo "Binaire compilé introuvable : $session_binary" >&2
  exit 1
fi
if [[ ! -x "$dashboard_binary" ]]; then
  echo "Binaire du dashboard Rust introuvable : $dashboard_binary" >&2
  exit 1
fi

stage_root="$(mktemp -d)"
trap 'rm -rf "$stage_root"' EXIT
package_name="agentswired-${version}-linux-x86_64"
package_dir="$stage_root/$package_name"
mkdir -p "$package_dir"
install -m 755 "$binary" "$package_dir/agentswired-server"
install -m 755 "$session_binary" "$package_dir/agentswired-session"
install -m 755 "$repo_root/target/release/agentswired-claude-channel" "$package_dir/agentswired-claude-channel"
install -m 755 "$dashboard_binary" "$package_dir/agentswired-dashboard"
install -m 755 "$repo_root/target/release/agentswired-connect" "$package_dir/agentswired-connect"
install -m 755 scripts/install-linux.sh "$package_dir/install-linux.sh"
install -m 644 scripts/agentswired-tray.py "$package_dir/agentswired-tray.py"
install -m 644 assets/intercom-tray.png "$package_dir/agentswired.png"
install -m 644 LICENSE "$package_dir/LICENSE"
install -m 644 LICENSE-MIT "$package_dir/LICENSE-MIT"
cat > "$package_dir/README-INSTALL.txt" <<'EOF'
AgentsWired — paquet Linux x86_64

Installation utilisateur :
  tar -xzf agentswired-*-linux-x86_64.tar.gz
  cd agentswired-*-linux-x86_64
  ./install-linux.sh

L’installateur demande un secret administrateur (au moins 32 caractères),
installe le binaire et l’icône dans le profil utilisateur, crée un service
systemd utilisateur et lance le menu de notification. La configuration privée
est gardée dans ~/.config/agentswired/server.env avec les permissions 600.
Le menu permet de démarrer, arrêter, redémarrer et ouvrir les logs. Il ne crée
aucune identité d’agent ni clé d’agent. Python 3, GTK 3 et systemd utilisateur
sont requis pour l’icône et le contrôle du service.
La console opérateur est accessible sur http://127.0.0.1:10240/admin depuis la machine locale.
Le dashboard natif Rust peut être lancé avec ./agentswired-dashboard. Il demande l’origine
du serveur et ADMIN_TOKEN. Les connexions distantes doivent utiliser HTTPS.
Pour un accès distant, utilise un reverse proxy HTTPS, garde le port Rust local et configure
la transmission des chemins /admin, /admin/*, /mcp, /mcp/*, /v1/* et /health.
EOF

mkdir -p dist
archive="$repo_root/dist/${package_name}.tar.gz"
tar -C "$stage_root" -czf "$archive" "$package_name"
archive_name="$(basename "$archive")"
(cd "$repo_root/dist" && sha256sum "$archive_name" > "$archive_name.sha256")
printf 'Archive créée : %s\nSomme SHA-256 : %s\n' "$archive" "$archive.sha256"
