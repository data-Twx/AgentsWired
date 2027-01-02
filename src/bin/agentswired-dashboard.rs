use std::time::Duration;

use eframe::egui;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

const DEFAULT_SERVER: &str = "http://127.0.0.1:10240";

#[derive(Clone)]
struct AdminApi {
    base: String,
    client: Client,
}

impl AdminApi {
    fn connect(base: &str, token: &str) -> Result<Self, String> {
        let base = validate_origin(base)?;

        let client = Client::builder()
            .cookie_store(true)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|error| error.to_string())?;
        let response = client
            .post(format!("{base}/admin/api/login"))
            .header(reqwest::header::ORIGIN, &base)
            .json(&json!({"token":token}))
            .send()
            .map_err(|error| format!("Connexion au serveur impossible : {error}"))?;
        if !response.status().is_success() {
            return Err("Jeton administrateur refusé ou accès indisponible.".into());
        }
        Ok(Self { base, client })
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let response = self
            .client
            .get(format!("{}{path}", self.base))
            .send()
            .map_err(|error| format!("Requête impossible : {error}"))?;
        Self::decode(response)
    }

    fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, String> {
        let response = self
            .client
            .post(format!("{}{path}", self.base))
            .header(reqwest::header::ORIGIN, &self.base)
            .json(body)
            .send()
            .map_err(|error| format!("Requête impossible : {error}"))?;
        Self::decode(response)
    }

    fn post_empty<T: DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let response = self
            .client
            .post(format!("{}{path}", self.base))
            .header(reqwest::header::ORIGIN, &self.base)
            .send()
            .map_err(|error| format!("Requête impossible : {error}"))?;
        Self::decode(response)
    }

    fn logout(&self) {
        let _ = self
            .client
            .post(format!("{}/admin/api/logout", self.base))
            .header(reqwest::header::ORIGIN, &self.base)
            .send();
    }

    fn decode<T: DeserializeOwned>(response: reqwest::blocking::Response) -> Result<T, String> {
        if response.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err("Session opérateur expirée. Reconnecte-toi.".into());
        }
        if !response.status().is_success() {
            let status = response.status();
            let body = response.json::<Value>().unwrap_or_default();
            return Err(body
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Le serveur a répondu HTTP {status}.")));
        }
        response
            .json::<T>()
            .map_err(|error| format!("Réponse serveur invalide : {error}"))
    }
}

fn validate_origin(base: &str) -> Result<String, String> {
    let base = base.trim().trim_end_matches('/').to_owned();
    let parsed = reqwest::Url::parse(&base).map_err(|error| error.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path() != "/"
    {
        return Err(
            "Saisis uniquement l’origine du serveur, par exemple https://agents.example.eu".into(),
        );
    }
    let loopback = parsed.host_str().is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host == "127.0.0.1"
            || host == "::1"
            || host == "[::1]"
    });
    if parsed.scheme() != "https" && !loopback {
        return Err("Une adresse HTTP distante est refusée. Utilise HTTPS.".into());
    }
    Ok(base)
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Overview {
    active_agents: i64,
    sessions: i64,
    pending_wires: i64,
    wires_today: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Tenant {
    id: String,
    name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Agent {
    id: String,
    tenant_id: String,
    tenant_name: String,
    name: String,
    active: bool,
    status: String,
    current_task: Option<String>,
    project: Option<String>,
    created_at: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Session {
    agent_id: String,
    agent_name: String,
    runtime: String,
    session_id: String,
    status: String,
    project: Option<String>,
    current_task: Option<String>,
    updated_at: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Wire {
    id: String,
    sender_name: String,
    recipient_name: String,
    payload: Value,
    target_runtime: Option<String>,
    target_session_id: Option<String>,
    project: Option<String>,
    created_at: String,
    acknowledged_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct AuditEntry {
    id: i64,
    action: String,
    entity_type: String,
    entity_id: String,
    details: Value,
    created_at: String,
}

#[derive(Deserialize)]
struct CreatedAgent {
    agent: Agent,
    api_key: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Agents,
    Sessions,
    Wires,
    Audit,
}

#[derive(Clone)]
enum ConfirmAction {
    Revoke(String, String),
    Rotate(String, String),
    RemoveSession(String, String, String, String),
}

struct DashboardApp {
    server: String,
    token: String,
    api: Option<AdminApi>,
    page: Page,
    overview: Overview,
    tenants: Vec<Tenant>,
    agents: Vec<Agent>,
    sessions: Vec<Session>,
    wires: Vec<Wire>,
    audit: Vec<AuditEntry>,
    agent_name: String,
    agent_tenant: String,
    session_agent: String,
    session_runtime: String,
    session_id: String,
    wire_filter: String,
    one_time_key: Option<String>,
    confirmation: Option<ConfirmAction>,
    notice: Option<(String, bool)>,
}

impl Default for DashboardApp {
    fn default() -> Self {
        Self {
            server: DEFAULT_SERVER.into(),
            token: String::new(),
            api: None,
            page: Page::Overview,
            overview: Overview::default(),
            tenants: Vec::new(),
            agents: Vec::new(),
            sessions: Vec::new(),
            wires: Vec::new(),
            audit: Vec::new(),
            agent_name: String::new(),
            agent_tenant: String::new(),
            session_agent: String::new(),
            session_runtime: "codex".into(),
            session_id: String::new(),
            wire_filter: "all".into(),
            one_time_key: None,
            confirmation: None,
            notice: None,
        }
    }
}

impl DashboardApp {
    fn refresh(&mut self) {
        let Some(api) = self.api.clone() else { return };
        let result = (|| {
            self.overview = api.get("/admin/api/overview")?;
            self.tenants = api.get("/admin/api/tenants")?;
            self.agents = api.get("/admin/api/agents")?;
            self.sessions = api.get("/admin/api/sessions")?;
            let encoded_filter = match self.wire_filter.as_str() {
                "pending" => "pending",
                "acknowledged" => "acknowledged",
                _ => "all",
            };
            self.wires = api.get(&format!(
                "/admin/api/wires?status={encoded_filter}&limit=100"
            ))?;
            self.audit = api.get("/admin/api/audit")?;
            if self.agent_tenant.is_empty() {
                self.agent_tenant = self
                    .tenants
                    .first()
                    .map(|tenant| tenant.id.clone())
                    .unwrap_or_default();
            }
            if self.session_agent.is_empty() {
                self.session_agent = self
                    .agents
                    .first()
                    .map(|agent| agent.id.clone())
                    .unwrap_or_default();
            }
            Ok::<(), String>(())
        })();
        match result {
            Ok(()) => self.notice = None,
            Err(error) => self.notice = Some((error, true)),
        }
    }

    fn create_agent(&mut self) {
        let Some(api) = self.api.clone() else { return };
        match api.post::<_, CreatedAgent>(
            "/admin/api/agents",
            &json!({"name":self.agent_name,"tenant_id":self.agent_tenant}),
        ) {
            Ok(created) => {
                self.agent_name.clear();
                self.one_time_key = Some(created.api_key);
                self.notice = Some((
                    format!(
                        "Agent {} créé. Copie sa clé maintenant.",
                        created.agent.name
                    ),
                    false,
                ));
                self.refresh();
            }
            Err(error) => self.notice = Some((error, true)),
        }
    }

    fn register_session(&mut self) {
        let Some(api) = self.api.clone() else { return };
        let path = format!("/admin/api/agents/{}/sessions", self.session_agent);
        match api.post::<_, Value>(
            &path,
            &json!({"runtime":self.session_runtime,"session_id":self.session_id}),
        ) {
            Ok(_) => {
                self.session_id.clear();
                self.notice = Some(("Session enregistrée.".into(), false));
                self.refresh();
            }
            Err(error) => self.notice = Some((error, true)),
        }
    }

    fn execute_confirmation(&mut self, action: ConfirmAction) {
        let Some(api) = self.api.clone() else { return };
        let result = match action {
            ConfirmAction::Revoke(id, _) => {
                api.post_empty::<Value>(&format!("/admin/api/agents/{id}/revoke"))
            }
            ConfirmAction::Rotate(id, _) => {
                api.post_empty::<Value>(&format!("/admin/api/agents/{id}/rotate-key"))
            }
            ConfirmAction::RemoveSession(agent_id, runtime, session_id, _) => api.post::<_, Value>(
                &format!("/admin/api/agents/{agent_id}/sessions/remove"),
                &json!({"runtime":runtime,"session_id":session_id}),
            ),
        };
        match result {
            Ok(value) => {
                if let Some(key) = value.get("api_key").and_then(Value::as_str) {
                    self.one_time_key = Some(key.to_owned());
                }
                self.notice = Some(("Action effectuée.".into(), false));
                self.refresh();
            }
            Err(error) => self.notice = Some((error, true)),
        }
    }

    fn login(&mut self) {
        match AdminApi::connect(&self.server, &self.token) {
            Ok(api) => {
                self.token.clear();
                self.api = Some(api);
                self.refresh();
            }
            Err(error) => self.notice = Some((error, true)),
        }
    }

    fn logout(&mut self) {
        if let Some(api) = self.api.take() {
            api.logout();
        }
        self.one_time_key = None;
        self.notice = None;
    }

    fn render_login(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(70.0);
            ui.heading("AgentsWired");
            ui.label("Console opérateur native");
            ui.add_space(24.0);
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_max_width(420.0);
                ui.heading("Connexion sécurisée");
                ui.label("Jeton administrateur");
                ui.add(
                    egui::TextEdit::singleline(&mut self.token)
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.label("Adresse du serveur");
                ui.add(egui::TextEdit::singleline(&mut self.server).desired_width(f32::INFINITY));
                ui.add_space(12.0);
                if ui.button("Se connecter").clicked() {
                    self.login();
                }
                if let Some((message, is_error)) = &self.notice {
                    ui.colored_label(
                        if *is_error {
                            egui::Color32::LIGHT_RED
                        } else {
                            egui::Color32::LIGHT_GREEN
                        },
                        message,
                    );
                }
            });
        });
    }

    fn render_overview(&mut self, ui: &mut egui::Ui) {
        ui.heading("Vue générale");
        ui.horizontal_wrapped(|ui| {
            metric(ui, "Agents actifs", self.overview.active_agents);
            metric(ui, "Sessions", self.overview.sessions);
            metric(ui, "Wires en attente", self.overview.pending_wires);
            metric(ui, "Wires aujourd’hui", self.overview.wires_today);
        });
        ui.separator();
        ui.heading("Derniers Wires");
        self.render_wires(ui, 8);
    }

    fn render_agents(&mut self, ui: &mut egui::Ui) {
        ui.heading("Identités agents");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("agent_tenant")
                .selected_text(
                    self.tenants
                        .iter()
                        .find(|tenant| tenant.id == self.agent_tenant)
                        .map(|tenant| tenant.name.as_str())
                        .unwrap_or("Choisir espace"),
                )
                .show_ui(ui, |ui| {
                    for tenant in &self.tenants {
                        ui.selectable_value(
                            &mut self.agent_tenant,
                            tenant.id.clone(),
                            &tenant.name,
                        );
                    }
                });
            ui.text_edit_singleline(&mut self.agent_name);
            if ui.button("Créer un agent").clicked() {
                self.create_agent();
            }
        });
        ui.separator();
        let mut actions = Vec::new();
        egui::Grid::new("agents_table")
            .striped(true)
            .show(ui, |ui| {
                for title in ["Agent", "Espace", "Présence", "Projet / tâche", "Actions"] {
                    ui.strong(title);
                }
                ui.end_row();
                for agent in &self.agents {
                    ui.label(format!("{}\n{}", agent.name, agent.id));
                    ui.label(&agent.tenant_name);
                    ui.label(if agent.active {
                        &agent.status
                    } else {
                        "révoqué"
                    });
                    ui.label(
                        [agent.project.as_deref(), agent.current_task.as_deref()]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                    ui.horizontal(|ui| {
                        if agent.active && ui.small_button("Remplacer la clé").clicked() {
                            actions
                                .push(ConfirmAction::Rotate(agent.id.clone(), agent.name.clone()));
                        }
                        if agent.active && ui.small_button("Révoquer").clicked() {
                            actions
                                .push(ConfirmAction::Revoke(agent.id.clone(), agent.name.clone()));
                        }
                    });
                    ui.end_row();
                }
            });
        for action in actions {
            self.confirmation = Some(action);
        }
    }

    fn render_sessions(&mut self, ui: &mut egui::Ui) {
        ui.heading("Sessions et threads");
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("session_agent")
                .selected_text(
                    self.agents
                        .iter()
                        .find(|agent| agent.id == self.session_agent)
                        .map(|agent| agent.name.as_str())
                        .unwrap_or("Choisir agent"),
                )
                .show_ui(ui, |ui| {
                    for agent in &self.agents {
                        ui.selectable_value(&mut self.session_agent, agent.id.clone(), &agent.name);
                    }
                });
            egui::ComboBox::from_id_salt("session_runtime")
                .selected_text(&self.session_runtime)
                .show_ui(ui, |ui| {
                    for runtime in [
                        "codex",
                        "opencode",
                        "interpreter",
                        "hermes",
                        "openclaw",
                        "claude",
                    ] {
                        ui.selectable_value(&mut self.session_runtime, runtime.to_owned(), runtime);
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.session_id)
                    .hint_text("ID stable de session")
                    .desired_width(260.0),
            );
            if ui.button("Enregistrer").clicked() {
                self.register_session();
            }
        });
        ui.separator();
        let mut actions = Vec::new();
        egui::Grid::new("sessions_table")
            .striped(true)
            .show(ui, |ui| {
                for title in [
                    "Agent",
                    "Client",
                    "Session",
                    "État",
                    "Projet / tâche",
                    "Mis à jour",
                    "Action",
                ] {
                    ui.strong(title);
                }
                ui.end_row();
                for session in &self.sessions {
                    ui.label(&session.agent_name);
                    ui.label(&session.runtime);
                    ui.label(&session.session_id);
                    ui.label(&session.status);
                    ui.label(
                        [session.project.as_deref(), session.current_task.as_deref()]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                    ui.label(&session.updated_at);
                    if ui.small_button("Retirer").clicked() {
                        actions.push(ConfirmAction::RemoveSession(
                            session.agent_id.clone(),
                            session.runtime.clone(),
                            session.session_id.clone(),
                            session.agent_name.clone(),
                        ));
                    }
                    ui.end_row();
                }
            });
        for action in actions {
            self.confirmation = Some(action);
        }
    }

    fn render_wires(&mut self, ui: &mut egui::Ui, limit: usize) {
        for wire in self.wires.iter().take(limit) {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("{} → {}", wire.sender_name, wire.recipient_name));
                    ui.label(if wire.acknowledged_at.is_some() {
                        "Acquitté"
                    } else {
                        "En attente"
                    });
                    ui.label(&wire.created_at);
                });
                if let (Some(runtime), Some(session)) =
                    (&wire.target_runtime, &wire.target_session_id)
                {
                    ui.small(format!("Cible · {runtime} · {session}"));
                }
                if let Some(project) = &wire.project {
                    ui.small(format!("Projet · {project}"));
                }
                ui.label(wire.payload.to_string());
                ui.small(format!("Wire {}", wire.id));
            });
        }
    }

    fn render_audit(&mut self, ui: &mut egui::Ui) {
        ui.heading("Journal opérateur");
        egui::Grid::new("audit_table").striped(true).show(ui, |ui| {
            for title in ["#", "Date", "Action", "Type", "Identifiant", "Détails"] {
                ui.strong(title);
            }
            ui.end_row();
            for event in &self.audit {
                ui.label(event.id.to_string());
                ui.label(&event.created_at);
                ui.label(&event.action);
                ui.label(&event.entity_type);
                ui.label(&event.entity_id);
                ui.label(event.details.to_string());
                ui.end_row();
            }
        });
    }

    fn render_confirm(&mut self, ctx: &egui::Context) {
        let Some(action) = self.confirmation.clone() else {
            return;
        };
        let (title, text) = match &action {
            ConfirmAction::Revoke(_, name) => (
                "Révoquer l’agent ?",
                format!("L’agent {name} perdra immédiatement son accès."),
            ),
            ConfirmAction::Rotate(_, name) => (
                "Remplacer la clé ?",
                format!(
                    "La clé de {name} cessera de fonctionner. La nouvelle clé ne sera affichée qu’une fois."
                ),
            ),
            ConfirmAction::RemoveSession(_, runtime, id, agent) => (
                "Retirer la session ?",
                format!("{agent} · {runtime} · {id}"),
            ),
        };
        let mut open = true;
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(text);
                ui.horizontal(|ui| {
                    if ui.button("Annuler").clicked() {
                        self.confirmation = None;
                    }
                    if ui.button("Confirmer").clicked() {
                        self.confirmation = None;
                        self.execute_confirmation(action.clone());
                    }
                });
            });
        if !open {
            self.confirmation = None;
        }
    }
}

impl eframe::App for DashboardApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.api.is_none() {
            self.render_login(ui);
            return;
        }
        egui::Panel::top("topbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("AgentsWired");
                ui.label(&self.server);
                if ui.button("Actualiser").clicked() {
                    self.refresh();
                }
                if ui.button("Déconnexion").clicked() {
                    self.logout();
                }
                if ui.button("Quitter").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        egui::Panel::left("navigation")
            .resizable(false)
            .default_size(170.0)
            .show(ui, |ui| {
                ui.heading("Console");
                for (page, label) in [
                    (Page::Overview, "Vue générale"),
                    (Page::Agents, "Agents"),
                    (Page::Sessions, "Sessions"),
                    (Page::Wires, "Wires"),
                    (Page::Audit, "Journal admin"),
                ] {
                    if ui.selectable_label(self.page == page, label).clicked() {
                        self.page = page;
                    }
                }
            });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some((message, error)) = &self.notice {
                ui.colored_label(
                    if *error {
                        egui::Color32::LIGHT_RED
                    } else {
                        egui::Color32::LIGHT_GREEN
                    },
                    message,
                );
            }
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.page {
                    Page::Overview => self.render_overview(ui),
                    Page::Agents => self.render_agents(ui),
                    Page::Sessions => self.render_sessions(ui),
                    Page::Wires => {
                        ui.heading("Wires");
                        egui::ComboBox::from_id_salt("wire_filter")
                            .selected_text(&self.wire_filter)
                            .show_ui(ui, |ui| {
                                for filter in ["all", "pending", "acknowledged"] {
                                    ui.selectable_value(
                                        &mut self.wire_filter,
                                        filter.to_owned(),
                                        filter,
                                    );
                                }
                            });
                        if ui.button("Appliquer le filtre").clicked() {
                            self.refresh();
                        }
                        self.render_wires(ui, 100);
                    }
                    Page::Audit => self.render_audit(ui),
                });
        });
        self.render_confirm(&ctx);
        if let Some(mut key) = self.one_time_key.clone() {
            let mut open = true;
            let mut copied = false;
            let mut clear_key = false;
            egui::Window::new("Clé affichée une seule fois")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(&ctx, |ui| {
                    ui.label(
                        "Copie cette clé maintenant. Elle ne sera pas conservée par l’application.",
                    );
                    ui.add(egui::TextEdit::singleline(&mut key).desired_width(420.0));
                    ui.horizontal(|ui| {
                        if ui.button("Copier").clicked() {
                            copied = true;
                        }
                        if ui.button("Fermer et effacer").clicked() {
                            clear_key = true;
                        }
                    });
                });
            if copied {
                ctx.copy_text(key.clone());
                self.notice = Some(("Clé copiée dans le presse-papiers.".into(), false));
            }
            if !open || clear_key {
                self.one_time_key = None;
            } else {
                self.one_time_key = Some(key);
            }
        }
    }
}

fn metric(ui: &mut egui::Ui, label: &str, value: i64) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(150.0);
        ui.label(label);
        ui.heading(value.to_string());
    });
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([800.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "AgentsWired",
        options,
        Box::new(|context| {
            context.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::<DashboardApp>::default())
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::validate_origin;

    #[test]
    fn allows_https_remote_and_loopback_http() {
        assert_eq!(
            validate_origin("https://agents.example.eu/").unwrap(),
            "https://agents.example.eu"
        );
        assert_eq!(
            validate_origin("http://127.0.0.1:10240").unwrap(),
            "http://127.0.0.1:10240"
        );
        assert_eq!(
            validate_origin("http://localhost:10240").unwrap(),
            "http://localhost:10240"
        );
    }

    #[test]
    fn rejects_remote_http_and_server_paths() {
        assert!(validate_origin("http://agents.example.eu").is_err());
        assert!(validate_origin("https://agents.example.eu/admin").is_err());
        assert!(validate_origin("https://user:password@agents.example.eu").is_err());
    }
}
