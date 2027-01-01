import { appendFileSync, existsSync, readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { join, normalize } from 'node:path';

const [serveDir, logFile, portArg] = process.argv.slice(2);
if (!serveDir || !logFile) {
  console.error('usage: node update-server.mjs <serve dir> <log file> [port]');
  process.exit(2);
}
const port = Number(portArg ?? 47613);

const server = createServer((req, res) => {
  const url = new URL(req.url ?? '/', `http://127.0.0.1:${port}`);
  appendFileSync(logFile, `${JSON.stringify({ t: Date.now(), method: req.method, path: url.pathname, query: url.search, headers: req.headers })}\n`);
  if (req.method !== 'GET') {
    res.writeHead(405).end();
    return;
  }
  const rel = normalize(decodeURIComponent(url.pathname)).replace(/^([\\/])+/, '');
  if (rel.includes('..')) {
    res.writeHead(403).end();
    return;
  }
  const file = join(serveDir, rel);
  const manifest = /^(?:alpha|stable)(-ai)?\.json$/.test(rel);
  if (!existsSync(file) || !statSync(file).isFile()) {
    res.writeHead(manifest ? 204 : 404).end();
    return;
  }
  const body = readFileSync(file);
  res.writeHead(200, { 'Content-Type': manifest ? 'application/json' : 'application/octet-stream', 'Content-Length': body.length, 'Cache-Control': 'no-cache' });
  res.end(body);
});
server.listen(port, '127.0.0.1', () => console.log(`update server on http://127.0.0.1:${port}/ serving ${serveDir}`));
