// Статистика по session-файлам. Данные: GET /stats (сканер JSONL на стороне хаба).
// Метрики — токены/сообщения/ходы/инструменты (не деньги: подписки).

// Палитра графиков: тёплый графит с амбером, без неонового фиолетового.
const PALETTE = [
	"#d5a24c",
	"#8fa2b8",
	"#6fa07a",
	"#c07a4a",
	"#5aa9e6",
	"#a8a29a",
	"#b8a05c",
	"#e2705a",
	"#5fc08d",
	"#8ec7c0",
	"#7c8590",
	"#d9c48a",
];

// Число недель в heatmap «по дням». Дублировалось литералом в заголовке
// и в heatmap() — вынесено в константу, чтобы не рассыпаться.
const WEEKS = 16;

let lastStatsData = null;
let currentPeriod = "all";

function fmtNum(n) {
	n = Number(n) || 0;
	if (n >= 1e9) return (n / 1e9).toFixed(2) + "млр";
	if (n >= 1e6) return (n / 1e6).toFixed(1) + "млн";
	if (n >= 1e3) return (n / 1e3).toFixed(1) + "тыс.";
	return String(n);
}
function fmtCost(n) {
	// Символ валюты — пользовательские данные (из настроек), экранируем:
	// иначе crafting currency_symbol = '><img src=x onerror=...>' рендерился в
	// setHTML → XSS в привилегированном webview Tauri (с withGlobalTauri).
	const symbol = window.costSettings?.currency_symbol || "$";
	return esc(symbol) + Number(n || 0).toFixed(3);
}
function showCostStats() {
	return window.costSettings?.show_cost === true;
}
function fmtDate(iso) {
	if (!iso) return "—";
	return iso.slice(0, 10);
}
function fmtTps(v) {
	const n = Number(v) || 0;
	if (n <= 0) return "—";
	if (n < 10) return n.toFixed(1) + " ток/с";
	return Math.round(n) + " ток/с";
}
function baseName(p) {
	return (
		String(p || "")
			.split(/[\\/]/)
			.filter(Boolean)
			.pop() ||
		p ||
		"—"
	);
}

// esc/setHTML/appendHTML/initHub/hubPort/hubToken — из shared.js (загружается
// перед stats.js). Раньше дублировались здесь и в app.js.

// SVG donut по долям.
function donut(items, size = 180, thickness = 30) {
	const total = items.reduce((s, x) => s + (x.value || 0), 0) || 1;
	const r = (size - thickness) / 2;
	const C = 2 * Math.PI * r;
	const cx = size / 2,
		cy = size / 2;
	let offset = 0;
	const segs = items
		.map((it, i) => {
			const frac = (it.value || 0) / total;
			const dash = (frac * C).toFixed(2);
			const seg = `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${it.color || PALETTE[i % PALETTE.length]}" stroke-width="${thickness}" stroke-dasharray="${dash} ${C}" stroke-dashoffset="${(-offset).toFixed(2)}" transform="rotate(-90 ${cx} ${cy})" />`;
			offset += frac * C;
			return seg;
		})
		.join("");
	return `<svg class="donut" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">${segs}<text x="50%" y="48%" class="donut-num">${fmtNum(total)}</text><text x="50%" y="62%" class="donut-lbl">всего</text></svg>`;
}

function legendHtml(items) {
	return `<div class="legend">${items
		.map(
			(m, i) =>
				`<div class="legend-row"><span class="legend-dot" style="background:${m.color || PALETTE[i % PALETTE.length]}"></span><span class="legend-lbl">${esc(m.label)}</span><b>${fmtNum(m.value)}</b></div>`,
		)
		.join("")}</div>`;
}

// Горизонтальные бары.
function hbars(items, opts = {}) {
	const max = Math.max(1, ...items.map((x) => x.value || 0));
	const unit = opts.unit || "";
	return items
		.map((x, i) => {
			const w = Math.round(((x.value || 0) / max) * 100);
			return `<div class="hbar-row">
        <span class="hbar-lbl" title="${esc(x.label)}">${esc(x.label)}</span>
        <span class="hbar-track"><span class="hbar-fill" style="width:${w}%;background:${PALETTE[i % PALETTE.length]}"></span></span>
        <span class="hbar-val">${fmtNum(x.value)}${unit}</span>
      </div>`;
		})
		.join("");
}

// Вертикальные бары (крупные, подписи — разреженные, не накладываются).
function vbars(values, labels, opts = {}) {
	const max = Math.max(1, ...values.map((x) => x.value || 0));
	const h = opts.height || 130;
	const n = values.length;
	const showEvery = Math.max(1, Math.ceil(n / 8));
	const plot = values
		.map((v, i) => {
			const bh = Math.round(((v.value || 0) / max) * h);
			return `<div class="vbar" title="${esc(labels[i] || "")}: ${fmtNum(v.value)}"><div class="vbar-col" style="height:${Math.max(bh, 2)}px;background:${v.color || PALETTE[i % PALETTE.length]}"></div></div>`;
		})
		.join("");
	const xaxis = values
		.map(
			(_v, i) =>
				`<div class="vbar-x">${i % showEvery === 0 ? esc(labels[i] || "") : ""}</div>`,
		)
		.join("");
	return `<div class="vbars"><div class="vbars-plot" style="height:${h}px">${plot}</div><div class="vbars-x">${xaxis}</div></div>`;
}

// Heatmap по UTC, столбцы = недели (с воскресенья), строки = дни недели.
function heatmap(dayMap, endDay) {
	if (!endDay) endDay = new Date().toISOString().slice(0, 10);
	const end = new Date(endDay + "T00:00:00Z");
	const weeks = WEEKS;
	const endDow = end.getUTCDay();
	const lastSunday = new Date(end.getTime() - endDow * 86400000);
	const maxT = Math.max(1, ...Object.values(dayMap).map(Number));
	let cols = "";
	for (let w = weeks - 1; w >= 0; w--) {
		const sun = new Date(lastSunday.getTime() - w * 7 * 86400000);
		let col = "";
		for (let d = 0; d < 7; d++) {
			const day = new Date(sun.getTime() + d * 86400000);
			const key = day.toISOString().slice(0, 10);
			const t = Number(dayMap[key] || 0);
			const lvl = t === 0 ? 0 : Math.min(4, Math.ceil((t / maxT) * 4));
			col += `<div class="hm-cell hm-l${lvl}" title="${key}: ${fmtNum(t)}"></div>`;
		}
		cols += `<div class="hm-week">${col}</div>`;
	}
	return `<div class="heatmap">${cols}</div>`;
}

function renderStats(s) {
	lastStatsData = s;
	const content = document.getElementById("stats-content");
	const bar = document.getElementById("stats-period-bar");
	if (!s) return;
	bar.hidden = false;
	content.replaceChildren();
	content.appendChild(renderOverview(s));
	content.appendChild(renderModelSection(currentPeriod, s));
	content.appendChild(renderTrendSection(s));
	content.appendChild(renderModelHourHeatmap(s));
	content.appendChild(renderToolsFiles(s));
	content.appendChild(renderSessionList(s));
}

function renderOverview(s) {
	const dayMap = {};
	(s.days || []).forEach((d) => (dayMap[d.day] = d.tokens));

	const last21 = (s.days || []).slice(-21);
	const dayLabels = last21.map((d) => d.day.slice(5));
	const dayVals = last21.map((d) => ({ value: d.tokens }));
	const hourLabels = Array.from({ length: 24 }, (_, i) => String(i));
	const hourVals = (s.hour_counts || []).map((v) => ({ value: v }));

	const el = document.createElement("div");
	const costCards = showCostStats()
		? `
    <div class="stat-cards">
      <div class="scard big"><div class="scard-num">${fmtCost(s.total_cost)}</div><div class="scard-lbl">стоимость всего</div></div>
      <div class="scard today"><div class="scard-num">${fmtCost(s.today_cost)}</div><div class="scard-lbl">стоимость сегодня</div></div>
    </div>
  `
		: "";
	setHTML(
		el,
		`
    ${costCards}
    <div class="stat-cards">
      <div class="scard big"><div class="scard-num">${fmtNum(s.tokens.total)}</div><div class="scard-lbl">токенов всего</div></div>
      <div class="scard"><div class="scard-num">${fmtNum(s.messages)}</div><div class="scard-lbl">сообщений</div></div>
      <div class="scard"><div class="scard-num">${fmtNum(s.turns)}</div><div class="scard-lbl">ходов агента</div></div>
      <div class="scard"><div class="scard-num">${fmtNum(s.sessions)}</div><div class="scard-lbl">сессий</div></div>
    </div>

    <div class="stat-cards">
      <div class="scard today"><div class="scard-num">${fmtNum(s.today_tokens)}</div><div class="scard-lbl">токенов сегодня</div></div>
      <div class="scard today"><div class="scard-num">${fmtNum(s.today_messages)}</div><div class="scard-lbl">сообщений сегодня</div></div>
      <div class="scard today"><div class="scard-num">${fmtNum(s.today_turns)}</div><div class="scard-lbl">ходов сегодня</div></div>
      <div class="scard today"><div class="scard-num">${fmtNum(s.today_sessions)}</div><div class="scard-lbl">сессий сегодня</div></div>
    </div>

    <div class="stat-cards facts">
      <div class="scard fact"><div class="fact-lbl">🚶 Ses</div><div class="fact-val">${fmtTps(s.speed_ses)}</div></div>
      <div class="scard fact"><div class="fact-lbl">🚶 Max</div><div class="fact-val">${fmtTps(s.speed_max)}</div></div>
      <div class="scard fact"><div class="fact-lbl">🔥 Серия дней</div><div class="fact-val">${s.streak}</div></div>
      <div class="scard fact"><div class="fact-lbl">Любимая модель</div><div class="fact-val small">${esc(s.favorite_model || "—")}</div></div>
      <div class="scard fact"><div class="fact-lbl">Любимый проект</div><div class="fact-val small">${esc(baseName(s.favorite_project || "—"))}</div></div>
      <div class="scard fact"><div class="fact-lbl">Пик по часам</div><div class="fact-val">${s.favorite_hour != null ? s.favorite_hour + ":00" : "—"}</div></div>
      <div class="scard fact"><div class="fact-lbl">Первая сессия</div><div class="fact-val small">${fmtDate(s.first_activity)}</div></div>
      <div class="scard fact"><div class="fact-lbl">Последняя</div><div class="fact-val small">${fmtDate(s.last_activity)}</div></div>
    </div>

    <section class="card pad full">
      <h3 class="card-h">Активность по дням (${WEEKS} недель)</h3>
      ${heatmap(dayMap, (s.days || []).slice(-1)[0]?.day)}
      <div class="hm-legend"><span>меньше</span><span class="hm-cell hm-l1"></span><span class="hm-cell hm-l2"></span><span class="hm-cell hm-l3"></span><span class="hm-cell hm-l4"></span><span>больше</span></div>
    </section>

    <div class="grid2">
      <section class="card pad">
        <h3 class="card-h">Токены по дням (21 дн.)</h3>
        ${vbars(dayVals, dayLabels, { height: 130 })}
      </section>
      <section class="card pad">
        <h3 class="card-h">Активность по часам</h3>
        ${vbars(hourVals, hourLabels, { height: 130 })}
      </section>
    </div>
  `,
	);
	return el;
}

function renderModelSection(period, s) {
	const wrap = document.createElement("section");
	wrap.className = "card pad col";
	wrap.id = "stats-models";
	const summaries = s.model_summaries || [];

	const title = document.createElement("h3");
	title.className = "card-h";
	title.textContent =
		period === "weekday"
			? "Модели по дням недели"
			: period === "month"
				? "Модели по месяцам"
				: "Модели";
	wrap.appendChild(title);

	const items = summaries.slice(0, 8).map((m, i) => ({
		label: m.model,
		value: m.tokens,
		color: PALETTE[i % PALETTE.length],
	}));
	const donutDiv = document.createElement("div");
	donutDiv.className = "donut-wrap";
	setHTML(donutDiv, donut(items, 170, 28) + legendHtml(items));
	wrap.appendChild(donutDiv);

	const topCharts = document.createElement("div");
	topCharts.className = "grid3";
	setHTML(
		topCharts,
		`
    <section class="card pad"><h3 class="card-h">Топ моделей по сообщениям</h3><div class="bars">${hbars(summaries.slice(0, 10).map((m, i) => ({ label: m.model, value: m.messages, color: PALETTE[i % PALETTE.length] })))}</div></section>
    <section class="card pad"><h3 class="card-h">Топ моделей по ходам</h3><div class="bars">${hbars(summaries.slice(0, 10).map((m, i) => ({ label: m.model, value: m.turns, color: PALETTE[i % PALETTE.length] })))}</div></section>
    <section class="card pad"><h3 class="card-h">Топ моделей по токенам</h3><div class="bars">${hbars(summaries.slice(0, 10).map((m, i) => ({ label: m.model, value: m.tokens, color: PALETTE[i % PALETTE.length] })))}</div></section>
  `,
	);
	wrap.appendChild(topCharts);

	if (period === "all") {
		appendHTML(wrap, renderModelAllTable(summaries));
	} else {
		wrap.appendChild(
			renderModelPeriodTables(
				period === "weekday" ? s.model_by_weekday : s.model_by_month,
				summaries,
			),
		);
	}
	return wrap;
}

function renderModelAllTable(summaries) {
	const showCost = showCostStats();
	const rows = summaries
		.map(
			(m) => `<tr>
        <td class="m-name">${esc(m.model)}</td>
        <td class="num">${m.sessions}</td>
        <td class="num">${fmtNum(m.messages)}</td>
        <td class="num">${fmtNum(m.turns)}</td>
        <td class="num">${fmtNum(m.tokens)}</td>
        ${showCost ? `<td class="num">${fmtCost(m.cost + m.calculated_cost)}</td>` : ""}
        <td class="num">${fmtNum(m.input)}</td>
        <td class="num">${fmtNum(m.output)}</td>
        <td class="num">${fmtNum(m.cache_read + m.cache_write)}</td>
        <td class="num">${fmtNum(m.avg_turn_tokens)}</td>
        <td class="num">${fmtNum(m.avg_session_tokens)}</td>
        <td class="num">${fmtTps(m.ses_tps)}</td>
        <td class="num">${fmtTps(m.max_tps)}</td>
        <td class="num">${esc(m.favorite_day_of_week || "—")}</td>
        <td class="num">${m.favorite_hour != null ? m.favorite_hour + ":00" : "—"}</td>
        <td class="num">${fmtDate(m.first_used)}</td>
        <td class="num">${fmtDate(m.last_used)}</td>
      </tr>`,
		)
		.join("");
	const th = showCost ? "<th>Стоимость</th>" : "";
	const colspan = showCost ? 17 : 16;
	return `<table class="mtable mperiod-table">
    <thead><tr><th>Модель</th><th>Сессий</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th>${th}<th>In</th><th>Out</th><th>Cache</th><th>ср./ход</th><th>ср./сесс.</th><th>Ses</th><th>Max</th><th>День</th><th>Час</th><th>Первый</th><th>Последний</th></tr></thead>
    <tbody>${rows || `<tr><td colspan="${colspan}">—</td></tr>`}</tbody>
  </table>`;
}

function periodBarHtml(rows, palette) {
	if (!rows.length) return "";
	const total = Math.max(
		1,
		rows.reduce((a, r) => a + (r.tokens || 0), 0),
	);
	return `<div class="mperiod-bar">${rows
		.map(
			(r, i) =>
				`<span class="mperiod-seg" style="width:${Math.max(1, Math.round(((r.tokens || 0) / total) * 100))}%;background:${palette[i % palette.length]}"></span>`,
		)
		.join("")}</div>`;
}

function renderModelPeriodTables(map, summaries) {
	const showCost = showCostStats();
	const costTh = showCost ? "<th>Стоимость</th>" : "";
	const colspan = showCost ? 9 : 8;
	const wrap = document.createElement("div");
	const palette = PALETTE;
	for (const m of summaries.slice(0, 16)) {
		const rows = (map[m.model] || []).map(
			(p) => `<tr>
        <td>${esc(p.period)}</td>
        <td class="num">${p.sessions}</td>
        <td class="num">${fmtNum(p.messages)}</td>
        <td class="num">${fmtNum(p.turns)}</td>
        <td class="num">${fmtNum(p.tokens)}</td>
        ${showCost ? `<td class="num">${fmtCost(p.cost + p.calculated_cost)}</td>` : ""}
        <td class="num">${fmtNum(p.input)}</td>
        <td class="num">${fmtNum(p.output)}</td>
        <td class="num">${fmtNum(p.cache_read + p.cache_write)}</td>
      </tr>`,
		);
		const group = document.createElement("div");
		group.className = "model-group";
		setHTML(
			group,
			`
        <div class="model-group-h">${esc(m.model)}<span class="meta">${fmtNum(m.tokens)} токенов</span></div>
        ${periodBarHtml(map[m.model] || [], palette)}
        <table class="mtable mperiod-table">
          <thead><tr><th>Период</th><th>Сессий</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th>${costTh}<th>In</th><th>Out</th><th>Cache</th></tr></thead>
          <tbody>${rows.join("") || `<tr><td colspan="${colspan}">—</td></tr>`}</tbody>
        </table>`,
		);
		wrap.appendChild(group);
	}
	return wrap;
}

function renderTrendSection(s) {
	const wrap = document.createElement("section");
	wrap.className = "card pad";
	setHTML(
		wrap,
		'<h3 class="card-h">Токены по моделям за 21 день</h3>' +
			trendChart(s.model_trend || []),
	);
	return wrap;
}

function trendChart(points) {
	if (!points.length) return "<p>—</p>";
	const models = points[0].model_tokens.map(([name]) => name);
	const h = 150,
		w = 600,
		pad = { t: 10, r: 10, b: 30, l: 50 };
	const chartW = w - pad.l - pad.r,
		chartH = h - pad.t - pad.b;
	const max = Math.max(
		1,
		...points.flatMap((p) => p.model_tokens.map(([, v]) => v)),
	);
	const x = (i) => pad.l + (i / (points.length - 1)) * chartW;
	const y = (v) => pad.t + chartH - (v / max) * chartH;
	const paths = models
		.map((_m, mi) => {
			const color = PALETTE[mi % PALETTE.length];
			const d = points
				.map((p, i) => {
					const val = p.model_tokens[mi]?.[1] || 0;
					return `${i === 0 ? "M" : "L"} ${x(i).toFixed(1)} ${y(val).toFixed(1)}`;
				})
				.join(" ");
			return `<path class="trend-line" d="${d}" stroke="${color}" />`;
		})
		.join("");
	const xAxis = points
		.map(
			(p, i) =>
				`<text x="${x(i)}" y="${h - 8}" text-anchor="middle" font-size="10" fill="currentColor">${i % 3 === 0 ? esc(p.day.slice(5)) : ""}</text>`,
		)
		.join("");
	const yAxis = [0, 0.5, 1]
		.map(
			(pct) =>
				`<text x="${pad.l - 6}" y="${pad.t + chartH * (1 - pct) + 4}" text-anchor="end" font-size="10" fill="currentColor">${fmtNum(max * pct)}</text>`,
		)
		.join("");
	return `<div class="trend-chart"><svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">${yAxis}${paths}${xAxis}</svg></div>`;
}

function renderModelHourHeatmap(s) {
	const wrap = document.createElement("section");
	wrap.className = "card pad";
	const summaries = (s.model_summaries || []).slice(0, 12);
	if (!summaries.length) {
		setHTML(
			wrap,
			'<h3 class="card-h">Активность моделей по часам</h3><p>—</p>',
		);
		return wrap;
	}
	const max = Math.max(
		1,
		...summaries.map((m) =>
			(s.model_hour_matrix[m.model] || []).reduce((a, c) => a + c.tokens, 0),
		),
	);
	let grid = "";
	for (let h = 0; h < 24; h++) {
		grid += `<div class="hm-label" style="grid-column: ${h + 2}; grid-row: 1;">${h}</div>`;
	}
	summaries.forEach((m, ri) => {
		const cells = s.model_hour_matrix[m.model] || [];
		grid += `<div class="hm-label" style="grid-column: 1; grid-row: ${ri + 2};">${esc(m.model)}</div>`;
		for (let h = 0; h < 24; h++) {
			const t = cells[h]?.tokens || 0;
			const lvl = t === 0 ? 0 : Math.min(4, Math.ceil((t / max) * 4));
			grid += `<div class="hm-cell hm-l${lvl}" style="grid-column: ${h + 2}; grid-row: ${ri + 2};" title="${esc(m.model)} ${h}:00 — ${fmtNum(t)}"></div>`;
		}
	});
	setHTML(
		wrap,
		`<h3 class="card-h">Активность моделей по часам</h3>
    <div class="model-heatmap" style="grid-template-rows: auto repeat(${summaries.length}, 14px)">${grid}</div>
    <div class="hm-legend"><span>меньше</span><span class="hm-cell hm-l1"></span><span class="hm-cell hm-l2"></span><span class="hm-cell hm-l3"></span><span class="hm-cell hm-l4"></span><span>больше</span></div>`,
	);
	return wrap;
}

function renderToolsFiles(s) {
	const toolItems = (s.tools || []).map(([k, v]) => ({ label: k, value: v }));
	const progItems = (s.top_programs || []).map(([k, v]) => ({
		label: k,
		value: v,
	}));
	const fileItems = (s.top_files || []).map(([k, v]) => ({
		label: baseName(k),
		value: v,
		full: k,
	}));
	const wrap = document.createElement("div");
	wrap.className = "grid3";
	setHTML(
		wrap,
		`
    <section class="card pad"><h3 class="card-h">Инструменты</h3><div class="bars">${hbars(toolItems)}</div></section>
    <section class="card pad"><h3 class="card-h">Топ bash-программы</h3><div class="bars">${hbars(progItems)}</div></section>
    <section class="card pad"><h3 class="card-h">Топ файлы</h3><div class="bars small">${hbars(fileItems)}</div></section>
  `,
	);
	return wrap;
}

function renderSessionList(s) {
	const showCost = showCostStats();
	const costTh = showCost ? "<th>Стоимость</th>" : "";
	const colspan = showCost ? 9 : 8;
	const archiveRows = (s.session_list || [])
		.slice()
		.sort((a, b) => (b.tokens || 0) - (a.tokens || 0))
		.slice(0, 50)
		.map(
			(r) => `<tr>
      <td class="a-name">${esc(r.name || baseName(r.file))}<div class="meta">${esc(r.cwd)}</div></td>
      <td class="a-model">${esc(r.model || "—")}</td>
      <td class="num">${fmtNum(r.messages)}</td>
      <td class="num">${fmtNum(r.turns)}</td>
      <td class="num">${fmtNum(r.tokens)}</td>
      ${showCost ? `<td class="num">${fmtCost(r.cost + r.calculated_cost)}</td>` : ""}
      <td class="num">${fmtTps(r.ses_tps)}</td>
      <td class="num">${fmtTps(r.max_tps)}</td>
      <td class="num">${fmtDate(r.started)}</td>
    </tr>`,
		)
		.join("");
	const wrap = document.createElement("section");
	wrap.className = "card pad";
	setHTML(
		wrap,
		`<h3 class="card-h">Топ сессий (по токенам)</h3>
    <table class="mtable">
      <thead><tr><th>Сессия</th><th>Модель</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th>${costTh}<th>Ses</th><th>Max</th><th>Начата</th></tr></thead>
      <tbody>${archiveRows || `<tr><td colspan="${colspan}">—</td></tr>`}</tbody>
    </table>`,
	);
	return wrap;
}

function bindPeriodButtons() {
	// refresh-кнопка тоже имеет класс period-btn, но без data-period —
	// исключаем её через :not(.refresh-btn), иначе клик по «Обновить»
	// выставлял currentPeriod = undefined и крал класс active у настоящих кнопок.
	document.querySelectorAll(".period-btn:not(.refresh-btn)").forEach((btn) => {
		btn.onclick = () => {
			const period = btn.dataset.period;
			if (!period) return;
			document
				.querySelectorAll(".period-btn:not(.refresh-btn)")
				.forEach((b) => b.classList.toggle("active", b === btn));
			currentPeriod = period;
			if (lastStatsData) {
				renderStats(lastStatsData);
				// Период меняет только секцию «Модели» (группировка по дням недели /
				// месяцам). Раньше она ниже экрана — пользователь не видел смены и
				// думал «ничего не меняется». Скроллим к ней и подсвечиваем.
				if (period !== "all") {
					const models = document.getElementById("stats-models");
					if (models) {
						models.scrollIntoView({ behavior: "smooth", block: "start" });
						models.classList.remove("flash-highlight");
						// Перезапуск анимации, если класс уже был.
						void models.offsetWidth;
						models.classList.add("flash-highlight");
					}
				}
			}
		};
	});
}
bindPeriodButtons();

async function loadStats(force = false) {
	const loading = document.getElementById("stats-loading");
	const body = document.getElementById("stats-body");
	loading.hidden = false;
	loading.textContent = force
		? "Пересобираю статистику…"
		: "Собираю статистику по сессиям…";
	body.hidden = true;

	let settings = { show_cost: false, currency_symbol: "$" };
	try {
		if (window.__TAURI__?.core?.invoke) {
			settings = await window.__TAURI__.core.invoke("get_settings");
		}
	} catch (e) {
		console.error("get_settings failed", e);
	}
	window.costSettings = settings;

	try {
		// Единая точка загрузки хаб-конфига (shared.js) — раньше stats.js
		// отдельно дёргал get_hub_port/get_hub_token.
		await initHub();
		const token = hubToken();
		const headers = token ? { Authorization: `Bearer ${token}` } : {};
		// force=1 обходит кеш (TTL + подпись каталога).
		const url =
			`http://127.0.0.1:${hubPort()}/stats` + (force ? "?force=1" : "");
		const r = await fetch(url, { headers });
		if (!r.ok) throw new Error("HTTP " + r.status);
		const data = await r.json();
		renderStats(data.stats);
		loading.hidden = true;
		body.hidden = false;
	} catch (e) {
		loading.textContent =
			"Не удалось получить статистику: " +
			(e && e.message ? e.message : "хаб недоступен");
	}
}
window.loadStats = loadStats;

// Кнопка «Обновить» — принудительный пересчёт статистики мимо кеша.
(() => {
	const btn = document.getElementById("stats-refresh");
	if (btn) btn.addEventListener("click", () => loadStats(true));
})();

// --- Экспорт статистики (CSV моделей / JSON целиком) ---
function download(filename, text, mime) {
	const blob = new Blob([text], { type: mime });
	const url = URL.createObjectURL(blob);
	const a = document.createElement("a");
	a.href = url;
	a.download = filename;
	a.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function exportCsv() {
	if (!lastStatsData) return;
	const rows = lastStatsData.models || [];
	if (!rows.length) return;
	const cols = [
		"model",
		"sessions",
		"messages",
		"tokens",
		"cache_read",
		"input",
		"ses_tps",
		"max_tps",
		"cost",
		"calculated_cost",
	];
	const head = cols.join(",");
	const lines = rows.map((r) =>
		cols
			.map((c) => {
				const v = r[c];
				if (v == null) return "";
				const s = String(v);
				// экранирование CSV: кавычки и запятые.
				return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
			})
			.join(","),
	);
	download("pi-tray-models.csv", [head, ...lines].join("\n"), "text/csv");
}

function exportJson() {
	if (!lastStatsData) return;
	download(
		"pi-tray-stats.json",
		JSON.stringify(lastStatsData, null, 2),
		"application/json",
	);
}

(() => {
	const csv = document.getElementById("stats-export-csv");
	const json = document.getElementById("stats-export-json");
	csv?.addEventListener("click", exportCsv);
	json?.addEventListener("click", exportJson);
})();
