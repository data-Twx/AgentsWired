const byId = (id) => document.getElementById(id);
const loginView = byId("login-view");
const appView = byId("app-view");
let agentsCache = [];
let tenantsCache = [];
let activePanel = "overview";

function node(tag, value = "", className = "") {
  const item = document.createElement(tag);
  if (value !== "") item.textContent = String(value);
  if (className) item.className = className;
  return item;
}

async function api(path, options = {}) {
  const response = await fetch(`/admin/api${path}`, {
    credentials: "same-origin",
    ...options,
    headers: { ...(options.body ? { "Content-Type": "application/json" } : {}), ...(options.headers || {}) },
  });
  const body = await response.json().catch(() => ({}));
  if (!response.ok) {
    const error = new Error(body.message || `Erreur HTTP ${response.status}`);
    error.status = response.status;
    throw error;
  }
  return body;
}

function announce(message, isError = false) {
  const box = byId("notice");
  box.textContent = message;
  box.className = isError ? "notice error" : "notice";
  box.hidden = false;
  window.clearTimeout(announce.timer);
  announce.timer = window.setTimeout(() => { box.hidden = true; }, 5000);
}

function showLogin() {
  appView.hidden = true;
  loginView.hidden = false;
  byId("admin-token").focus();
}

function showApp() {
  loginView.hidden = true;
  appView.hidden = false;
  loadAll().catch(handleError);
}

function handleError(error) {
  if (error.status === 401) {
    showLogin();
    return;
  }
  announce(error.message || "La requête a échoué.", true);
}

function setPanel(panel) {
  activePanel = panel;
  document.querySelectorAll(".panel").forEach((item) => item.classList.toggle("active", item.id === `panel-${panel}`));
  document.querySelectorAll(".nav-item").forEach((item) => item.classList.toggle("active", item.dataset.panel === panel));
  const titles = {
    overview: ["Vue générale", "Activité des agents et circulation des messages."],
    workspaces: ["Espaces", "Séparation des agents et des messages par client."],
    agents: ["Agents", "Identités et accès AgentsWired."],
    sessions: ["Sessions", "Threads enregistrés et état publié par les clients."],
    wires: ["Wires", "Messages récents, ciblage et accusés de réception."],
    audit: ["Journal admin", "Actions sensibles réalisées dans la console."],
  };
  byId("page-title").textContent = titles[panel][0];
  byId("page-description").textContent = titles[panel][1];
}

function renderStats(data) {
  const cards = [
    ["Agents actifs", data.active_agents, "Identités autorisées"],
    ["Sessions", data.sessions, "Threads enregistrés"],
    ["Wires en attente", data.pending_wires, "Sans accusé de réception"],
    ["Wires aujourd’hui", data.wires_today, "Volume depuis minuit UTC"],
  ];
  const target = byId("stats");
  target.replaceChildren();
  for (const [label, value, foot] of cards) {
    const card = node("article", "", "stat-card");
    card.append(node("div", label, "stat-label"), node("div", value, "stat-value"), node("div", foot, "stat-foot"));
    target.append(card);
  }
}

function makeBadge(status, active = true) {
  const state = active ? status : "revoked";
  const text = active ? status : "révoqué";
  const badge = node("span", text, `badge ${state}`);
  return badge;
}

function renderAgents(agents) {
  agentsCache = agents;
  const body = byId("agents-table");
  body.replaceChildren();
  if (!agents.length) {
    const row = node("tr");
    const cell = node("td", "Aucun agent créé.");
    cell.colSpan = 6;
    row.append(cell);
    body.append(row);
  }
  for (const agent of agents) {
    const row = node("tr");
    const identity = node("td");
    identity.append(node("div", agent.name, "agent-name"), node("div", agent.id, "mono"));
    const workspace = node("td", agent.tenant_name);
    const state = node("td");
    state.append(makeBadge(agent.status, agent.active));
    if (agent.project || agent.current_task) {
      state.append(node("div", [agent.project, agent.current_task].filter(Boolean).join(" · "), "subline"));
    }
    const created = node("td", new Date(agent.created_at).toLocaleString());
    created.className = "subline";
    const id = node("td", agent.id, "mono");
    const action = node("td");
    if (agent.active) {
      const rotate = node("button", "Nouvelle clé", "row-action rotate-action");
      rotate.type = "button";
      rotate.addEventListener("click", () => rotateAgentKey(agent));
      const revoke = node("button", "Révoquer", "row-action");
      revoke.type = "button";
      revoke.addEventListener("click", () => revokeAgent(agent));
      action.append(rotate, revoke);
    }
    row.append(identity, workspace, state, created, id, action);
    body.append(row);
  }
  const select = byId("session-agent");
  const previous = select.value;
  select.replaceChildren();
  const active = agents.filter((agent) => agent.active);
  for (const agent of active) {
    const option = node("option", `${agent.name} · ${agent.id.slice(0, 8)}`);
    option.value = agent.id;
    select.append(option);
  }
  if (active.some((agent) => agent.id === previous)) select.value = previous;
}

function renderTenants(rows) {
  tenantsCache = rows;
  const body = byId("tenants-table");
  body.replaceChildren();
  for (const tenant of rows) {
    const row = node("tr");
    row.append(
      node("td", tenant.name, "agent-name"),
      node("td", tenant.agent_count),
      node("td", tenant.active ? "actif" : "désactivé", `badge ${tenant.active ? "working" : "revoked"}`),
      node("td", new Date(tenant.created_at).toLocaleString(), "subline"),
      node("td", tenant.id, "mono"),
    );
    body.append(row);
  }
  if (!rows.length) {
    const row = node("tr");
    const cell = node("td", "Aucun espace.");
    cell.colSpan = 5;
    row.append(cell);
    body.append(row);
  }
  const select = byId("agent-tenant");
  const previous = select.value;
  select.replaceChildren();
  for (const tenant of rows.filter((item) => item.active)) {
    const option = node("option", `${tenant.name} · ${tenant.id.slice(0, 8)}`);
    option.value = tenant.id;
    select.append(option);
  }
  if (rows.some((item) => item.id === previous && item.active)) select.value = previous;
}

async function revokeAgent(agent) {
  if (!window.confirm(`Révoquer définitivement l’accès de ${agent.name} ?`)) return;
  try {
    await api(`/agents/${encodeURIComponent(agent.id)}/revoke`, { method: "POST", body: "{}" });
    announce(`Accès révoqué pour ${agent.name}.`);
    await loadAgents();
    await loadOverview();
  } catch (error) { handleError(error); }
}

async function rotateAgentKey(agent) {
  if (!window.confirm(`Remplacer immédiatement la clé de ${agent.name} ? L’ancienne clé cessera de fonctionner.`)) return;
  try {
    const result = await api(`/agents/${encodeURIComponent(agent.id)}/rotate-key`, { method: "POST", body: "{}" });
    byId("created-key").textContent = result.api_key;
    byId("key-dialog").showModal();
    await loadAudit();
  } catch (error) { handleError(error); }
}

function renderSessions(rows) {
  const body = byId("sessions-table");
  body.replaceChildren();
  if (!rows.length) {
    const row = node("tr");
    const cell = node("td", "Aucune session enregistrée.");
    cell.colSpan = 7;
    row.append(cell);
    body.append(row);
    return;
  }
  for (const session of rows) {
    const row = node("tr");
    const action = node("td");
    const remove = node("button", "Retirer", "row-action");
    remove.type = "button";
    remove.addEventListener("click", () => removeSession(session));
    action.append(remove);
    row.append(
      node("td", session.agent_name, "agent-name"),
      node("td", session.runtime),
      node("td", session.session_id, "mono"),
      node("td", session.status, `badge ${session.status}`),
      node("td", [session.project, session.current_task].filter(Boolean).join(" · ") || "—"),
      node("td", new Date(session.updated_at).toLocaleString(), "subline"),
      action,
    );
    body.append(row);
  }
}

async function removeSession(session) {
  if (!window.confirm(`Retirer la session ${session.session_id} de ${session.agent_name} ?`)) return;
  try {
    await api(`/agents/${encodeURIComponent(session.agent_id)}/sessions/remove`, {
      method: "POST",
      body: JSON.stringify({ runtime: session.runtime, session_id: session.session_id }),
    });
    announce("Session retirée du routage.");
    await Promise.all([loadSessions(), loadAudit(), loadOverview()]);
  } catch (error) { handleError(error); }
}

function wireCard(wire) {
  const card = node("article", "", "wire-card");
  const head = node("div", "", "wire-head");
  const route = node("div", "", "wire-route");
  route.append(node("span", wire.sender_name), node("span", "→", "arrow"), node("span", wire.recipient_name));
  const badge = node("span", wire.acknowledged_at ? "acquitté" : "en attente", `badge ${wire.acknowledged_at ? "idle" : "unknown"}`);
  head.append(route, badge);
  const target = wire.target_runtime && wire.target_session_id
    ? `Cible ${wire.target_runtime} / ${wire.target_session_id}`
    : "Sans session ciblée";
  const timestamp = new Date(wire.created_at).toLocaleString();
  const project = wire.project ? `Projet ${wire.project}` : "Projet historique inconnu";
  const metaText = `${timestamp} · ${project} · ${target} · ${wire.id}`;
  const meta = node("div", metaText, "wire-meta");
  const payload = node("pre", JSON.stringify(wire.payload, null, 2), "wire-payload");
  card.append(head, meta, payload);
  if (wire.review_id) card.append(node("div", `Revue ${wire.review_id} · ${wire.artifact_ref || "référence absente"}`, "wire-meta"));
  if (wire.acknowledged_at) card.append(node("div", `Acquitté le ${new Date(wire.acknowledged_at).toLocaleString()}`, "wire-meta"));
  return card;
}

function renderWires(rows, destination) {
  destination.replaceChildren();
  if (!rows.length) {
    destination.append(node("div", "Aucun Wire pour ce filtre.", "empty"));
    return;
  }
  for (const wire of rows) destination.append(wireCard(wire));
}

function renderAudit(rows) {
  const body = byId("audit-table");
  body.replaceChildren();
  for (const item of rows) {
    const row = node("tr");
    row.append(
      node("td", new Date(item.created_at).toLocaleString(), "subline"),
      node("td", item.action, "agent-name"),
      node("td", item.entity_type),
      node("td", item.entity_id, "mono"),
      node("td", JSON.stringify(item.details), "mono"),
    );
    body.append(row);
  }
  if (!rows.length) {
    const row = node("tr");
    const cell = node("td", "Aucune action enregistrée.");
    cell.colSpan = 5;
    row.append(cell);
    body.append(row);
  }
}

async function loadOverview() {
  renderStats(await api("/overview"));
}
async function loadAgents() {
  renderAgents(await api("/agents"));
}
async function loadTenants() {
  renderTenants(await api("/tenants"));
}
async function loadSessions() {
  renderSessions(await api("/sessions"));
}
async function loadWires() {
  const status = encodeURIComponent(byId("wire-filter").value);
  const rows = await api(`/wires?limit=100&status=${status}`);
  renderWires(rows, byId("wire-list"));
  renderWires(rows.slice(0, 6), byId("recent-wires"));
}
async function loadAudit() {
  renderAudit(await api("/audit"));
}
async function loadAll() {
  await Promise.all([loadOverview(), loadTenants(), loadAgents(), loadSessions(), loadWires(), loadAudit()]);
}

byId("login-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const input = byId("admin-token");
  byId("login-error").textContent = "";
  try {
    await api("/login", { method: "POST", body: JSON.stringify({ token: input.value }) });
    input.value = "";
    showApp();
  } catch (error) {
    byId("login-error").textContent = error.status === 401 ? "Jeton invalide ou origine refusée." : error.message;
    input.value = "";
    input.focus();
  }
});

byId("logout").addEventListener("click", async () => {
  try { await api("/logout", { method: "POST", body: "{}" }); } catch (_) { /* La session est déjà expirée. */ }
  showLogin();
});

byId("agent-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const form = event.currentTarget;
  const data = Object.fromEntries(new FormData(form).entries());
  try {
    const result = await api("/agents", { method: "POST", body: JSON.stringify(data) });
    byId("created-key").textContent = result.api_key;
    byId("key-dialog").showModal();
    form.reset();
    await Promise.all([loadAgents(), loadOverview(), loadAudit()]);
  } catch (error) { handleError(error); }
});

byId("tenant-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const name = new FormData(event.currentTarget).get("name");
  try {
    await api("/tenants", { method: "POST", body: JSON.stringify({ name }) });
    event.currentTarget.reset();
    announce("Espace de travail créé.");
    await Promise.all([loadTenants(), loadAudit()]);
  } catch (error) { handleError(error); }
});

byId("copy-key").addEventListener("click", async () => {
  try {
    await navigator.clipboard.writeText(byId("created-key").textContent);
    announce("Clé copiée dans le presse-papiers.");
  } catch (_) { announce("La copie a échoué. Sélectionne la clé manuellement.", true); }
});

byId("key-dialog").addEventListener("close", () => { byId("created-key").textContent = ""; });

byId("session-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const data = Object.fromEntries(new FormData(event.currentTarget).entries());
  try {
    await api(`/agents/${encodeURIComponent(data.agent_id)}/sessions`, {
      method: "POST",
      body: JSON.stringify({ runtime: data.runtime, session_id: data.session_id }),
    });
    announce("Session enregistrée.");
    event.currentTarget.elements.session_id.value = "";
    await Promise.all([loadSessions(), loadOverview(), loadAudit()]);
  } catch (error) { handleError(error); }
});

byId("wire-filter").addEventListener("change", () => loadWires().catch(handleError));
byId("refresh").addEventListener("click", () => loadAll().catch(handleError));
byId("navigation").addEventListener("click", (event) => {
  const button = event.target.closest("[data-panel]");
  if (button) setPanel(button.dataset.panel);
});
document.querySelectorAll(".text-button[data-panel]").forEach((button) => {
  button.addEventListener("click", () => setPanel(button.dataset.panel));
});

if (window.location.protocol === "file:") {
  showLogin();
  byId("login-error").textContent = "Ouvre cette console depuis le serveur Rust sur http://127.0.0.1:10241/admin/.";
} else {
  api("/session").then((session) => {
    byId("logout").hidden = !session.auth_required;
    showApp();
  }).catch((error) => {
    if (error.status === 401) showLogin();
    else { showLogin(); byId("login-error").textContent = error.message; }
  });
}

window.setInterval(() => {
  if (!appView.hidden) Promise.all([loadOverview(), loadWires()]).catch(handleError);
}, 15000);
