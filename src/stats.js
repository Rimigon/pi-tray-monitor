// Статистика по session-файлам. Данные: GET /stats (сканер JSONL на стороне хаба).
// Метрики — токены/сообщения/ходы/инструменты (не деньги: подписки).

const PALETTE = ["#2563eb", "#64748b", "#ea580c", "#16a34a", "#dc2626", "#7c3aed", "#0891b2", "#ca8a04", "#db2777", "#0f766e", "#9333ea", "#65a30d"];

function fmtNum(n) {
  n = Number(n) || 0;
  if (n >= 1e9) return (n / 1e9).toFixed(2) + "B";
  if (n >= 1e6) return (n / 1e6).toFixed(1) + "M";
  if (n >= 1e3) return (n / 1e3).toFixed(1) + "k";
  return String(n);
}
function fmtDate(iso) {
  if (!iso) return "—";
  return iso.slice(0, 10);
}
function fmtTps(v) {
  const n = Number(v) || 0;
  if (n <= 0) return "—";
  if (n < 10) return n.toFixed(1) + "t/s";
  return Math.round(n) + "t/s";
}
function baseName(p) {
  return String(p || "").split(/[\\/]/).filter(Boolean).pop() || p || "—";
}

// SVG donut по долям.
function donut(items, size = 180, thickness = 30) {
  const total = items.reduce((s, x) => s + (x.value || 0), 0) || 1;
  const r = (size - thickness) / 2;
  const C = 2 * Math.PI * r;
  const cx = size / 2, cy = size / 2;
  let offset = 0;
  const segs = items
    .map((it, i) => {
      const frac = (it.value || 0) / total;
      const dash = (frac * C).toFixed(2);
      const seg = `<circle cx="${cx}" cy="${cy}" r="${r}" fill="none" stroke="${PALETTE[i % PALETTE.length]}" stroke-width="${thickness}" stroke-dasharray="${dash} ${C}" stroke-dashoffset="${(-offset).toFixed(2)}" transform="rotate(-90 ${cx} ${cy})" />`;
      offset += frac * C;
      return seg;
    })
    .join("");
  return `<svg class="donut" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">${segs}<text x="50%" y="48%" class="donut-num">${fmtNum(total)}</text><text x="50%" y="62%" class="donut-lbl">всего</text></svg>`;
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
    .map((_v, i) => `<div class="vbar-x">${i % showEvery === 0 ? esc(labels[i] || "") : ""}</div>`)
    .join("");
  return `<div class="vbars"><div class="vbars-plot" style="height:${h}px">${plot}</div><div class="vbars-x">${xaxis}</div></div>`;
}

// Heatmap по UTC, столбцы = недели (с воскресенья), строки = дни недели.
function heatmap(dayMap, endDay) {
  if (!endDay) endDay = new Date().toISOString().slice(0, 10);
  const end = new Date(endDay + "T00:00:00Z");
  const weeks = 16;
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
  const body = document.getElementById("stats-body");
  if (!s) return;

  const dayMap = {};
  (s.days || []).forEach((d) => (dayMap[d.day] = d.tokens));

  const modelItems = (s.models || []).slice(0, 8).map((m) => ({ label: m.model, value: m.tokens }));
  const toolItems = (s.tools || []).map(([k, v]) => ({ label: k, value: v }));
  const progItems = (s.top_programs || []).map(([k, v]) => ({ label: k, value: v }));
  const fileItems = (s.top_files || []).map(([k, v]) => ({ label: baseName(k), value: v, full: k }));

  const last21 = (s.days || []).slice(-21);
  const dayLabels = last21.map((d) => d.day.slice(5));
  const dayVals = last21.map((d) => ({ value: d.tokens }));
  const hourLabels = Array.from({ length: 24 }, (_, i) => String(i));
  const hourVals = (s.hour_counts || []).map((v) => ({ value: v }));

  const modelRows = (s.models || [])
    .map(
      (m) => `<tr>
        <td class="m-name">${esc(m.model)}</td>
        <td class="num">${m.sessions}</td>
        <td class="num">${fmtNum(m.messages)}</td>
        <td class="num">${fmtNum(m.tokens)}</td>
        <td class="num">${m.sessions > 0 ? fmtNum(Math.round(m.tokens / m.sessions)) : "—"}</td>
        <td class="num">${fmtTps(m.ses_tps)}</td>
        <td class="num">${fmtTps(m.max_tps)}</td>
      </tr>`,
    )
    .join("");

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
      <td class="num">${fmtTps(r.ses_tps)}</td>
      <td class="num">${fmtTps(r.max_tps)}</td>
      <td class="num">${fmtDate(r.started)}</td>
    </tr>`,
    )
    .join("");

  body.innerHTML = `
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
      <h3 class="card-h">Активность по дням (${16} недель)</h3>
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

    <section class="card pad col">
      <h3 class="card-h">Токены по моделям</h3>
      <div class="donut-wrap">${donut(modelItems, 170, 28)}<div class="legend">${modelItems
        .map((m, i) => `<div class="legend-row"><span class="legend-dot" style="background:${PALETTE[i % PALETTE.length]}"></span><span class="legend-lbl">${esc(m.label)}</span><b>${fmtNum(m.value)}</b></div>`)
        .join("")}</div></div>
    </section>

    <div class="grid3">
      <section class="card pad">
        <h3 class="card-h">Инструменты</h3>
        <div class="bars">${hbars(toolItems)}</div>
      </section>
      <section class="card pad">
        <h3 class="card-h">Топ bash-программы</h3>
        <div class="bars">${hbars(progItems)}</div>
      </section>
      <section class="card pad">
        <h3 class="card-h">Топ файлы</h3>
        <div class="bars small">${hbars(fileItems)}</div>
      </section>
    </div>

    <section class="card pad">
      <h3 class="card-h">Модели</h3>
      <table class="mtable">
        <thead><tr><th>Модель</th><th>Сессий</th><th>Сообщений</th><th>Токенов</th><th>ср./сесс.</th><th>Ses</th><th>Max</th></tr></thead>
        <tbody>${modelRows || '<tr><td colspan="7">—</td></tr>'}</tbody>
      </table>
    </section>

    <section class="card pad">
      <h3 class="card-h">Топ сессий (по токенам)</h3>
      <table class="mtable">
        <thead><tr><th>Сессия</th><th>Модель</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th><th>Ses</th><th>Max</th><th>Начата</th></tr></thead>
        <tbody>${archiveRows || '<tr><td colspan="8">—</td></tr>'}</tbody>
      </table>
    </section>
  `;
}

async function loadStats() {
  const body = document.getElementById("stats-body");
  const loading = document.getElementById("stats-loading");
  loading.hidden = false;
  loading.textContent = "Собираю статистику по сессиям…";
  body.hidden = true;
  try {
    const r = await fetch("http://127.0.0.1:48217/stats");
    if (!r.ok) throw new Error("HTTP " + r.status);
    const data = await r.json();
    renderStats(data.stats);
    loading.hidden = true;
    body.hidden = false;
  } catch (e) {
    loading.textContent = "Не удалось получить статистику: " + (e && e.message ? e.message : "хаб недоступен");
  }
}
window.loadStats = loadStats;