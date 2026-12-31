#!/usr/bin/python3
"""XFCE/Gtk status icon for the AgentsWired user service."""

import subprocess
import urllib.error
import urllib.request
from pathlib import Path
import os

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk


SERVICE = "agentswired.service"
HEALTH_URL = "http://127.0.0.1:10240/health"
DATA_HOME = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
LOG_FILE = DATA_HOME / "agentswired" / "logs" / "server.log"
ICON_FILE = DATA_HOME / "icons" / "hicolor" / "128x128" / "apps" / "agentswired.png"


def service_active():
    result = subprocess.run(
        ["systemctl", "--user", "is-active", "--quiet", SERVICE],
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    return result.returncode == 0


def server_healthy():
    try:
        with urllib.request.urlopen(HEALTH_URL, timeout=1) as response:
            return response.status == 200
    except (OSError, urllib.error.URLError):
        return False


def report_error(message):
    dialog = Gtk.MessageDialog(
        message_type=Gtk.MessageType.ERROR,
        buttons=Gtk.ButtonsType.CLOSE,
        text="AgentsWired",
    )
    dialog.format_secondary_text(message)
    dialog.run()
    dialog.destroy()


def run_systemctl(action):
    result = subprocess.run(
        ["systemctl", "--user", action, SERVICE],
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        report_error(result.stderr.strip() or f"systemctl {action} a échoué.")
    refresh_status()


def open_logs(_item):
    if not LOG_FILE.exists():
        report_error("Aucun journal n’a encore été créé.")
        return
    subprocess.Popen(["xdg-open", str(LOG_FILE)])


def refresh_status():
    healthy = server_healthy()
    managed = service_active()
    if healthy and managed:
        status_item.set_label("Serveur : actif")
        icon.set_tooltip_text("AgentsWired : serveur actif")
    elif healthy:
        status_item.set_label("Serveur : actif (lancé ailleurs)")
        icon.set_tooltip_text("AgentsWired : serveur actif")
    elif managed:
        status_item.set_label("Serveur : démarrage ou arrêt")
        icon.set_tooltip_text("AgentsWired : transition en cours")
    else:
        status_item.set_label("Serveur : arrêté")
        icon.set_tooltip_text("AgentsWired : serveur arrêté")
    start_item.set_sensitive(not healthy)
    stop_item.set_sensitive(managed)
    restart_item.set_sensitive(managed)
    return True


def quit_tray(_item):
    icon.set_visible(False)
    Gtk.main_quit()


icon = Gtk.StatusIcon()
if ICON_FILE.is_file():
    icon.set_from_file(str(ICON_FILE))
else:
    icon.set_from_icon_name("network-server")
icon.set_visible(True)
icon.set_tooltip_text("AgentsWired")

menu = Gtk.Menu()
status_item = Gtk.MenuItem(label="Serveur : vérification…")
status_item.set_sensitive(False)
menu.append(status_item)
menu.append(Gtk.SeparatorMenuItem())
start_item = Gtk.MenuItem(label="Démarrer le serveur")
stop_item = Gtk.MenuItem(label="Arrêter le serveur")
restart_item = Gtk.MenuItem(label="Redémarrer le serveur")
logs_item = Gtk.MenuItem(label="Ouvrir les logs")
quit_item = Gtk.MenuItem(label="Fermer le menu")
start_item.connect("activate", lambda _item: run_systemctl("start"))
stop_item.connect("activate", lambda _item: run_systemctl("stop"))
restart_item.connect("activate", lambda _item: run_systemctl("restart"))
logs_item.connect("activate", open_logs)
quit_item.connect("activate", quit_tray)
for item in (start_item, stop_item, restart_item):
    menu.append(item)
menu.append(Gtk.SeparatorMenuItem())
menu.append(logs_item)
menu.append(Gtk.SeparatorMenuItem())
menu.append(quit_item)
menu.show_all()


def popup(_status_icon, button, activate_time):
    refresh_status()
    menu.popup(None, None, Gtk.StatusIcon.position_menu, icon, button, activate_time)


icon.connect("popup-menu", popup)
icon.connect("activate", lambda *_args: popup(icon, 0, Gtk.get_current_event_time()))
refresh_status()
GLib.timeout_add_seconds(5, refresh_status)
Gtk.main()
