(() => {
  const MODULES = {
    crm: ["customers", "leads", "followups"],
    erp: ["invoices", "products", "purchase_orders"],
    cpm: ["budgets", "reports"],
    hcm: ["employees", "time_entries", "leave_requests"],
    bi: ["snapshots"],
    pm: ["projects", "tasks"],
    scm: ["warehouses", "bins", "movements", "shipments"],
    itsm: ["tickets"],
  };

  const FIELDS = {
    customers: ["name", "company", "email", "phone", "status", "notes"],
    leads: ["name", "company", "stage", "value", "notes"],
    followups: ["subject", "customer", "date", "notes"],
    invoices: ["number", "client", "subtotal", "vat", "total", "status", "date"],
    products: ["sku", "name", "price", "stock", "min_stock", "unit"],
    purchase_orders: ["number", "supplier", "total", "status", "notes"],
    budgets: ["department", "period", "planned", "actual", "notes"],
    reports: ["title", "period", "notes"],
    employees: ["name", "role", "department", "email", "salary", "status"],
    time_entries: ["employee", "date", "clock_in", "clock_out", "hours", "notes"],
    leave_requests: ["employee", "leave_type", "from", "to", "status", "notes"],
    snapshots: ["title", "period", "notes"],
    projects: ["name", "owner", "status", "due", "notes"],
    tasks: ["title", "project", "assignee", "status", "due", "notes"],
    warehouses: ["name", "location", "notes"],
    bins: ["code", "warehouse", "notes"],
    movements: ["sku", "warehouse", "bin", "qty", "direction", "date", "notes"],
    shipments: ["reference", "destination", "status", "items", "notes"],
    tickets: ["title", "description", "priority", "sla", "category", "status", "requester", "resolution"],
  };

  const NUMERIC = new Set(["value", "subtotal", "vat", "total", "price", "stock", "min_stock", "planned", "actual", "salary", "hours", "qty"]);

  const state = {
    token: localStorage.getItem("bdn.token") || "",
    user: localStorage.getItem("bdn.user") || "admin",
    lang: localStorage.getItem("bdn.lang") || "es",
    dict: {},
    dicts: {},
    config: null,
    modules: [],
    route: { view: "home" },
    editing: null,
  };

  const $ = (id) => document.getElementById(id);
  const t = (key) => state.dict[key] || key;

  async function loadDict(lang) {
    if (!state.dicts[lang]) {
      const res = await fetch(`i18n/${lang}.json`);
      state.dicts[lang] = await res.json();
    }
    state.dict = state.dicts[lang];
    document.documentElement.lang = lang;
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      el.textContent = t(el.getAttribute("data-i18n"));
    });
    document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => {
      el.placeholder = t(el.getAttribute("data-i18n-placeholder"));
    });
    document.querySelectorAll("[data-lang]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.lang === lang);
    });
  }

  async function api(path, options = {}) {
    const headers = Object.assign({ "Content-Type": "application/json" }, options.headers || {});
    if (state.token) headers.Authorization = `Bearer ${state.token}`;
    const res = await fetch(path, Object.assign({}, options, { headers }));
    if (res.status === 401) {
      logout(false);
      throw new Error("unauthorized");
    }
    const type = res.headers.get("content-type") || "";
    if (type.includes("text/csv")) return res;
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data.error || t("error.generic"));
    return data;
  }

  function toast(msg) {
    const el = $("toast");
    el.textContent = msg;
    el.classList.remove("hidden");
    setTimeout(() => el.classList.add("hidden"), 2400);
  }

  function showLogin() {
    $("login-view").classList.remove("hidden");
    $("app-view").classList.add("hidden");
  }

  function showApp() {
    $("login-view").classList.add("hidden");
    $("app-view").classList.remove("hidden");
  }

  function logout(clear = true) {
    if (clear) {
      localStorage.removeItem("bdn.token");
      state.token = "";
    }
    showLogin();
  }

  function enabledModules() {
    return (state.modules || []).filter((m) => m.enabled);
  }

  function renderSidebar() {
    const nav = $("sidebar");
    const items = [{ id: "home", label: t("nav.dashboard") }].concat(
      enabledModules().map((m) => ({ id: m.id, label: t(`module.${m.id}`) }))
    );
    items.push({ id: "settings", label: t("nav.settings") });
    nav.innerHTML = items
      .map((it) => `<button type="button" data-nav="${it.id}" class="${state.route.view === it.id || state.route.module === it.id ? "active" : ""}">${it.label}</button>`)
      .join("");
    nav.querySelectorAll("button").forEach((btn) => {
      btn.onclick = () => navigate(btn.dataset.nav);
    });
  }

  function navigate(view, extra = {}) {
    if (view === "home" || view === "settings") state.route = { view };
    else state.route = { view: "module", module: view, entity: extra.entity || (MODULES[view] || [])[0] };
    render();
  }

  async function render() {
    renderSidebar();
    $("company-name").textContent = (state.config && state.config.company_name) || t("app.name");
    const main = $("main");
    if (state.route.view === "home") return renderHome(main);
    if (state.route.view === "settings") return renderSettings(main);
    if (state.route.module === "bi") return renderBi(main);
    if (state.route.module === "pm" && state.route.entity === "tasks") return renderKanban(main);
    return renderEntity(main);
  }

  async function renderHome(main) {
    main.innerHTML = `
      <div class="page-head"><div><h1>${t("home.welcome")}</h1><p class="muted">${t("home.help")}</p></div>
      <button type="button" id="home-seed">${t("action.seed")}</button></div>
      <div class="kpi-grid">${enabledModules().map((m) => `<article class="kpi"><div class="muted">${t(`module.${m.id}`)}</div><div>${t(`module.${m.id}.desc`)}</div></article>`).join("")}</div>`;
    $("home-seed").onclick = seedDemo;
    if (enabledModules().some((m) => m.id === "bi")) {
      const box = document.createElement("div");
      main.appendChild(box);
      await renderBi(box, true);
    }
  }

  function formatKpi(k) {
    if (k.unit === "EUR") return new Intl.NumberFormat(state.lang === "es" ? "es-ES" : "en-GB", { style: "currency", currency: "EUR" }).format(k.value);
    return String(Math.round(k.value * 100) / 100);
  }

  function chartLabel(raw) {
    const key = String(raw || "");
    const translated = t("status." + key);
    if (translated !== "status." + key) return translated;
    const stage = {
      new: state.lang === "es" ? "Nuevo" : "New",
      qualified: state.lang === "es" ? "Cualificado" : "Qualified",
      proposal: state.lang === "es" ? "Propuesta" : "Proposal",
      won: state.lang === "es" ? "Ganado" : "Won",
      lost: state.lang === "es" ? "Perdido" : "Lost",
      high: state.lang === "es" ? "Alta" : "High",
      medium: state.lang === "es" ? "Media" : "Medium",
      low: state.lang === "es" ? "Baja" : "Low",
    };
    return stage[key] || key;
  }

  function svgBars(pairs, color) {
    const max = Math.max(1, ...pairs.map((p) => Math.abs(p[1])));
    const w = 320, h = 160, gap = 10;
    const bw = pairs.length ? (w - gap * (pairs.length + 1)) / pairs.length : 0;
    const bars = pairs.map((p, i) => {
      const bh = (Math.abs(p[1]) / max) * 110;
      const x = gap + i * (bw + gap);
      const y = 130 - bh;
      const label = chartLabel(p[0]);
      return `<rect x="${x}" y="${y}" width="${bw}" height="${bh}" rx="4" fill="${color}"></rect>
        <text x="${x + bw / 2}" y="150" text-anchor="middle" fill="#93a4bf" font-size="10">${escapeHtml(label)}</text>`;
    }).join("");
    return `<svg viewBox="0 0 ${w} ${h}" width="100%" height="160">${bars}</svg>`;
  }

  async function renderBi(main, compact) {
    const dash = await api("api/bi/dashboard");
    const kpis = dash.kpis.map((k) => `<article class="kpi"><div class="muted">${t("kpi." + k.id)}</div><div class="value">${formatKpi(k)}</div></article>`).join("");
    const stages = Object.entries(dash.charts.leads_by_stage || {});
    const tasks = Object.entries(dash.charts.tasks_by_status || {});
    const tickets = Object.entries(dash.charts.tickets_by_priority || {});
    main.innerHTML = `
      ${compact ? "" : `<div class="page-head"><div><h1>${t("bi.title")}</h1><p class="muted">${t("bi.subtitle")}</p></div>
        <div class="toolbar"><button type="button" id="bi-export">${t("action.export")}</button>
        <button type="button" class="ghost" id="bi-new">${t("action.create")}</button></div></div>`}
      <div class="kpi-grid">${kpis}</div>
      <div class="charts">
        <article class="card"><h3>${t("chart.pipeline")}</h3>${svgBars(stages, "#3ec6b0")}</article>
        <article class="card"><h3>${t("chart.tasks")}</h3>${svgBars(tasks, "#f0b429")}</article>
        <article class="card"><h3>${t("chart.tickets")}</h3>${svgBars(tickets, "#ef6b6b")}</article>
      </div>
      ${compact ? "" : `<div class="card" style="margin-top:1rem"><div class="toolbar"><button type="button" data-entity="snapshots">${t("entity.snapshots")}</button></div><div id="bi-snaps"></div></div>`}`;
    if (!compact) {
      $("bi-export").onclick = async () => {
        const res = await api("api/bi/export.csv");
        const blob = await res.blob();
        const a = document.createElement("a");
        a.href = URL.createObjectURL(blob);
        a.download = "bdn-suite-bi.csv";
        a.click();
      };
      $("bi-new").onclick = () => openForm("bi", "snapshots");
      await fillTable($("bi-snaps"), "bi", "snapshots");
    }
  }

  async function renderSettings(main) {
    const cfg = await api("api/config");
    const mods = await api("api/modules");
    state.config = cfg;
    state.modules = mods.modules;
    main.innerHTML = `
      <div class="page-head"><h1>${t("settings.title")}</h1></div>
      <div class="card settings-grid">
        <label>${t("settings.company")}<input id="set-company" value="${escapeAttr(cfg.company_name)}"></label>
        <label>${t("settings.language")}
          <select id="set-lang"><option value="es">${t("lang.es")}</option><option value="en">${t("lang.en")}</option></select>
        </label>
        <h3>${t("settings.modules")}</h3>
        <div>${mods.modules.map((m) => `<div class="switch"><span>${t("module." + m.id)}</span><input type="checkbox" data-mod="${m.id}" ${m.enabled ? "checked" : ""}></div>`).join("")}</div>
        <div class="toolbar">
          <button type="button" id="set-save">${t("action.save")}</button>
          <button type="button" class="ghost" id="set-seed">${t("action.seed")}</button>
        </div>
      </div>`;
    $("set-lang").value = cfg.language;
    $("set-save").onclick = async () => {
      const enabled = [...main.querySelectorAll("[data-mod]")].filter((el) => el.checked).map((el) => el.dataset.mod);
      await api("api/config", { method: "PUT", body: JSON.stringify({ company_name: $("set-company").value, language: $("set-lang").value, enabled_modules: enabled }) });
      await setLang($("set-lang").value, true);
      await refreshSession();
      toast(t("settings.saved"));
      render();
    };
    $("set-seed").onclick = seedDemo;
    main.querySelectorAll("[data-mod]").forEach((el) => {
      el.onchange = async () => {
        await api(`api/modules/${el.dataset.mod}`, { method: "PUT", body: JSON.stringify({ enabled: el.checked }) });
        await refreshSession();
        renderSidebar();
      };
    });
  }

  async function renderEntity(main) {
    const module = state.route.module;
    const entity = state.route.entity;
    const extras = [];
    if (module === "cpm") extras.push(`<button type="button" class="ghost" id="extra-cpm">${t("cpm.summary")}</button>`);
    if (module === "hcm") extras.push(`<button type="button" class="ghost" id="extra-pay">${t("hcm.payroll")}</button>`);
    if (module === "hcm" && entity === "time_entries") {
      extras.push(`<button type="button" id="clock-in">${t("action.clock_in")}</button>`);
      extras.push(`<button type="button" class="ghost" id="clock-out">${t("action.clock_out")}</button>`);
    }
    if (module === "scm") extras.push(`<button type="button" class="ghost" id="extra-scm">${t("scm.alerts")}</button>`);
    main.innerHTML = `
      <div class="page-head"><div><h1>${t("module." + module)}</h1><p class="muted">${t("module." + module + ".desc")}</p></div>
        <button type="button" id="btn-new">${t("action.create")}</button></div>
      <div class="tabs">${MODULES[module].map((e) => `<button type="button" data-entity="${e}" class="${e === entity ? "active" : ""}">${t("entity." + e)}</button>`).join("")}</div>
      <div class="toolbar">
        <input id="entity-q" placeholder="${t("search.module_placeholder")}">
        <button type="button" class="ghost" id="entity-search">${t("action.search")}</button>
        ${extras.join("")}
      </div>
      <div id="extra-box"></div>
      <div class="card table-wrap" id="table-box"></div>`;
    main.querySelectorAll("[data-entity]").forEach((btn) => {
      btn.onclick = () => navigate(module, { entity: btn.dataset.entity });
    });
    $("btn-new").onclick = () => openForm(module, entity);
    $("entity-search").onclick = () => fillTable($("table-box"), module, entity, $("entity-q").value);
    if ($("extra-cpm")) $("extra-cpm").onclick = async () => {
      const s = await api("api/cpm/summary");
      $("extra-box").innerHTML = `<article class="card"><h3>${t("cpm.summary")}</h3><p>${t("field.planned")}: ${s.planned} · ${t("field.actual")}: ${s.actual} · ${t("field.variance")}: ${s.variance}</p></article>`;
    };
    if ($("extra-pay")) $("extra-pay").onclick = async () => {
      const s = await api("api/hcm/payroll");
      $("extra-box").innerHTML = `<article class="card"><h3>${t("hcm.payroll")}</h3><p>${t("kpi.headcount")}: ${s.headcount} · ${t("kpi.payroll")}: ${s.payroll_total} · ${t("field.hours")}: ${s.hours_logged}</p></article>`;
    };
    if ($("extra-scm")) $("extra-scm").onclick = async () => {
      const s = await api("api/scm/alerts");
      $("extra-box").innerHTML = `<article class="card"><h3>${t("scm.alerts")}</h3>${(s.alerts || []).map((a) => `<div>${escapeHtml(a.sku)} · ${escapeHtml(a.name)} · ${a.stock}</div>`).join("") || t("search.empty")}</article>`;
    };
    if ($("clock-in") || $("clock-out")) {
      const employee = promptEmployee();
      if ($("clock-in")) $("clock-in").onclick = async () => {
        const name = window.prompt(t("field.employee"), employee);
        if (!name) return;
        await api("api/hcm/clock", { method: "POST", body: JSON.stringify({ employee: name, action: "in" }) });
        fillTable($("table-box"), module, entity);
      };
      if ($("clock-out")) $("clock-out").onclick = async () => {
        const name = window.prompt(t("field.employee"), employee);
        if (!name) return;
        await api("api/hcm/clock", { method: "POST", body: JSON.stringify({ employee: name, action: "out" }) });
        fillTable($("table-box"), module, entity);
      };
    }
    await fillTable($("table-box"), module, entity);
  }

  function promptEmployee() {
    return localStorage.getItem("bdn.employee") || "";
  }

  async function renderKanban(main) {
    const data = await api("api/pm/tasks");
    const records = data.records || [];
    const cols = ["todo", "in_progress", "done"];
    main.innerHTML = `
      <div class="page-head"><div><h1>${t("module.pm")}</h1><p class="muted">${t("kanban.title")}</p></div>
        <button type="button" id="btn-new">${t("action.create")}</button></div>
      <div class="tabs">${MODULES.pm.map((e) => `<button type="button" data-entity="${e}" class="${e === "tasks" ? "active" : ""}">${t("entity." + e)}</button>`).join("")}</div>
      <div class="kanban">${cols.map((c) => `<section class="col"><h3>${t("status." + c)}</h3>${records.filter((r) => (r.data.status || "todo") === c).map(taskCard).join("")}</section>`).join("")}</div>`;
    $("btn-new").onclick = () => openForm("pm", "tasks");
    main.querySelectorAll("[data-entity]").forEach((btn) => {
      btn.onclick = () => navigate("pm", { entity: btn.dataset.entity });
    });
    main.querySelectorAll("[data-edit]").forEach((btn) => {
      btn.onclick = () => openForm("pm", "tasks", records.find((r) => String(r.id) === btn.dataset.edit));
    });
    main.querySelectorAll("[data-move]").forEach((btn) => {
      btn.onclick = async () => {
        const rec = records.find((r) => String(r.id) === btn.dataset.move);
        const next = btn.dataset.status;
        await api(`api/pm/tasks/${rec.id}`, { method: "PUT", body: JSON.stringify(Object.assign({}, rec.data, { status: next })) });
        renderKanban(main);
      };
    });
  }

  function taskCard(r) {
    return `<article class="task"><strong>${escapeHtml(r.data.title || r.title)}</strong>
      <div class="muted tiny">${escapeHtml(r.data.assignee || "")} · ${escapeHtml(r.data.due || "")}</div>
      <div class="toolbar">
        <button type="button" class="ghost" data-edit="${r.id}">${t("action.edit")}</button>
        ${["todo", "in_progress", "done"].filter((s) => s !== (r.data.status || "todo")).map((s) => `<button type="button" class="ghost" data-move="${r.id}" data-status="${s}">${t("status." + s)}</button>`).join("")}
      </div></article>`;
  }

  async function fillTable(box, module, entity, query) {
    let records = [];
    if (query) {
      const res = await api(`api/${module}/${entity}?q=${encodeURIComponent(query)}&k=30`);
      records = (res.hits || []).map((h) => ({ id: h.id, title: h.title, data: h.data, module: h.module, entity: h.entity }));
      $("search-latency").textContent = formatLatency(res.latency_us);
    } else {
      const res = await api(`api/${module}/${entity}`);
      records = res.records || [];
    }
    const fields = FIELDS[entity] || [];
    if (!records.length) {
      box.innerHTML = `<p class="muted">${t("empty.records")}</p>`;
      return;
    }
    box.innerHTML = `<table><thead><tr><th>${t("field.id")}</th>${fields.map((f) => `<th>${t("field." + f)}</th>`).join("")}<th></th></tr></thead>
        <tbody>${records.map((r) => `<tr><td>${r.id}</td>${fields.map((f) => `<td>${escapeHtml(displayCell(f, r.data[f]))}</td>`).join("")}
        <td>
          <button type="button" class="ghost" data-edit="${r.id}">${t("action.edit")}</button>
          <button type="button" class="danger" data-del="${r.id}">${t("action.delete")}</button>
          ${module === "itsm" ? `<button type="button" class="ghost" data-sim="${r.id}">${t("action.similar")}</button>` : ""}
        </td></tr>`).join("")}</tbody></table>`;
    box.querySelectorAll("[data-edit]").forEach((btn) => {
      btn.onclick = () => openForm(module, entity, records.find((r) => String(r.id) === btn.dataset.edit));
    });
    box.querySelectorAll("[data-del]").forEach((btn) => {
      btn.onclick = async () => {
        if (!confirm(t("confirm.delete"))) return;
        await api(`api/${module}/${entity}/${btn.dataset.del}`, { method: "DELETE" });
        fillTable(box, module, entity, query);
      };
    });
    box.querySelectorAll("[data-sim]").forEach((btn) => {
      btn.onclick = async () => {
        const res = await api(`api/itsm/tickets/${btn.dataset.sim}/similar?k=5`);
        showHits(res);
      };
    });
  }

  function fmt(v) {
    if (v === null || v === undefined) return "";
    return String(v);
  }

  function displayCell(field, v) {
    if (field === "status" || field === "stage" || field === "priority") return chartLabel(v);
    return fmt(v);
  }

  function openForm(module, entity, record) {
    state.editing = { module, entity, record };
    $("modal-title").textContent = record ? t("action.edit") : t("action.create");
    const fields = FIELDS[entity] || [];
    $("modal-fields").innerHTML = fields.map((f) => {
      const val = record ? fmt(record.data[f]) : "";
      const full = f === "notes" || f === "description" || f === "resolution" ? "full" : "";
      if (f === "notes" || f === "description" || f === "resolution") {
        return `<label class="${full}">${t("field." + f)}<textarea name="${f}" rows="3">${escapeHtml(val)}</textarea></label>`;
      }
      return `<label class="${full}">${t("field." + f)}<input name="${f}" value="${escapeAttr(val)}"></label>`;
    }).join("");
    $("modal").classList.remove("hidden");
  }

  function closeForm() {
    $("modal").classList.add("hidden");
    state.editing = null;
  }

  async function saveForm(ev) {
    ev.preventDefault();
    const { module, entity, record } = state.editing;
    const data = {};
    [...$("record-form").elements].forEach((el) => {
      if (!el.name) return;
      data[el.name] = NUMERIC.has(el.name) ? Number(el.value || 0) : el.value;
    });
    if (record) await api(`api/${module}/${entity}/${record.id}`, { method: "PUT", body: JSON.stringify(data) });
    else await api(`api/${module}/${entity}`, { method: "POST", body: JSON.stringify(data) });
    closeForm();
    render();
  }

  function formatLatency(us) {
    if (us >= 1000) return `${t("search.latency")}: ${(us / 1000).toFixed(2)} ${t("latency.ms")}`;
    return `${t("search.latency")}: ${us} ${t("latency.us")}`;
  }

  function showHits(res) {
    const latency = formatLatency(res.latency_us || 0);
    $("search-latency").textContent = latency;
    $("search-latency-modal").textContent = latency;
    const hits = res.hits || [];
    $("search-results").innerHTML = hits.length
      ? hits.map((h) => `<div class="hit" data-mod="${h.module}" data-ent="${h.entity}"><strong>${escapeHtml(h.title)}</strong><div class="muted tiny">${t("module." + h.module)} · ${t("entity." + h.entity)} · ${h.score.toFixed(3)}</div></div>`).join("")
      : `<p class="muted">${t("search.empty")}</p>`;
    $("search-panel").classList.remove("hidden");
    $("search-results").querySelectorAll(".hit").forEach((el) => {
      el.onclick = () => {
        $("search-panel").classList.add("hidden");
        navigate(el.dataset.mod, { entity: el.dataset.ent });
      };
    });
  }

  async function seedDemo() {
    const res = await api("api/seed", { method: "POST", body: JSON.stringify({ force: false }) });
    toast(`${t("settings.seeded")} (${res.inserted})`);
    render();
  }

  async function refreshSession() {
    const session = await api("api/session");
    const mods = await api("api/modules");
    state.modules = mods.modules;
    state.config = Object.assign(state.config || {}, session);
    $("company-name").textContent = session.company_name;
  }

  async function setLang(lang, persistConfig) {
    state.lang = lang === "en" ? "en" : "es";
    localStorage.setItem("bdn.lang", state.lang);
    await loadDict(state.lang);
    if (persistConfig && state.token) {
      await api("api/config", { method: "PUT", body: JSON.stringify({ language: state.lang }) });
    }
    if (state.token) render();
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  }
  function escapeAttr(s) {
    return escapeHtml(s);
  }

  async function boot() {
    await loadDict(state.lang);
    $("login-form").onsubmit = async (ev) => {
      ev.preventDefault();
      $("login-error").classList.add("hidden");
      try {
        const res = await fetch("api/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ user: $("login-user").value, token: $("login-token").value }),
        });
        const data = await res.json();
        if (!res.ok) throw new Error("login");
        state.token = data.token;
        state.user = data.user;
        localStorage.setItem("bdn.token", state.token);
        localStorage.setItem("bdn.user", state.user);
        if (!localStorage.getItem("bdn.lang") && data.language) await setLang(data.language, false);
        showApp();
        await refreshSession();
        render();
      } catch (_) {
        $("login-error").classList.remove("hidden");
      }
    };
    $("btn-logout").onclick = () => logout(true);
    $("btn-settings").onclick = () => navigate("settings");
    $("modal-cancel").onclick = closeForm;
    $("record-form").onsubmit = saveForm;
    $("search-close").onclick = () => $("search-panel").classList.add("hidden");
    $("global-search").onsubmit = async (ev) => {
      ev.preventDefault();
      const q = $("search-input").value.trim();
      if (!q) return;
      const res = await api(`api/search?q=${encodeURIComponent(q)}&k=12`);
      showHits(res);
    };
    document.querySelectorAll("[data-lang]").forEach((btn) => {
      btn.onclick = () => setLang(btn.dataset.lang, true);
    });
    if (state.token) {
      try {
        showApp();
        await refreshSession();
        render();
        return;
      } catch (_) {
        logout(true);
      }
    }
    showLogin();
  }

  boot();
})();
