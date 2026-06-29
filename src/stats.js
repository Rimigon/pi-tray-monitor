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
function baseName(p) {
  return String(p || "").split(/[\\/]/).filter(Boolean).pop() || p || "—";
}

// SVG donut по долям. items: [{label, value}], size px.
function donut(items, size = 160, thickness = 26) {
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

// Горизонтальные бары. items: [{label, value}], max bar width.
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

// Вертикальные бары (для токенов по дням и по часам).
function vbars(values, labels, opts = {}) {
  const max = Math.max(1, ...values.map((x) => x.value || 0));
  const h = opts.height || 56;
  return `<div class="vbars">${values
    .map((v, i) => {
      const bh = Math.round(((v.value || 0) / max) * h);
      return `<div class="vbar" title="${esc(labels[i] || "")}: ${fmtNum(v.value)}">
        <div class="vbar-col" style="height:${Math.max(bh, 2)}px;background:${v.color || PALETTE[i % PALETTE.length]}"></div>
        <div class="vbar-x">${esc(labels[i] || "")}</div>
      </div>`;
    })
    .join("")}</div>`;
}

// Heatmap активности (последние ~12 недель). dayMap: {YYYY-MM-DD: tokens}.
function heatmap(dayMap, endDay) {
  const end = endDay ? new Date(endDay + "T00:00:00") : new Date();
  const weeks = 12;
  const cells = weeks * 7;
  // сдвигаемся на начало недели
  const startDow = end.getDay();
  const start = new Date(end.getTime());
  start.setDate(end.getDate() - (cells - 1 - (6 - startDow)));
  let html = `<div class="heatmap">`;
  const maxT = Math.max(1, ...Object.values(dayMap).map(Number));
  for (let i = 0; i < cells; i++) {
    const d = new Date(start.getTime() + i * 86400000);
    const key = d.toISOString().slice(0, 10);
    const t = Number(dayMap[key] || 0);
    const lvl = t === 0 ? 0 : Math.min(4, Math.ceil((t / maxT) * 4));
    html += `<div class="hm-cell hm-l${lvl}" title="${key}: ${fmtNum(t)} токенов"></div>`;
  }
  html += `</div>`;
  return html;
}

function renderStats(s) {
  const body = document.getElementById("stats-body");
  if (!s) return;

  const dayMap = {};
  (s.days || []).forEach((d) => (dayMap[d.day] = d.tokens));

  const modelItems = (s.models || [])
    .slice(0, 8)
    .map((m) => ({ label: m.model, value: m.tokens }));
  const toolItems = (s.tools || []).map(([k, v]) => ({ label: k, value: v }));
  const progItems = (s.top_programs || []).map(([k, v]) => ({ label: k, value: v }));
  const fileItems = (s.top_files || []).map(([k, v]) => ({ label: k, value: v }));

  const last14 = (s.days || []).slice(-14);
  const dayLabels = last14.map((d) => d.day.slice(5));
  const dayVals = last14.map((d) => ({ value: d.tokens }));
  const hourLabels = Array.from({ length: 24 }, (_, i) => String(i));
  const hourVals = (s.hour_counts || []).map((v) => ({ value: v }));

  const modelRows = (s.models || [])
    .map(
      (m) => `<tr>
      <td class="m-name">${esc(m.model)}</td>
      <td class="num">${m.sessions}</td>
      <td class="num">${fmtNum(m.messages)}</td>
      <td class="num">${fmtNum(m.tokens)}</td>
      <td class="num">${m.input > 0 ? Math.round((m.cache_read / (m.input + m.cache_read || 1)) * 100) + "%" : "—"}</td>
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
      <div class="scard fact"><div class="fact-lbl">🔥 Серия дней</div><div class="fact-val">${s.streak}</div></div>
      <div class="scard fact"><div class="fact-lbl">Любимая модель</div><div class="fact-val small">${esc(s.favorite_model || "—")}</div></div>
      <div class="scard fact"><div class="fact-lbl">Любимый проект</div><div class="fact-val small">${esc(baseName(s.favorite_project || "—"))}</div></div>
      <div class="scard fact"><div class="fact-lbl">Пик по часам</div><div class="fact-val">${s.favorite_hour != null ? s.favorite_hour + ":00" : "—"}</div></div>
      <div class="scard fact"><div class="fact-lbl">Первая сессия</div><div class="fact-val small">${fmtDate(s.first_activity)}</div></div>
      <div class="scard fact"><div class="fact-lbl">Последняя</div><div class="fact-val small">${fmtDate(s.last_activity)}</div></div>
    </div>

    <div class="grid2">
      <section class="card pad">
        <h3 class="card-h">Активность по дням (12 недель)</h3>
        ${heatmap(dayMap, (s.days || []).slice(-1)[0]?.day)}
        <div class="hm-legend"><span>меньше</span><span class="hm-cell hm-l1"></span><span class="hm-cell hm-l2"></span><span class="hm-cell hm-l3"></span><span class="hm-cell hm-l4"></span><span>больше</span></div>
      </section>
      <section class="card pad">
        <h3 class="card-h">Токены по дням (14 дн.)</h3>
        ${vbars(dayVals, dayLabels, { height: 56 })}
      </section>
    </div>

    <div class="grid2">
      <section class="card pad">
        <h3 class="card-h">Активность по часам</h3>
        ${vbars(hourVals, hourLabels, { height: 56 })}
      </section>
      <section class="card pad col">
        <h3 class="card-h">Токены по моделям</h3>
        <div class="donut-wrap">${donut(modelItems, 150, 24)}<div class="legend">${modelItems
          .map((m, i) => `<div class="legend-row"><span class="legend-dot" style="background:${PALETTE[i % PALETTE.length]}"></span>${esc(m.label)} <b>${fmtNum(m.value)}</b></div>`)
          .join("")}</div></div>
      </section>
    </div>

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
        <div class="bars small">${hbars(fileItems.map((f) => ({ label: baseName(f.label), value: f.value })))}</div>
        <div class="files-full">${fileItems.map((f) => `<div class="file-full" title="${esc(f.label)}">${esc(f.label)} <b>${fmtNum(f.value)}</b></div>`).join("")}</div>
      </section>
    </div>

    <section class="card pad">
      <h3 class="card-h">Модели</h3>
      <table class="mtable">
        <thead><tr><th>Модель</th><th>Сессий</th><th>Сообщений</th><th>Токенов</th><th>Cache ratio</th></tr></thead>
        <tbody>${modelRows || '<tr><td colspan="5">—</td></tr>'}</tbody>
      </table>
    </section>

    <section class="card pad">
      <h3 class="card-h">Топ сессий (по токенам)</h3>
      <table class="mtable">
        <thead><tr><th>Сессия</th><th>Модель</th><th>Сообщ.</th><th>Ходов</th><th>Токенов</th><th>Начата</th></tr></thead>
        <tbody>${archiveRows || '<tr><td colspan="6">—</td></tr>'}</tbody>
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
    if (!r.ok) throw new Error("bad");
    const data = await r.json();
    renderStats(data.stats);
    loading.hidden = true;
    body.hidden = false;
  } catch (e) {
    loading.textContent = "Не удалось получить статистику (хаб недоступен).";
  }
}
window.loadStats = loadStats;