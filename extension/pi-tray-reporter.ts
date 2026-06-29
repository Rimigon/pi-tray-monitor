import type {
	ExtensionAPI,
	ExtensionContext,
} from "@earendil-works/pi-coding-agent";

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

function port(): number {
	return Number(process.env.PI_TRAY_PORT) || DEFAULT_PORT;
}

function post(body: unknown) {
	fetch(`http://127.0.0.1:${port()}/report`, {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify(body),
	}).catch(() => {
		/* хаб недоступен — молча */
	});
}

function isTopLevel(ctx: ExtensionContext): boolean {
	const sf = ctx.sessionManager.getSessionFile();
	const mode = ctx.mode;
	return !!sf && (mode === "tui" || mode === "rpc");
}

export default function (pi: ExtensionAPI) {
	let heartbeat: NodeJS.Timeout | undefined;
	let sessionFile = "";

	pi.on("session_start", async (_e, ctx) => {
		if (!isTopLevel(ctx)) return;
		sessionFile = ctx.sessionManager.getSessionFile() || "";
		const m = ctx.model;
		post({
			type: "register",
			session_file: sessionFile,
			pid: process.pid,
			cwd: ctx.cwd,
			session_name: undefined,
			model: m ? `${m.provider}/${m.id}` : null,
			thinking_level: undefined,
		});
		if (!heartbeat)
			heartbeat = setInterval(
				() => post({ type: "heartbeat", session_file: sessionFile }),
				3000,
			);
	});

	pi.on("session_shutdown", async () => {
		if (heartbeat) {
			clearInterval(heartbeat);
			heartbeat = undefined;
		}
		if (sessionFile) post({ type: "unregister", session_file: sessionFile });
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
		pi.on(ev, async (event: any, ctx) => {
			if (!sessionFile) return;
			const d = describeStatus({
				type: ev,
				toolName: event?.toolName,
				isError: event?.isError,
			});
			const usage = event?.message?.usage;
			post({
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
			// тост при готовности детектится в хабе по переходу working->idle; здесь ничего не шлём
		});
	}
}
