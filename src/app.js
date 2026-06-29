const rows = document.getElementById("rows");
const agg = document.getElementById("agg");
const search = document.getElementById("search");
let sessions = [];

// Статусы приходят с бэкенда как wire-формат (working/idle/needs-you/error/done);
// для отображения переводим их в русские метки, класс точки оставляем по исходному статусу.
const STATUS_RU = {
	working: "работает",
	idle: "ожидание",
	"needs-you": "нужен ответ",
	error: "ошибка",
	done: "готово",
};

function render() {
	const q = search.value.toLowerCase();
	const order = { "needs-you": 0, error: 1, working: 2, idle: 3 };
	const list = sessions
		.filter(
			(s) =>
				!q ||
				(s.session_name || s.session_file).toLowerCase().includes(q) ||
				s.cwd.toLowerCase().includes(q),
		)
		.sort((a, b) => (order[a.status] ?? 9) - (order[b.status] ?? 9));
	rows.innerHTML =
		list
			.map((s) => {
				const name = s.session_name || s.session_file.split(/[\\/]/).pop();
				const model = s.model ? s.model.split("/").pop() : "—";
				return `<tr>
      <td><span class="dot ${esc(s.status)}"></span></td>
      <td>${esc(name)} <div class="meta">${esc(s.session_file)}</div></td>
      <td>${esc(short(s.cwd))}</td>
      <td>${esc(STATUS_RU[s.status] || s.status)}</td>
      <td>${esc(model)}</td>
      <td>${esc(s.detail || "")}</td>
      <td>${s.context_pct == null ? "—" : s.context_pct.toFixed(0)}</td>
      <td>${s.cost == null ? "—" : "$" + s.cost.toFixed(3)}</td>
      <td>${s.pid}</td></tr>`;
			})
			.join("") || '<tr><td colspan="9">Нет активных сессий</td></tr>';
	agg.textContent = `Сессий: ${sessions.length}`;
}
function esc(s) {
	return String(s).replace(
		/[&<>]/g,
		(c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c],
	);
}
function short(p) {
	return p.length > 28 ? "…" + p.slice(-27) : p;
}

async function load() {
	try {
		const r = await fetch("http://127.0.0.1:48217/state");
		const data = await r.json();
		sessions = data.sessions || [];
		render();
	} catch {}
}
search.addEventListener("input", render);

function ws() {
	const sock = new WebSocket("ws://127.0.0.1:48217/stream");
	sock.onmessage = (e) => {
		try {
			sessions = JSON.parse(e.data);
			render();
		} catch {}
	};
	sock.onclose = () => setTimeout(ws, 2000);
}
load();
ws();
