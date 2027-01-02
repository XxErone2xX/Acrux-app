import { createServer } from "node:http";
import { isIP } from "node:net";
import { validBatch } from "./schema.mjs";
import { Store } from "./store.mjs";

const SUMMARY_BYTES = 8192;
const DETAIL_BYTES = 96 * 1024;

function reply(res, status, obj) {
  res.writeHead(status, { "Content-Type": "application/json", "Cache-Control": "no-store" });
  res.end(JSON.stringify(obj));
}

async function receive(req, res, routes, tiles, details) {
  if (req.url === "/healthz" && req.method === "GET") return reply(res, 200, { ok: true });
  const tile = req.url === "/api/tile-candidates";
  if (!tile && req.url !== "/api/route-results") return reply(res, 404, { error: "path" });
  if (req.method !== "POST") return reply(res, 405, { error: "method" });
  if (req.headers["content-type"]?.split(";")[0].trim().toLowerCase() !== "application/json"
      || req.headers["content-encoding"]) return reply(res, 415, { error: "type" });

  const limit = tile ? SUMMARY_BYTES : DETAIL_BYTES;
  const chunks = [];
  let size = 0;
  if (Number(req.headers["content-length"]) > limit) return reply(res, 413, { error: "size" });
  for await (const chunk of req) {
    size += chunk.length;
    if (size > limit) return reply(res, 413, { error: "size" });
    chunks.push(chunk);
  }
  let body;
  try {
    body = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(Buffer.concat(chunks)));
  } catch {
    if (size > SUMMARY_BYTES) return reply(res, 413, { error: "size" });
    return reply(res, 400, { error: "json" });
  }
  if (size > SUMMARY_BYTES && body?.schema !== 2) return reply(res, 413, { error: "size" });
  if (!validBatch(body, tile)) return reply(res, 400, { error: "schema" });

  const client = req.headers["cf-connecting-ip"];
  const source = typeof client === "string" && isIP(client) ? client : "unknown";
  const store = tile ? tiles : body.schema === 2 ? details : routes;
  if (!store.add(body.results, source)) return reply(res, 429, { error: "rate" });
  // Retries of a committed ticket count towards the receipt without rewriting data.
  reply(res, 200, { schema: body.schema, accepted: body.results.length, ids: body.results.map(r => r.id) });
}

export function collector(directory) {
  const routes = new Store(directory, "route-results");
  const tiles = new Store(directory, "tile-candidates");
  const details = new Store(directory, "route-details");
  const timer = setInterval(() => {
    routes.prune();
    tiles.prune();
    details.prune();
  }, 60_000).unref();
  const server = createServer({
    maxHeaderSize: 8192, requestTimeout: 15_000, headersTimeout: 8_000,
    connectionsCheckingInterval: 2000, keepAliveTimeout: 5000,
  }, (req, res) => {
    receive(req, res, routes, tiles, details).catch(() => {
      if (!res.headersSent && !res.destroyed) reply(res, 503, { error: "unavailable" });
    });
  });
  server.maxConnections = 100;
  server.on("close", () => {
    clearInterval(timer);
    routes.close();
    tiles.close();
    details.close();
  });
  return server;
}
