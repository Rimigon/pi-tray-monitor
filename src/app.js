const rows = document.getElementById("rows");
const stats = document.getElementById("stats-chips");
const empty = document.getElementById("empty");
const search = document.getElementById("search");
const conn = document.getElementById("conn");
const detail = document.getElementById("detail");
const listCount = document.getElementById("list-count");

let sessions = [];
// Активный фильтр статусов (клик по чипсу сводки). null — все статусы.
let activeFilter = null;
// Live token-rate: запоминаем время и tokens_out последнего обновления на
// сессию, чтобы оценивать скорость последнего сообщения (ток/с). Приближённо,
// без точных временных меток с хаба — но даёт «живую» индикацию активности.
const prevOut = {};
const sessionRates = {};

// esc/setHTML/appendHTML/initHub/hubPort/hubToken/tauriInvoke — из shared.js
// (загружается перед app.js). Раньше дублировались здесь и в stats.js.
// tauriInvoke объявлен в shared.js и виден здесь через общий global-lexical
// scope классических скриптов; повторное const тут давало SyntaxError
// «Identifier 'tauriInvoke' has already been declared» и валило весь app.js.

// Настройки валюты/show_cost для таблицы сессий (stats.js хранит свои в
// window.costSettings — туда же кладём при загрузке).
// `let`, а не `const`: символ обновляется из настроек (applyCostConfig,
// loadSettings, settings-changed). С `const` переприсвоение бросало бы
// TypeError и символ валюты в таблице навсегда оставался бы "$".
let currencySymbol = "$";

// Статусы приходят как wire-формат; для отображения используем русские метки.
const STATUS_RU = {
	working: "работает",
	idle: "ожидание",
	"needs-you": "нужен ответ",
	error: "ошибка",
	done: "готово",
};

// esc — из shared.js (загружен раньше app.js).
function ctxColor(pct) {
	if (pct >= 90) return "var(--error)";
	if (pct >= 70) return "var(--needs)";
	return "var(--done)";
}

let lastOpenAt = 0;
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

// Клик по строке выбирает сессию: подробности показываются в карточке справа.
// Открытие окна сессии — явное действие: кнопка в карточке, двойной клик
// или Enter на строке.
let selectedFile = null;
let visibleList = [];

const STATUS_GLYPH = {
	working: ">",
	"needs-you": "!",
	error: "x",
	idle: "~",
	done: "+",
};

function statusColor(st) {
	// Имена CSS-переменных совпадают с wire-статусами: needs-you -> --needs.
	return `var(--${st === "needs-you" ? "needs" : st})`;
}

function ctxBar(pct, n) {
	const filled = Math.round((Math.max(0, Math.min(100, pct)) / 100) * n);
	return "\u2588".repeat(filled).padEnd(n, "\u00b7");
}

function sessionByFile(sf) {
	return sessions.find((x) => x.session_file === sf) || null;
}

// Выбранная сессия: если прежний выбор исчез или отфильтрован, берём первую
// видимую, чтобы карточка не показывала призрак.
function selectedSession() {
	let s = visibleList.find((x) => x.session_file === selectedFile);
	if (!s) s = visibleList[0] || null;
	selectedFile = s ? s.session_file : null;
	return s;
}

function markSelectedRow() {
	const cur = selectedSession();
	const sf = cur ? cur.session_file : null;
	for (const tr of rows.querySelectorAll("tr")) {
		tr.classList.toggle("on", tr.dataset.sessionFile === sf);
	}
}

function selectRow(tr) {
	if (!tr || !tr.dataset.sessionFile) return;
	selectedFile = tr.dataset.sessionFile;
	markSelectedRow();
	renderDetail();
}

function moveSelection(delta) {
	if (!visibleList.length) return;
	const cur = selectedSession();
	const at = cur
		? visibleList.findIndex((x) => x.session_file === cur.session_file)
		: -1;
	const i = Math.max(0, Math.min(visibleList.length - 1, at + delta));
	selectedFile = visibleList[i].session_file;
	markSelectedRow();
	renderDetail();
	for (const tr of rows.querySelectorAll("tr")) {
		if (tr.dataset.sessionFile === selectedFile) {
			tr.focus();
			tr.scrollIntoView({ block: "nearest" });
			break;
		}
	}
}

// Карточка выбранной сессии: контекст, метрики, действия.
function renderDetail() {
	if (!detail) return;
	const s = selectedSession();
	if (!s) {
		setHTML(
			detail,
			`<div class="d-hint">Сессия не выбрана: кликните строку слева.</div>`,
		);
		return;
	}
	const name = s.session_name || s.session_file.split(/[\\/]/).pop();
	const stRu = STATUS_RU[s.status] || s.status;
	const ctx = s.context_pct == null ? null : s.context_pct;
	const rate = sessionRates[s.session_file] || 0;
	const cost = s.cost == null ? null : esc(currencySymbol) + s.cost.toFixed(3);
	const showCost = document.body.classList.contains("show-cost");
	const ctxNum = ctx == null ? "нет" : `${ctx.toFixed(0)}%`;
	const ctxBarHtml =
		ctx == null
			? ""
			: `<span class="ascii" style="--gc:${ctxColor(ctx)}">${ctxBar(ctx, 18)}</span>`;
	setHTML(
		detail,
		`<div class="d-head">
			<span class="d-name">${esc(name)}</span>
			<span class="grow"></span>
			<span class="st" style="--sc:${statusColor(s.status)}">${STATUS_GLYPH[s.status] || "?"} ${esc(stRu)}</span>
		</div>
		<div class="d-path">${esc(s.cwd)}</div>
		<div class="d-big"><span class="d-num">${ctxNum}</span>${ctxBarHtml}</div>
		<div class="d-kv">
			<span class="k">сейчас</span><span class="v">${esc(s.detail || "нет данных")}${
				rate ? ` <span class="meta">${fmtRate(rate)}</span>` : ""
			}</span>
			<span class="k">модель</span><span class="v">${esc(s.model || "неизвестна")}</span>
			<span class="k">pid</span><span class="v">${esc(String(s.pid))}</span>
			<span class="k">файл сессии</span><span class="v meta">${esc(s.session_file)}</span>
			${
				showCost
					? `<span class="k">стоимость</span><span class="v">${cost == null ? "нет данных" : cost}</span>`
					: ""
			}
		</div>
		<div class="d-actions">
			<button type="button" class="btn primary" data-act="open">Открыть окно</button>
			<button type="button" class="btn" data-act="term">Терминал в папке</button>
			<button type="button" class="btn" data-act="copy-cwd">Копировать cwd</button>
			<button type="button" class="btn" data-act="copy-file">Копировать файл</button>
		</div>`,
	);
	for (const b of detail.querySelectorAll("button[data-act]")) {
		const act = b.dataset.act;
		b.addEventListener("click", () => {
			if (act === "open") openSession(s);
			else if (act === "term") openTerminal(s);
			else if (act === "copy-cwd") copyText(s.cwd);
			else if (act === "copy-file") copyText(s.session_file);
		});
	}
}

rows.addEventListener("click", (e) => {
	selectRow(e.target.closest("tr"));
});

// Двойной клик тоже открывает окно сессии.
rows.addEventListener("dblclick", (e) => {
	const tr = e.target.closest("tr");
	const s = tr && sessionByFile(tr.dataset.sessionFile);
	if (s) openSession(s);
});

// Клавиатурная доступность: Enter/Space открывает сессию как раньше.
rows.addEventListener("keydown", (e) => {
	if (e.key !== "Enter" && e.key !== " ") return;
	const tr = e.target.closest("tr");
	if (!tr) return;
	e.preventDefault();
	const s = sessionByFile(tr.dataset.sessionFile);
	if (s) openSession(s);
});

function renderChips(agg) {
	// Чипсы кликабельны — фильтруют список по статусу. data-filter="" (итог)
	// сбрасывает фильтр. Активный чипс подсвечивается классом .active.
	// Хаб может не прислать нулевые поля сводки (например, done опускается),
	// поэтому числа приводим к 0, а не печатаем undefined.
	const n = (v) => (Number.isFinite(v) ? v : 0);
	const chips = [
		{ st: "working", c: "var(--working)", num: n(agg.working), lbl: "работают" },
		{
			st: "needs-you",
			c: "var(--needs)",
			num: n(agg.needs_you),
			lbl: "нужен ответ",
		},
		{ st: "error", c: "var(--error)", num: n(agg.error), lbl: "ошибки" },
		{ st: "idle", c: "var(--idle)", num: n(agg.idle), lbl: "ожидают" },
		{ st: "done", c: "var(--done)", num: n(agg.done), lbl: "готово" },
	];
	const chipHtml = chips
		.map(
			(x) =>
				`<button type="button" class="chip${activeFilter === x.st ? " active" : ""}" data-filter="${x.st}"><span class="dot" style="--c:${x.c}"></span><span class="num">${x.num}</span><span class="lbl">${esc(x.lbl)}</span></button>`,
		)
		.join("");
	const totalActive = activeFilter === null ? " active" : "";
	setHTML(
		stats,
		chipHtml +
			`<button type="button" class="chip total${totalActive}" data-filter=""><span class="num">${agg.total}</span><span class="lbl">сессий</span></button>`,
	);
}

// Делегированный клик по сводным чипсам — переключает фильтр статуса.
stats.addEventListener("click", (e) => {
	const btn = e.target.closest(".chip[data-filter]");
	if (!btn) return;
	const f = btn.dataset.filter;
	activeFilter = f || null;
	renderChips(computeAggregate(sessions));
	renderRows();
});

function renderRows() {
	const q = search.value.toLowerCase();
	const order = { "needs-you": 0, error: 1, working: 2, idle: 3, done: 4 };
	const list = sessions
		.filter(
			(s) =>
				(!activeFilter || s.status === activeFilter) &&
				(!q ||
					(s.session_name || s.session_file).toLowerCase().includes(q) ||
					s.cwd.toLowerCase().includes(q)),
		)
		.sort((a, b) => (order[a.status] ?? 9) - (order[b.status] ?? 9));

	const hasRows = list.length > 0;
	empty.hidden = hasRows;
	// Если включён фильтр статуса и он ничего не дал — покажем подсказку,
	// а не «нет сессий» (которая значит «вообще никаких»).
	const emptyTitle = empty.querySelector(".empty-title");
	const emptySub = empty.querySelector(".empty-sub");
	if (!hasRows && emptyTitle && emptySub) {
		if (activeFilter && sessions.length > 0) {
			emptyTitle.textContent = "Нет сессий с этим статусом";
			emptySub.textContent = "Сбросьте фильтр (кликните «сессий» в сводке).";
			empty.classList.add("filtered");
		} else {
			emptyTitle.textContent = "Нет активных сессий";
			emptySub.replaceChildren(
				document.createTextNode("Запустите "),
				(() => {
					const c = document.createElement("code");
					c.textContent = "pi";
					return c;
				})(),
				document.createTextNode(" в любом терминале — сессия появится здесь."),
			);
			empty.classList.remove("filtered");
		}
	}

	const rowsHtml = list
		.map((s) => {
			const name = s.session_name || s.session_file.split(/[\\/]/).pop();
			const model = s.model ? s.model.split("/").pop() : "нет";
			const ctx = s.context_pct == null ? null : s.context_pct;
			const ctxCell =
				ctx == null
					? '<span class="ascii" style="--gc:var(--text-faint)">нет</span>'
					: `<span class="ascii" style="--gc:${ctxColor(ctx)}">${ctxBar(ctx, 6)} ${ctx.toFixed(0)}%</span>`;
			return `<tr data-session-file="${esc(s.session_file)}" data-pid="${esc(s.pid)}" data-cwd="${esc(s.cwd)}" tabindex="0" role="button" aria-label="Выбрать сессию ${esc(name)}" style="--sc:${statusColor(s.status)}">
        <td class="g">${STATUS_GLYPH[s.status] || "?"}</td>
        <td><div class="r-name">${esc(name)}</div><div class="r-sub">${esc(model)} · ${esc(String(s.pid))}</div></td>
        <td class="r">${ctxCell}</td>
      </tr>`;
		})
		.join("");
	visibleList = list;
	if (listCount) listCount.textContent = String(list.length);
	setHTML(rows, rowsHtml);
	markSelectedRow();
	renderDetail();
}

function render(agg) {
	if (agg) renderChips(agg);
	renderRows();
}

// Вычислить сводку статусов из списка сессий — WS-стрим шлёт только Vec,
// без aggregate, поэтому чипсы сводки обновляем сами (раньше они застывали
// после загрузки).
function computeAggregate(list) {
	let working = 0;
	let needsYou = 0;
	let error = 0;
	let idle = 0;
	let done = 0;
	for (const s of list) {
		switch (s.status) {
			case "working":
				working++;
				break;
			case "needs-you":
				needsYou++;
				break;
			case "error":
				error++;
				break;
			case "done":
				done++;
				break;
			// «calm» — приоритет пустого списка сессий; у отдельной сессии
			// такого статуса не бывает. Любое неизвестное значение — в idle.
			default:
				idle++;
		}
	}
	const priority = error
		? "error"
		: needsYou
			? "needs-you"
			: working
				? "working"
				: done
					? "done"
					: list.length
						? "idle"
						: "calm";
	return {
		total: list.length,
		working,
		needs_you: needsYou,
		error,
		idle,
		done,
		priority,
	};
}

async function loadState() {
	try {
		const r = await fetch(`http://127.0.0.1:${hubPort()}/state`, {
			headers: hubToken() ? { Authorization: `Bearer ${hubToken()}` } : {},
		});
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

search.addEventListener("input", () => {
	// Debounce: иначе при каждом нажатии полная перерисовка <tbody>
	// (setHTML) рефлоуит таблицу — layout-thrash при большом списке.
	clearTimeout(searchTimer);
	searchTimer = setTimeout(renderRows, 120);
});

let searchTimer = null;

// WS с экспоненциальным backoff и паузой в скрытой вкладке: раньше
// sock.onclose перезапускал ws() каждые 2с без ограничений → reconnect-storm
// при лежащем хабе и лишние подключения в скрытой вкладке.
let wsBackoff = 1000;
const WS_MAX_BACKOFF = 30000;
let wsStarted = false; // флаг: первый HTTP-снимок загружен, можно доверять WS

// Коалесцирование рендера WS-обновлений: хаб может пушить несколько снимков
// подряд (бродкасты при нескольких сессиях). Раньше каждый onmessage делал
// полный setHTML <tbody> + чипсы → layout-thrash. Теперь слияем в один кадр
// через requestAnimationFrame.
let renderScheduled = false;
function scheduleRender() {
	if (renderScheduled) return;
	renderScheduled = true;
	requestAnimationFrame(() => {
		renderScheduled = false;
		renderChips(computeAggregate(sessions));
		renderRows();
	});
}
// Оценить live token-rate по двум соседним обновлениям: tokens_out — это
// токены последнего сообщения, dt — время с предыдущего обновления сессии.
function updateRates() {
	const now = performance.now();
	for (const s of sessions) {
		if (s.tokens_out == null) continue;
		const prev = prevOut[s.session_file];
		if (prev && s.tokens_out !== prev.out && now - prev.t > 0) {
			const dt = (now - prev.t) / 1000;
			if (dt > 0) sessionRates[s.session_file] = s.tokens_out / dt;
		}
		prevOut[s.session_file] = { out: s.tokens_out, t: now };
	}
}
function fmtRate(r) {
	if (!r || r <= 0) return "";
	if (r < 10) return r.toFixed(1) + " т/с";
	return Math.round(r) + " т/с";
}

function ws() {
	// WS не позволяет задать HTTP-заголовки при открытии, поэтому токен
	// передаём query-параметром — middleware хаба принимает и заголовок, и ?token.
	const tok = hubToken();
	const url = tok
		? `ws://127.0.0.1:${hubPort()}/stream?token=${encodeURIComponent(tok)}`
		: `ws://127.0.0.1:${hubPort()}/stream`;
	const sock = new WebSocket(url);
	sock.onopen = () => {
		wsBackoff = 1000; // успех — сброс
		setConn(true);
	};
	sock.onmessage = (e) => {
		try {
			sessions = JSON.parse(e.data);
			wsStarted = true;
			updateRates();
			scheduleRender();
		} catch (err) {
			// Битый кадр от хаба не должен валить весь стрим — логируем,
			// оставляем последние валидные sessions, не выставляем wsStarted.
			console.warn("WS parse failed", err);
		}
	};
	sock.onclose = () => {
		setConn(false);
		scheduleWs();
	};
	sock.onerror = () => {
		try {
			sock.close();
		} catch {}
	};
}
function scheduleWs() {
	// В скрытой вкладке не плодим подключения (visibility меняется — переснапаем).
	if (document.hidden) {
		const onVis = () => {
			if (!document.hidden) {
				document.removeEventListener("visibilitychange", onVis);
				wsBackoff = 1000;
				ws();
			}
		};
		document.addEventListener("visibilitychange", onVis);
		return;
	}
	setTimeout(() => ws(), wsBackoff);
	wsBackoff = Math.min(wsBackoff * 2, WS_MAX_BACKOFF);
}
// При выходе из скрытой вкладки — переснап WS, если он лежал.
document.addEventListener("visibilitychange", () => {
	if (!document.hidden && wsStarted) scheduleWs();
});

// Применить show_cost-колонку и символ валюты из настроек к таблице сессий.
async function applyCostConfig() {
	if (!tauriInvoke) return;
	try {
		const s = await tauriInvoke("get_settings");
		currencySymbol = cleanCurrencySymbol(s.currency_symbol);
		window.costSettings = {
			show_cost: !!s.show_cost,
			currency_symbol: currencySymbol,
		};
		document.body.classList.toggle("show-cost", !!s.show_cost);
		// Строка стоимости в карточке зависит от этой настройки —
		// перерисовываем сразу, не дожидаясь следующего обновления от хаба.
		renderRows();
	} catch (e) {
		console.error("applyCostConfig failed", e);
	}
}

// Очистить символ валюты: вырезаем HTML-значимые символы и ограничиваем длину.
// Дублирует защиту на стороне отправки (рендер экранирует esc()), чтобы битый
// файл настроек/трей-событие не приводили к XSS даже при изменении рендера.
function cleanCurrencySymbol(s) {
	// Белый список: буквы (включая кириллицу), цифры и валютные символы.
	// Отсекает всё HTML-опасное и ограничивает длину 4 символами.
	const clean = String(s || "")
		.replace(/[^A-Za-z0-9\u0400-\u04FF¤$€£¥₽]/g, "")
		.slice(0, 4);
	return clean || "$";
}

(async () => {
	await initHub();
	// Сначала HTTP-снимок (гарантия начального состояния), затем WS.
	// Раньше оба стартовали конкурентно — last-writer-wins мог оставить stale
	// таблицу, пока WS не пушнул следующий снимок.
	await loadState();
	ws();
	applyCostConfig();
})();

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
		const whichMap = {
			sessions: "sessions",
			stats: "stats",
			settings: "settings",
		};
		const active = whichMap[which] || "sessions";
		tabSessions.classList.toggle("active", active === "sessions");
		tabStats.classList.toggle("active", active === "stats");
		tabSettings.classList.toggle("active", active === "settings");
		// A11y: держим aria-selected в синхронизации с active, чтобы SR
		// корректно сообщали выбранную вкладку.
		tabSessions.setAttribute("aria-selected", active === "sessions");
		tabStats.setAttribute("aria-selected", active === "stats");
		tabSettings.setAttribute("aria-selected", active === "settings");
		viewSessions.hidden = active !== "sessions";
		viewStats.hidden = active !== "stats";
		viewSettings.hidden = active !== "settings";
		if (active === "stats" && typeof window.loadStats === "function")
			window.loadStats();
		if (active === "settings") loadSettings();
	}
	tabSessions.addEventListener("click", () => showTab("sessions"));
	tabStats.addEventListener("click", () => showTab("stats"));
	tabSettings.addEventListener("click", () => showTab("settings"));
	window.__showTab = showTab;
})();

// Настройки уведомлений/звука — синхронно с меню трея через событие settings-changed.
const tauriInvokeSettings =
	window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
const setNotifications = document.getElementById("set-notifications");
const setSound = document.getElementById("set-sound");
const setShowCost = document.getElementById("set-show-cost");
const setCurrency = document.getElementById("set-currency");
const setPrices = document.getElementById("set-prices");
const pricesError = document.getElementById("prices-error");
const setDnd = document.getElementById("set-dnd");
const setDndStart = document.getElementById("set-dnd-start");
const setDndEnd = document.getElementById("set-dnd-end");
const setBudgetDaily = document.getElementById("set-budget-daily");
const setBudgetMonthly = document.getElementById("set-budget-monthly");
let applyingSettings = false;

async function loadSettings() {
	if (!tauriInvokeSettings) return;
	try {
		const s = await tauriInvokeSettings("get_settings");
		applyingSettings = true;
		try {
			setNotifications.checked = !!s.notifications;
			setSound.checked = !!s.sound;
			setShowCost.checked = !!s.show_cost;
			setCurrency.value = cleanCurrencySymbol(s.currency_symbol);
			currencySymbol = cleanCurrencySymbol(s.currency_symbol);
			window.costSettings = {
				show_cost: !!s.show_cost,
				currency_symbol: currencySymbol,
			};
			setPrices.value = JSON.stringify(s.model_prices || {}, null, 2);
			pricesError.hidden = true;
			if (setDnd) setDnd.checked = !!s.dnd_enabled;
			if (setDndStart) setDndStart.value = Number(s.dnd_start ?? 0);
			if (setDndEnd) setDndEnd.value = Number(s.dnd_end ?? 0);
			if (setBudgetDaily)
				setBudgetDaily.value = s.budget_daily == null ? "" : s.budget_daily;
			if (setBudgetMonthly)
				setBudgetMonthly.value =
					s.budget_monthly == null ? "" : s.budget_monthly;
			updateCostColumn();
		} finally {
			// finally, а не вручную в конце тела: при любом throw выше
			// (битый ответ хаба) флаг иначе залипал бы true и все будущие
			// изменения настроек молча глотались.
			applyingSettings = false;
		}
	} catch (e) {
		console.error("get_settings failed", e);
	}
}

function updateCostColumn() {
	const show = setShowCost?.checked;
	document.body.classList.toggle("show-cost", show);
}

// Пустое поле бюджета -> null (Option<f64>::None на стороне Rust), иначе число.
function numOrNone(v) {
	if (v == null || String(v).trim() === "") return null;
	const n = Number(v);
	return Number.isFinite(n) ? n : null;
}

// Ограничить значение поля часа интервалом 0..23 (число из input number).
function clampHour(v) {
	const n = Number(v);
	if (!Number.isFinite(n)) return 0;
	return Math.max(0, Math.min(23, Math.trunc(n)));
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
			currency_symbol: cleanCurrencySymbol(setCurrency.value),
			model_prices: modelPrices,
			dnd_enabled: !!setDnd?.checked,
			dnd_start: clampHour(setDndStart?.value),
			dnd_end: clampHour(setDndEnd?.value),
			budget_daily: numOrNone(setBudgetDaily?.value),
			budget_monthly: numOrNone(setBudgetMonthly?.value),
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
setDnd?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setDndStart?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setDndEnd?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setBudgetDaily?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
setBudgetMonthly?.addEventListener("change", () => {
	if (applyingSettings) return;
	pushSettings();
});
// Debounce JSON-парсинга и отправки прайс-листа: textarea генерирует
// событие на каждое нажатие, а parse + set_settings на каждый ввод —
// это десятки лишних записей файла настроек и инвалидаций кеша статистики.
let pricesTimer = null;
setPrices?.addEventListener("input", () => {
	if (applyingSettings) return;
	clearTimeout(pricesTimer);
	pricesTimer = setTimeout(pushSettings, 500);
});

// --- Сброс накопленного журнала статистики ---
// Двухшаговое подтверждение вместо диалога: первый клик «взводит», второй
// выполняет. Так не зависим от window.confirm в webview.
const resetLedgerBtn = document.getElementById("reset-ledger");
const resetLedgerStatus = document.getElementById("reset-ledger-status");
let resetArmed = false;

function disarmReset() {
	resetArmed = false;
	if (!resetLedgerBtn) return;
	resetLedgerBtn.textContent = "Сбросить накопленную историю";
	resetLedgerBtn.classList.remove("armed");
}

resetLedgerBtn?.addEventListener("click", async () => {
	if (!tauriInvokeSettings || resetLedgerBtn.disabled) return;
	if (!resetArmed) {
		resetArmed = true;
		resetLedgerBtn.textContent = "Точно сбросить? Нажмите ещё раз";
		resetLedgerBtn.classList.add("armed");
		if (resetLedgerStatus)
			resetLedgerStatus.textContent =
				"Останется только то, что лежит на диске сейчас.";
		setTimeout(() => {
			if (resetArmed) {
				disarmReset();
				if (resetLedgerStatus) resetLedgerStatus.textContent = "";
			}
		}, 6000);
		return;
	}
	disarmReset();
	resetLedgerBtn.disabled = true;
	if (resetLedgerStatus) resetLedgerStatus.textContent = "Пересчитываю…";
	try {
		await tauriInvokeSettings("reset_stats_ledger");
		if (resetLedgerStatus)
			resetLedgerStatus.textContent = "Готово, журнал очищен";
		if (typeof window.loadStats === "function") window.loadStats(true);
	} catch (e) {
		console.error("reset_stats_ledger failed", e);
		if (resetLedgerStatus)
			resetLedgerStatus.textContent = "Не получилось: " + e;
	} finally {
		resetLedgerBtn.disabled = false;
	}
});

// Синхронизация при переключении из меню трея.
if (window.__TAURI__?.event?.listen) {
	window.__TAURI__.event.listen("settings-changed", (e) => {
		const s = e.payload || {};
		applyingSettings = true;
		if (setNotifications) setNotifications.checked = !!s.notifications;
		if (setSound) setSound.checked = !!s.sound;
		if (setShowCost) setShowCost.checked = !!s.show_cost;
		if (setCurrency) setCurrency.value = cleanCurrencySymbol(s.currency_symbol);
		currencySymbol = cleanCurrencySymbol(s.currency_symbol);
		window.costSettings = {
			show_cost: !!s.show_cost,
			currency_symbol: currencySymbol,
		};
		if (setPrices)
			setPrices.value = JSON.stringify(s.model_prices || {}, null, 2);
		if (setDnd) setDnd.checked = !!s.dnd_enabled;
		if (setDndStart) setDndStart.value = Number(s.dnd_start ?? 0);
		if (setDndEnd) setDndEnd.value = Number(s.dnd_end ?? 0);
		if (setBudgetDaily)
			setBudgetDaily.value = s.budget_daily == null ? "" : s.budget_daily;
		if (setBudgetMonthly)
			setBudgetMonthly.value = s.budget_monthly == null ? "" : s.budget_monthly;
		if (pricesError) pricesError.hidden = true;
		applyingSettings = false;
		updateCostColumn();
		renderRows();
	});
}

// --- Контекстное меню строки сессии (правый клик) ---
const ctxMenu = document.getElementById("ctx-menu");

function showCtxMenu(x, y, s) {
	if (!ctxMenu || !tauriInvoke) return;
	const items = [
		{ label: "Открыть / фокус на окно", act: () => openSession(s) },
		{ label: "Открыть терминал в папке", act: () => openTerminal(s) },
		{ sep: true },
		{ label: "Копировать cwd", act: () => copyText(s.cwd) },
		{ label: "Копировать session_file", act: () => copyText(s.session_file) },
		{ label: "Копировать PID", act: () => copyText(String(s.pid)) },
	];
	setHTML(
		ctxMenu,
		items
			.map((it) =>
				it.sep
					? `<span class="ctx-sep"></span>`
					: `<button type="button" class="ctx-item" role="menuitem">${esc(it.label)}</button>`,
			)
			.join(""),
	);
	// Привязываем действия к кнопкам (в DOM-порядке, пропуская разделители).
	let bi = 0;
	const buttons = ctxMenu.querySelectorAll(".ctx-item");
	for (const it of items) {
		if (it.sep) continue;
		buttons[bi].addEventListener("click", () => it.act());
		bi++;
	}
	ctxMenu.style.left = `${Math.min(x, window.innerWidth - 220)}px`;
	ctxMenu.style.top = `${Math.min(y, window.innerHeight - 200)}px`;
	ctxMenu.hidden = false;
}

function hideCtxMenu() {
	if (ctxMenu) ctxMenu.hidden = true;
}

async function openTerminal(s) {
	if (!tauriInvoke) return;
	try {
		await tauriInvoke("open_session", {
			sessionFile: s.session_file,
			pid: s.pid,
			cwd: s.cwd,
		});
	} catch (e) {
		console.error("open terminal failed", e);
	}
}

async function copyText(t) {
	try {
		await navigator.clipboard.writeText(String(t ?? ""));
	} catch (e) {
		console.warn("clipboard write failed", e);
	}
}

rows.addEventListener("contextmenu", (e) => {
	const tr = e.target.closest("tr");
	if (!tr) return;
	const sf = tr.dataset.sessionFile;
	const s = sessions.find((x) => x.session_file === sf);
	if (!s) return;
	e.preventDefault();
	showCtxMenu(e.clientX, e.clientY, s);
});

// Закрытие меню по клику вне его или по Escape.
document.addEventListener("click", (e) => {
	if (!ctxMenu || ctxMenu.hidden) return;
	if (!ctxMenu.contains(e.target)) hideCtxMenu();
});
document.addEventListener("keydown", (e) => {
	if (e.key === "Escape") hideCtxMenu();
});

// --- Переключатель темы (auto / light / dark) ---
const THEME_KEY = "pi-tray-theme";
const themeToggle = document.getElementById("theme-toggle");
function applyTheme(mode) {
	// mode: "auto" | "light" | "dark"
	const sysDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches;
	const dark = mode === "dark" || (mode === "auto" && sysDark);
	document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");
	if (themeToggle) {
		// Иконку рисует CSS по data-theme, здесь только режим и подпись.
		themeToggle.dataset.mode = mode;
		const ru = dark ? "тёмная" : "светлая";
		themeToggle.title =
			mode === "auto"
				? `Тема: как в системе (${ru}). Нажмите, чтобы переключить`
				: `Тема: ${ru}. Нажмите, чтобы переключить`;
	}
}
function cycleTheme() {
	// Переключаем строго между светлой и тёмной от текущего вида, без третьего
	// состояния «авто»: раньше цикл был авто -> светлая -> тёмная, и при светлой
	// системе первый клик (авто -> светлая) не менял ничего, нужно было два.
	const cur = localStorage.getItem(THEME_KEY) || "auto";
	const sysDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches;
	const dark = cur === "dark" || (cur === "auto" && sysDark);
	const next = dark ? "light" : "dark";
	localStorage.setItem(THEME_KEY, next);
	applyTheme(next);
}
applyTheme(localStorage.getItem(THEME_KEY) || "auto");
themeToggle?.addEventListener("click", cycleTheme);
window
	.matchMedia?.("(prefers-color-scheme: dark)")
	.addEventListener?.("change", () => {
		if ((localStorage.getItem(THEME_KEY) || "auto") === "auto")
			applyTheme("auto");
	});

// --- Кнопка «переподключиться»: свежий HTTP-снимок + рестарт WS ---
const reconnectBtn = document.getElementById("reconnect");
reconnectBtn?.addEventListener("click", () => {
	loadState();
	// Закрыть текущий сокет — onclose перезапустит WS по backoff. Чтобы
	// ускорить, дёрнем scheduleWs сразу (сбросив backoff).
	wsBackoff = 1000;
	scheduleWs();
});

// --- Клавиатурные шорткаты ---
// / — фокус на поиск; R — обновить статистику; 1/2/3 — вкладки; Esc — сброс.
document.addEventListener("keydown", (e) => {
	// Не перехватываем, когда пользователь печатает в поле ввода/textarea.
	const tag = (e.target && e.target.tagName) || "";
	const editable =
		tag === "INPUT" ||
		tag === "TEXTAREA" ||
		tag === "SELECT" ||
		e.target?.isContentEditable;
	if (e.key === "Escape") {
		if (activeFilter) {
			activeFilter = null;
			renderChips(computeAggregate(sessions));
			renderRows();
		}
		if (document.activeElement && document.activeElement.blur)
			document.activeElement.blur();
		return;
	}
	if (editable) return;
	if (e.key === "/") {
		e.preventDefault();
		search?.focus();
		search?.select();
	} else if (e.key === "r" || e.key === "R") {
		if (typeof window.loadStats === "function") window.loadStats(true);
	} else if (e.key === "j" || e.key === "k") {
		moveSelection(e.key === "j" ? 1 : -1);
	} else if (e.key === "1") {
		showTabGlobal("sessions");
	} else if (e.key === "2") {
		showTabGlobal("stats");
	} else if (e.key === "3") {
		showTabGlobal("settings");
	}
});

// showTab объявлен в IIFE-замыкании; экспортируем глобально для шортката.
function showTabGlobal(which) {
	const fn = window.__showTab;
	if (typeof fn === "function") fn(which);
}
