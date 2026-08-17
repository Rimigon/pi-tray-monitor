import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServer } from "node:http";

import reporter, { post, __resetTokenCache } from "../pi-tray-reporter.ts";
import { mockHub } from "./hub-mock.ts";

/** Создаёт временную «домашнюю» директорию с ~/.pi/agent/tray-token = token.
 *  post() читает токен из USERPROFILE || HOME, поэтому тесты выставляют
 *  process.env.USERPROFILE в этот каталог. */
function makeTempHome(token: string): string {
	const dir = mkdtempSync(join(tmpdir(), "pitray-ext-"));
	const agentDir = join(dir, ".pi", "agent");
	mkdirSync(agentDir, { recursive: true });
	writeFileSync(join(agentDir, "tray-token"), token);
	return dir;
}

/** Свободный порт в диапазоне эфемерных, чтобы тесты не конфликтовали.
 *  Раньше был (pid+Date.now())%16000 — мог коллизировать при параллельном
 *  запуске. Теперь занимаем реальный сокет и сразу освобождаем — ядро
 *  выдаёт гарантированно свободный порт. */
function freePort(): Promise<number> {
	return new Promise((resolve) => {
		const srv = createServer();
		srv.on("error", () => resolve(fallbackPort()));
		srv.listen(0, "127.0.0.1", () => {
			const addr = srv.address();
			const port =
				typeof addr === "object" && addr ? addr.port : fallbackPort();
			srv.close(() => resolve(port));
		});
	});
}
function fallbackPort(): number {
	return 49152 + ((process.pid + Date.now()) % 16000);
}

function withEnv(port: number, home: string) {
	process.env.PI_TRAY_PORT = String(port);
	process.env.USERPROFILE = home;
	delete process.env.HOME;
}

test("register → unregister отправляются с правильным Bearer-токеном", async () => {
	__resetTokenCache();
	const TOKEN = "register-token-abc";
	const home = makeTempHome(TOKEN);
	const port = await freePort();
	withEnv(port, home);
	const hub = await mockHub(port, TOKEN);
	try {
		const handlers: Record<string, (...args: any[]) => unknown> = {};
		const fakePi = {
			on: (ev: string, h: any) => {
				handlers[ev] = h;
			},
		};
		reporter(fakePi as any);

		const ctx = {
			mode: "tui",
			cwd: "C:/proj",
			model: { provider: "openai", id: "gpt-4o" },
			sessionManager: { getSessionFile: () => "C:/s.jsonl" },
		};
		await handlers.session_start({}, ctx);

		const reg = hub.captured.find(
			(c: any) => (c.body as any)?.type === "register",
		);
		assert.ok(reg, "register отправлен");
		assert.equal(reg!.auth, `Bearer ${TOKEN}`);
		assert.equal((reg!.body as any).session_file, "C:/s.jsonl");
		assert.equal((reg!.body as any).pid, process.pid);
		assert.equal((reg!.body as any).model, "openai/gpt-4o");

		await handlers.session_shutdown();
		const unreg = hub.captured.find(
			(c: any) => (c.body as any)?.type === "unregister",
		);
		assert.ok(unreg, "unregister отправлен");
		assert.equal(unreg!.auth, `Bearer ${TOKEN}`);
	} finally {
		await hub.close();
		rmSync(home, { recursive: true, force: true });
	}
});

test("post() без/с неверным токеном получает 401", async () => {
	__resetTokenCache();
	const TOKEN = "correct-token";
	const home = makeTempHome(TOKEN);
	const port = await freePort();
	withEnv(port, home);
	// хаб ждёт другой токен → наш правильный для него «неверный»
	const hub = await mockHub(port, "different-token");
	try {
		const ok = await post({ type: "register", session_file: "x" });
		assert.equal(ok, false, "неверный токен → post возвращает false (401)");
		assert.equal(hub.captured.length, 1);
		assert.equal(hub.captured[0].auth, `Bearer ${TOKEN}`);
	} finally {
		await hub.close();
		rmSync(home, { recursive: true, force: true });
	}
});

test("post() перечитывает токен после 401 (смена секрета хаба)", async () => {
	__resetTokenCache();
	const home = makeTempHome("OLD-SECRET");
	const port = await freePort();
	withEnv(port, home);
	// хаб ждёт NEW-SECRET — первый запрос (OLD) получит 401, после перезаписи
	// файла на NEW второй запрос должен пройти.
	const hub = await mockHub(port, "NEW-SECRET");
	try {
		const r1 = await post({ type: "register", session_file: "x" });
		assert.equal(r1, false, "OLD-SECRET → 401");

		// Хаб «перезапустился» и сменил токен: перезаписываем файл.
		writeFileSync(join(home, ".pi", "agent", "tray-token"), "NEW-SECRET");

		const r2 = await post({ type: "register", session_file: "x" });
		assert.equal(r2, true, "NEW-SECRET после re-read → 200");
		assert.equal(hub.captured.length, 2);
		assert.equal(hub.captured[0].auth, "Bearer OLD-SECRET");
		assert.equal(hub.captured[1].auth, "Bearer NEW-SECRET");
	} finally {
		await hub.close();
		rmSync(home, { recursive: true, force: true });
	}
});

test("post() имеет таймаут и не висит на неотвечающем хабе", async () => {
	__resetTokenCache();
	const home = makeTempHome("any");
	const port = await freePort();
	withEnv(port, home);
	// Сервер, который принимает TCP, но никогда не отвечает.
	const hanging = createServer((req, _res) => {
		// намеренно не вызываем res.end()
		req.resume();
	});
	await new Promise<void>((r) => hanging.listen(port, "127.0.0.1", r));
	const t0 = Date.now();
	try {
		const ok = await post({ type: "register", session_file: "x" });
		const dt = Date.now() - t0;
		assert.equal(ok, false, "таймаут → false");
		// POST_TIMEOUT_MS = 5000; даём запас до 8с (медленный CI).
		assert.ok(
			dt < 8000,
			`запрос должен оборваться по таймауту, а не висеть (dt=${dt}мс)`,
		);
	} finally {
		hanging.close();
		rmSync(home, { recursive: true, force: true });
	}
});
