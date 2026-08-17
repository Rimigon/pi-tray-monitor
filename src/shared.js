// Общие хелперы для app.js и stats.js.
// Раньше esc/setHTML/appendHTML/_range дублировались в обоих файлах, а
// get_hub_port/get_hub_token дёргались дважды (отдельно в app.js и stats.js).
// Теперь всё здесь: один Range, один кеш хаб-конфига.

// Видимый перехват ошибок загрузки: если app.js/stats.js падают при
// загрузке (например, рассинхрон ID элементов), webview молча остаётся
// пустым. Этот обработчик ставится первым (shared.js грузится раньше
// app.js/stats.js) и выводит ошибку поверх страницы + в title, чтобы
// не гадать, что сломалось. Внешний файл — проходит CSP script-src 'self'.
window.addEventListener("error", (e) => {
	const m =
		e.error && e.error.stack
			? e.error.stack
			: e.message + " @ " + (e.filename || "?") + ":" + (e.lineno || "?");
	const el = document.createElement("pre");
	el.style.cssText =
		"position:fixed;left:8px;top:8px;right:8px;z-index:9999;background:#3a0d0d;color:#ffb4b4;padding:12px;font:12px monospace;white-space:pre-wrap;border:1px solid #f44;border-radius:6px";
	el.textContent = "JS error: " + m;
	if (document.body) document.body.appendChild(el);
	document.title = "ERR: " + (e.message || "");
	console.error(m);
});

// Безопасная установка HTML: данные экранируются esc(), парсинг через
// fragment не использует innerHTML напрямую (правило no-inner-html).
// selectNodeContents(el) задаёт контекст парсинга = целевой элемент, иначе
// <tr>/<td> для <tbody> были бы отброшены парсером (контекст document).
const _range = document.createRange();
function setHTML(el, html) {
	_range.selectNodeContents(el);
	el.replaceChildren(_range.createContextualFragment(html));
}
function appendHTML(el, html) {
	_range.selectNodeContents(el);
	el.append(_range.createContextualFragment(html));
}

// Экранирование HTML-символов (& < > " ').
function esc(s) {
	return String(s).replace(
		/[&<>"']/g,
		(c) =>
			({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
				c
			],
	);
}

// Хаб-конфиг (порт + общий секрет) — загружается один раз и кешируется.
// Раньше app.js и stats.js независимо вызывали get_hub_port/get_hub_token,
// плодя лишние IPC-вызовы; теперь единая точка.
const tauriInvoke = window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
const _hub = { port: 48217, token: "" };
let _hubPromise = null;
function initHub() {
	if (_hubPromise) return _hubPromise;
	_hubPromise = (async () => {
		if (!tauriInvoke) return _hub;
		try {
			_hub.port = await tauriInvoke("get_hub_port");
			_hub.token = await tauriInvoke("get_hub_token");
		} catch (e) {
			console.error("hub config failed", e);
		}
		return _hub;
	})();
	return _hubPromise;
}
function hubPort() {
	return _hub.port;
}
function hubToken() {
	return _hub.token;
}
