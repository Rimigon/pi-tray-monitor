import { createServer, type Server } from "node:http";

export type Captured = { path: string; body: any };
export function mockHub(port = 48219): { server: Server; captured: Captured[] } {
  const captured: Captured[] = [];
  const server = createServer((req, res) => {
    let buf = "";
    req.on("data", c => buf += c);
    req.on("end", () => {
      let body: unknown = {};
      try { body = JSON.parse(buf || "{}"); } catch { body = { raw: buf }; }
      captured.push({ path: req.url || "", body });
      res.end("ok");
    });
  });
  server.listen(port);
  return { server, captured };
}