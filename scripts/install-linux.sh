#!/usr/bin/env bash
set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/agentswired"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}/agentswired"
bin_dir="${HOME}/.local/bin"
lib_dir="${HOME}/.local/lib/agentswired"
icon_dir="${HOME}/.local/share/icons/hicolor/128x128/apps"
service_dir="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
autostart_dir="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "Ce paquet est prévu pour Linux x86_64." >&2
  exit 1
fi
if [[ ! -f "$script_dir/agentswired-server" ]]; then
  echo "Binaire agentswired-server absent; lance cet installateur depuis l’archive extraite." >&2
  exit 1
fi
if ! /usr/bin/python3 -c 'import gi; gi.require_version("Gtk", "3.0"); from gi.repository import Gtk' >/dev/null 2>&1; then
  echo "Ce paquet requiert Python 3 avec GTK 3 pour l’icône de notification." >&2
  exit 1
fi
if ! command -v systemctl >/dev/null 2>&1; then
  echo "Ce paquet requiert systemd utilisateur pour gérer le serveur depuis l’icône." >&2
  exit 1
fi

install -d -m 700 "$config_dir" "$data_dir"
install -d -m 755 "$bin_dir"
install -d -m 755 "$lib_dir" "$icon_dir" "$service_dir" "$autostart_dir"
install -m 755 "$script_dir/agentswired-server" "$bin_dir/agentswired-server"
if [[ -f "$script_dir/agentswired-session" ]]; then
  install -m 755 "$script_dir/agentswired-session" "$bin_dir/agentswired-session"
fi
if [[ -f "$script_dir/agentswired-connect" ]]; then
  install -m 755 "$script_dir/agentswired-connect" "$bin_dir/agentswired-connect"
fi
install -m 644 "$script_dir/agentswired-tray.py" "$lib_dir/agentswired-tray.py"
install -m 644 "$script_dir/agentswired.png" "$icon_dir/agentswired.png"

if [[ ! -f "$config_dir/server.env" ]]; then
  read -rsp 'Secret administrateur (32 caractères minimum) : ' admin_token
  echo
  if [[ ${#admin_token} -lt 32 || "$admin_token" =~ [[:space:]#] ]]; then
    unset admin_token
    echo "Le secret doit compter au moins 32 caractères, sans espaces ni #." >&2
    exit 1
  fi
  umask 077
  {
    printf 'ADMIN_TOKEN=%s\n' "$admin_token"
    printf 'DATABASE_URL=sqlite://agent_comms.db?mode=rwc\n'
    printf 'LISTEN_ADDR=127.0.0.1:10240\n'
  } > "$config_dir/server.env"
  unset admin_token
else
  echo "Configuration existante conservée : $config_dir/server.env"
fi
chmod 600 "$config_dir/server.env"

cat > "$bin_dir/agentswired" <<'LAUNCHER'
#!/usr/bin/env bash
set -euo pipefail
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/agentswired"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}/agentswired"
set -a
source "$config_dir/server.env"
set +a
cd "$data_dir"
exec "$HOME/.local/bin/agentswired-server" "$@"
LAUNCHER
chmod 755 "$bin_dir/agentswired"

cat > "$bin_dir/agentswired-service" <<LAUNCHER
#!/usr/bin/env bash
set -euo pipefail
set -a
source "$config_dir/server.env"
set +a
cd "$data_dir"
mkdir -p logs
exec "$bin_dir/agentswired-server" >> "$data_dir/logs/server.log" 2>&1
LAUNCHER
chmod 755 "$bin_dir/agentswired-service"

cat > "$service_dir/agentswired.service" <<UNIT
[Unit]
Description=AgentsWired API and MCP server
After=network.target

[Service]
Type=simple
ExecStart=$bin_dir/agentswired-service
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
UNIT

cat > "$bin_dir/agentswired-tray" <<LAUNCHER
#!/usr/bin/env bash
exec /usr/bin/python3 "$lib_dir/agentswired-tray.py" "$@"
LAUNCHER
chmod 755 "$bin_dir/agentswired-tray"

cat > "$autostart_dir/agentswired-tray.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=AgentsWired
Comment=Contrôler le serveur AgentsWired
Exec="$bin_dir/agentswired-tray"
Icon=$icon_dir/agentswired.png
Terminal=false
X-GNOME-Autostart-enabled=true
DESKTOP

systemctl --user daemon-reload
systemctl --user enable agentswired.service
nohup "$bin_dir/agentswired-tray" >/dev/null 2>&1 </dev/null &

cat <<EOF
AgentsWired est installé dans $bin_dir.
Configuration privée : $config_dir/server.env
Données SQLite : $data_dir/agent_comms.db
Le serveur démarrera à la prochaine ouverture de session; l’icône AgentsWired est lancée.

Menu de l’icône : démarrer, arrêter, redémarrer, ouvrir les logs.
Lancement manuel au premier plan : $bin_dir/agentswired

API et MCP écoutent par défaut sur 127.0.0.1:10240.
EOF
