import type {
	ExtensionAPI,
	ExtensionContext,
	ExtensionEvent,
} from "@earendil-works/pi-coding-agent";
import { readFileSync } from "node:fs";
import { request as httpRequest } from "node:http";

const DEFAULT_PORT = 48217;
const NEEDS_YOU = new Set(["questionnaire", "ask_user"]);

type Evt = { type: string; toolName?: string; isError?: boolean };
export function describeStatus(e: Evt): { status: string; detail?: string } {
	switch (e.type) {
		case "agent_start":
			return { status: "working" };
		case "agent_end":
			return { status: "idle" };
		case "tool_call": {
			if (e.toolName && NEEDS_YOU.has(e.toolName))
				return { status: "needs-you", detail: e.toolName };
			return { status: "working", detail: e.toolName };
		}
		case "tool_result":
			return e.isError ? { status: "error" } : { status: "working" };
		case "session_compact":
			return { status: "working", detail: "компактизация" };
		default:
			return { status: "working" };
	}
}

/** Порт локального хаба. Тот же источник, что у хаба и webview (PI_TRAY_PORT),
 *  иначе 48217. Экспортирован для тестов. */
export function port(): number {
	return Number(process.env.PI_TRAY_PORT) || DEFAULT_PORT;
}

/** Путь к файлу общего секрета хаба (~/.pi/agent/tray-token). Хаб пишет его
 *  при старте, расширение читает и прикладывает к запросам в заголовке
 *  `Authorization: Bearer`. Без токена хаб вернёт 401. */
function tokenFile(): string | undefined {
	const home = process.env.USERPROFILE || process.env.HOME;
	return home ? `${home}/.pi/agent/tray-token` : undefined;
}

/** Кэш токена; перечитываем файл, если хаб ответил 401 (токен сменился
 *  перезапуском приложения) ИЛИ при потере связи (см. catch в post()). */
let cachedToken: string | null = null;
let tokenLoaded = false;
function loadToken(): string | null {
	const p = tokenFile();
	if (!p) return null;
	try {
		const t = readFileSync(p, "utf8").trim();
		cachedToken = t || null;
		tokenLoaded = true;
	} catch {
		cachedToken = null;
	}
	return cachedToken;
}

/** Таймаут одного запроса к хабу. Если хаб принял TCP, но не отвечает
 *  (повис/чёрная дыра), fetch рвётся по таймауту, а не висит вечно —
 *  иначе heartbeat каждые 3с плодил бы висящие fetch'и и утечку сокетов. */
const POST_TIMEOUT_MS = 5000;

export function post(body: unknown): Promise<boolean> {
	if (!tokenLoaded) loadToken();
	const headers: Record<string, string> = {
		"content-type": "application/json",
	};
	if (cachedToken) headers.authorization = `Bearer ${cachedToken}`;
	const ctrl = new AbortController();
	const timer = setTimeout(() => ctrl.abort(), POST_TIMEOUT_MS);
	return fetch(`http://127.0.0.1:${port()}/report`, {
		method: "POST",
		headers,
		body: JSON.stringify(body),
		signal: ctrl.signal,
	})
		.then((r) => {
			if (r.status === 401) {
				// Токен сменился (перезапуск приложения) — перечитываем и
				// заставляем следующий запрос пере-регистрироваться.
				tokenLoaded = false;
				return false;
			}
			return r.ok;
		})
		.catch(() => {
			// Потеря связи — тоже инвалидируем кеш токена: AGENTS.md обещает
			// re-read и при connection loss, а не только при 401. Раньше catch
			// лишь сбрасывал registered, оставляя устаревший токен в кеше.
			tokenLoaded = false;
			return false;
		})
		.finally(() => clearTimeout(timer));
}

/** Синхронная отправка тела в хаб без ожидания ответа. Только для путей
 *  выхода из процесса (SIGINT/SIGTERM/exit): там event loop может не дожить
 *  до ответа fetch, а req.end() проталкивает байты в буфер сокета ядра
 *  синхронно — ядро доставит POST даже после завершения процесса. */
export function postSync(body: unknown): void {
	if (!tokenLoaded) loadToken();
	const headers: Record<string, string> = {
		"content-type": "application/json",
	};
	if (cachedToken) headers.authorization = `Bearer ${cachedToken}`;
	try {
		const req = httpRequest({
			hostname: "127.0.0.1",
			port: port(),
			path: "/report",
			method: "POST",
			headers,
		});
		req.on("error", () => {});
		req.end(JSON.stringify(body));
	} catch {
		// best-effort: ответ нам не нужен, ошибку сети при выходе игнорируем
	}
}

/** Сброс кеша токена — только для тестов: позволяет изолировать тесты, чтобы
 *  cachedToken/tokenLoaded не утекали между ними. */
export function __resetTokenCache() {
	cachedToken = null;
	tokenLoaded = false;
}

function isTopLevel(ctx: ExtensionContext): boolean {
	const sf = ctx.sessionManager.getSessionFile();
	const mode = ctx.mode;
	return !!sf && (mode === "tui" || mode === "rpc");
}

export default function (pi: ExtensionAPI) {
	let heartbeat: NodeJS.Timeout | undefined;
	// Защита от перекрытия: если предыдущий heartbeat ещё висит (хаб не
	// отвечает), следующий tick пропускаем — не плодим параллельные fetch'и.
	let heartbeatInFlight = false;
	let sessionFile = "";
	// Зарегистрирована ли сессия в хабе. Если register или heartbeat
	// провалились (хаб был недоступен на старте / перезапустился) — повторяем
	// register, чтобы хаб увидел сессию после восстановления связи.
	let registered = false;
	let ctxFields: { cwd: string; model: string | null } = {
		cwd: "",
		model: null,
	};

	function buildRegister() {
		// session_name/thinking_level намеренно не шлём: serde на хабе
		// десериализует отсутствующие Option-поля как None (поведение по умолчанию).
		return {
			type: "register" as const,
			session_file: sessionFile,
			pid: process.pid,
			cwd: ctxFields.cwd,
			model: ctxFields.model,
		};
	}

	// Best-effort unregister при выходе процесса. session_shutdown успевает
	// отправить unregister штатно, но при SIGINT/SIGTERM/краше он не стреляет —
	// тогда хаб держал stale-сессию до 10с таймаута. Раньше здесь звался async
	// post() (fetch), который за 400мс до process.exit почти никогда не успевал
	// уйти в сеть. Теперь отправляем синхронно через node:http: req.end()
	// проталкивает байты в буфер сокета ядра сразу, и ядро доставит их даже
	// после завершения процесса (ответ не ждём).
	function unregisterBestEffort() {
		if (heartbeat) {
			clearInterval(heartbeat);
			heartbeat = undefined;
		}
		if (!sessionFile) return;
		postSync({ type: "unregister", session_file: sessionFile });
		registered = false;
	}

	pi.on("session_start", async (_e, ctx) => {
		if (!isTopLevel(ctx)) return;
		sessionFile = ctx.sessionManager.getSessionFile() || "";
		const m = ctx.model;
		ctxFields = {
			cwd: ctx.cwd,
			model: m ? `${m.provider}/${m.id}` : null,
		};
		registered = await post(buildRegister());
		if (!heartbeat)
			heartbeat = setInterval(async () => {
				if (!sessionFile) return;
				// Не плодим перекрытия: если прошлый heartbeat ещё не завершился
				// (хаб повис), этот tick пропускаем.
				if (heartbeatInFlight) return;
				heartbeatInFlight = true;
				try {
					if (!registered) {
						// Хаб был недоступен на старте (или перезапустился) —
						// пере-регистрируем сессию.
						registered = await post(buildRegister());
					} else {
						const ok = await post({
							type: "heartbeat",
							session_file: sessionFile,
						});
						if (!ok) registered = false;
					}
				} finally {
					heartbeatInFlight = false;
				}
			}, 3000);
	});

	pi.on("session_shutdown", async () => {
		if (heartbeat) {
			clearInterval(heartbeat);
			heartbeat = undefined;
		}
		if (sessionFile) {
			await post({ type: "unregister", session_file: sessionFile });
		}
		registered = false;
	});

	// Очистка при принудительном выходе процесса (Ctrl+C, kill, краш).
	// Второй Ctrl+C — немедленный принудительный выход (поведение Node по
	// умолчанию, которое наш listener иначе подменяет): первый SIGINT начинает
	// грациозное завершение, второй не ждёт 400мс таймера.
	let exiting = false;
	for (const sig of ["SIGINT", "SIGTERM"] as const) {
		process.on(sig, () => {
			if (exiting) {
				process.exit(130);
			}
			exiting = true;
			unregisterBestEffort();
			const t = setTimeout(() => process.exit(0), 400);
			t.unref?.();
		});
	}
	process.on("exit", () => {
		if (heartbeat) {
			clearInterval(heartbeat);
			heartbeat = undefined;
		}
		// Последняя попытка: 'exit' синхронно, но postSync успевает записать
		// байты в сокет до того, как процесс реально умрёт.
		if (sessionFile && !exiting)
			postSync({ type: "unregister", session_file: sessionFile });
	});

	for (const ev of [
		"agent_start",
		"agent_end",
		"tool_call",
		"tool_result",
		"session_compact",
		"turn_start",
		"model_select",
	] as const) {
		pi.on(ev, async (event: ExtensionEvent, _ctx: ExtensionContext) => {
			if (!sessionFile) return;
			const d = describeStatus({
				type: ev,
				toolName: event?.toolName,
				isError: event?.isError,
			});
			const usage = event?.message?.usage;
			const ok = await post({
				type: "event",
				session_file: sessionFile,
				status: d.status,
				detail: d.detail,
				model: event?.model
					? `${event.model.provider}/${event.model.id}`
					: null,
				thinking_level: null,
				context_pct: null,
				cost: usage?.cost?.total ?? null,
				tokens_in: usage?.input ?? null,
				tokens_out: usage?.output ?? null,
				message_count: null,
				turn_index: event?.turnIndex ?? null,
			});
			if (!ok) registered = false;
		});
	}
}
