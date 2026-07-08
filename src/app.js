const rows = document.getElementById("rows");
const stats = document.getElementById("stats");
const empty = document.getElementById("empty");
const search = document.getElementById("search");
const conn = document.getElementById("conn");

let sessions = [];

// Статусы приходят как wire-формат; для отображения используем русские метки.
const STATUS_RU = {
	working: "работает",
	idle: "ожидание",
	"needs-you": "нужен ответ",
	error: "ошибка",
	done: "готово",
};

function esc(s) {
	return String(s).replace(
		/[&<>]/g,
		(c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c],
	);
}
function short(p) {
	return p.length > 32 ? "…" + p.slice(-31) : p;
}
function ctxColor(pct) {
	if (pct >= 90) return "var(--error)";
	if (pct >= 70) return "var(--needs)";
	return "var(--done)";
}

let lastOpenAt = 0;
const tauriInvoke = window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
async function openSession(s) {
	if (!tauriInvoke) return;
	const now = performance.now();
	if (now - lastOpenAt < 600) return;
	lastOpenAt = now;
	try {
		const res = await tauriInvoke("open_session", {
			sessionFile: s.session_file,
			pid: s.pid,
			cwd: s.cwd,
		});
		console.log("open_session ->", res);
	} catch (e) {
		console.error("open session failed", e);
	}
}

rows.addEventListener("click", (e) => {
	const tr = e.target.closest("tr");
	if (!tr) return;
	const sf = tr.dataset.sessionFile;
	const s = sessions.find((x) => x.session_file === sf);
	if (s) openSession(s);
});

function renderStats(agg) {
	const chips = [
		{ c: "var(--working)", num: agg.working, lbl: "работают" },
		{ c: "var(--needs)", num: agg.needs_you, lbl: "нужен ответ" },
		{ c: "var(--error)", num: agg.error, lbl: "ошибки" },
		{ c: "var(--idle)", num: agg.idle, lbl: "ожидают" },
	];
	stats.innerHTML =
		chips
			.map(
				(x) =>
					`<span class="chip"><span class="dot" style="--c:${x.c}"></span><span class="num">${x.num}</span><span class="lbl">${esc(x.lbl)}</span></span>`,
			)
			.join("") +
		`<span class="chip total"><span class="num">${agg.total}</span><span class="lbl">сессий</span></span>`;
}

function renderRows() {
	const q = search.value.toLowerCase();
	const order = { "needs-you": 0, error: 1, working: 2, idle: 3, done: 4 };
	const list = sessions
		.filter(
			(s) =>
				!q ||
				(s.session_name || s.session_file).toLowerCase().includes(q) ||
				s.cwd.toLowerCase().includes(q),
		)
		.sort((a, b) => (order[a.status] ?? 9) - (order[b.status] ?? 9));

	const hasRows = list.length > 0;
	empty.hidden = hasRows;

	rows.innerHTML = list
		.map((s) => {
			const name = s.session_name || s.session_file.split(/[\\/]/).pop();
			const model = s.model ? s.model.split("/").pop() : "—";
			const st = esc(s.status);
			const stRu = esc(STATUS_RU[s.status] || s.status);
			const ctx = s.context_pct == null ? null : s.context_pct;
			const ctxHtml =
				ctx == null
					? '<span class="ctx-pct">—</span>'
					: `<div class="ctx"><div class="ctx-bar"><div class="ctx-fill" style="width:${Math.min(ctx, 100).toFixed(0)}%;background:${ctxColor(ctx)}"></div></div><span class="ctx-pct">${ctx.toFixed(0)}%</span></div>`;
			return `<tr data-session-file="${esc(s.session_file)}" data-pid="${s.pid}" data-cwd="${esc(s.cwd)}">
        <td class="c-dot"><span class="pdot ${st}"></span></td>
        <td class="c-name"><div class="name">${esc(name)}</div><div class="meta">${esc(s.session_file)}</div><div class="cwd">${esc(short(s.cwd))}</div></td>
        <td class="c-status"><span class="pill ${st}"><span class="pdot ${st}"></span>${stRu}</span></td>
        <td class="c-model">${esc(model)}</td>
        <td class="c-now now">${esc(s.detail || "—")}</td>
        <td class="c-ctx">${ctxHtml}</td>
        <td class="c-cost">${s.cost == null ? "—" : (s.currency_symbol || "$") + s.cost.toFixed(3)}</td>
        <td class="c-pid">${s.pid}</td>
      </tr>`;
		})
		.join("");
}

function render(agg) {
	if (agg) renderStats(agg);
	renderRows();
}

async function loadState() {
	try {
		const r = await fetch("http://127.0.0.1:48217/state");
		if (!r.ok) throw new Error("bad status");
		const data = await r.json();
		sessions = data.sessions || [];
		render(data.aggregate);
		setConn(true);
	} catch {
		setConn(false);
	}
}

function setConn(ok) {
	conn.className = "conn " + (ok ? "conn-ok" : "conn-bad");
	conn.textContent = ok ? "связь с хабом" : "нет связи, переподключение…";
}

search.addEventListener("input", () => renderRows());

function ws() {
	const sock = new WebSocket("ws://127.0.0.1:48217/stream");
	sock.onopen = () => setConn(true);
	sock.onmessage = (e) => {
		try {
			sessions = JSON.parse(e.data);
			renderRows();
		} catch {}
	};
	sock.onclose = () => {
		setConn(false);
		setTimeout(ws, 2000);
	};
	sock.onerror = () => {
		try {
			sock.close();
		} catch {}
	};
}

loadState();
ws();

// Вкладки: Сессии / Статистика / Настройки
(() => {
	const tabSessions = document.getElementById("tab-sessions");
	const tabStats = document.getElementById("tab-stats");
	const tabSettings = document.getElementById("tab-settings");
	const viewSessions = document.getElementById("view-sessions");
	const viewStats = document.getElementById("view-stats");
	const viewSettings = document.getElementById("view-settings");
	if (!tabSessions || !tabStats || !tabSettings) return;
	function showTab(which) {
		const whichMap = { sessions: "sessions", stats: "stats", settings: "settings" };
		const active = whichMap[which] || "sessions";
		tabSessions.classList.toggle("active", active === "sessions");
		tabStats.classList.toggle("active", active === "stats");
		tabSettings.classList.toggle("active", active === "settings");
		viewSessions.hidden = active !== "sessions";
		viewStats.hidden = active !== "stats";
		viewSettings.hidden = active !== "settings";
		if (active === "stats" && typeof window.loadStats === "function") window.loadStats();
		if (active === "settings") loadSettings();
	}
	tabSessions.addEventListener("click", () => showTab("sessions"));
	tabStats.addEventListener("click", () => showTab("stats"));
	tabSettings.addEventListener("click", () => showTab("settings"));
})();

// Настройки уведомлений/звука — синхронно с меню трея через событие settings-changed.
const tauriInvokeSettings = window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
const setNotifications = document.getElementById("set-notifications");
const setSound = document.getElementById("set-sound");
const setShowCost = document.getElementById("set-show-cost");
const setCurrency = document.getElementById("set-currency");
const setPrices = document.getElementById("set-prices");
const pricesError = document.getElementById("prices-error");
let applyingSettings = false;

async function loadSettings() {
	if (!tauriInvokeSettings) return;
	try {
		const s = await tauriInvokeSettings("get_settings");
		applyingSettings = true;
		setNotifications.checked = !!s.notifications;
		setSound.checked = !!s.sound;
		setShowCost.checked = !!s.show_cost;
		setCurrency.value = s.currency_symbol || "$";
		setPrices.value = JSON.stringify(s.model_prices || {}, null, 2);
		pricesError.hidden = true;
		applyingSettings = false;
		updateCostColumn();
	} catch (e) {
		console.error("get_settings failed", e);
	}
}

function updateCostColumn() {
	const show = setShowCost?.checked;
	document.body.classList.toggle("show-cost", show);
}

async function pushSettings() {
	if (!tauriInvokeSettings) return;
	let modelPrices;
	try {
		modelPrices = JSON.parse(setPrices.value);
		pricesError.hidden = true;
	} catch {
		pricesError.hidden = false;
		return;
	}
	try {
		await tauriInvokeSettings("set_settings", {
			notifications: setNotifications.checked,
			sound: setSound.checked,
			show_cost: setShowCost.checked,
			currency_symbol: setCurrency.value || "$",
			model_prices: modelPrices,
		});
	} catch (e) {
		console.error("set_settings failed", e);
	}
}

setNotifications?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setSound?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setShowCost?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings().then(() => updateCostColumn());
});
setCurrency?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setPrices?.addEventListener("input", () => {
	if (applyingSettings) return;
	pushSettings();
});

// Синхронизация при переключении из меню трея.
if (window.__TAURI__?.event?.listen) {
	window.__TAURI__.event.listen("settings-changed", (e) => {
		const s = e.payload || {};
		applyingSettings = true;
		if (setNotifications) setNotifications.checked = !!s.notifications;
		if (setSound) setSound.checked = !!s.sound;
		if (setShowCost) setShowCost.checked = !!s.show_cost;
		if (setCurrency) setCurrency.value = s.currency_symbol || "$";
		if (setPrices) setPrices.value = JSON.stringify(s.model_prices || {}, null, 2);
		if (pricesError) pricesError.hidden = true;
		applyingSettings = false;
		updateCostColumn();
	});
}
