import { createServer, type Server } from "node:http";

export type Captured = {
	method: string;
	path: string;
	auth: string | null;
	body: unknown;
};

export interface MockHub {
	server: Server;
	captured: Captured[];
	port: number;
	close(): Promise<void>;
}

/** Запускает mock-хаб на 127.0.0.1, требующий Bearer <token> (заголовок) или
 *  ?token= (query, как для WS). Без/с неверным токеном — 401, как настоящий
 *  хаб. Записывает все запросы (метод, путь, Authorization, тело).
 *
 *  Раньше mock принимал любой запрос и отвечал 200, игнорируя Authorization —
 *  им нельзя было проверить bearer-контракт или ветку 401. Теперь он полезен
 *  для тестов state machine расширения. */
export function mockHub(port: number, token: string): Promise<MockHub> {
	return new Promise((resolve) => {
		const captured: Captured[] = [];
		const server = createServer((req, res) => {
			let buf = "";
			req.on("data", (c) => (buf += c));
			req.on("end", () => {
				const auth = (req.headers.authorization as string | undefined) ?? null;
				const qtok =
					new URL(req.url ?? "", `http://127.0.0.1:${port}`).searchParams.get(
						"token",
					) ?? null;
				const ok = auth === `Bearer ${token}` || qtok === token;
				let body: unknown = {};
				try {
					body = JSON.parse(buf || "{}");
				} catch {
					body = { raw: buf };
				}
				captured.push({
					method: req.method ?? "POST",
					path: (req.url ?? "").split("?")[0],
					auth,
					body,
				});
				if (!ok) {
					res.writeHead(401, { "content-type": "text/plain" });
					res.end("unauthorized");
					return;
				}
				res.writeHead(200, { "content-type": "text/plain" });
				res.end("ok");
			});
		});
		server.listen(port, "127.0.0.1", () =>
			resolve({
				server,
				captured,
				port,
				close: () => new Promise((r) => server.close(() => r(undefined))),
			}),
		);
	});
}
