import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';

const distDir = path.resolve(process.argv[2] || 'dist');
const port = Number(process.argv[3] || 18765);
const assetsDir = process.argv[4] ? path.resolve(process.argv[4]) : null;

const mime = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.bmp': 'image/bmp',
  '.wav': 'audio/wav',
  '.mid': 'audio/midi',
  '.dat': 'application/octet-stream',
  '.inf': 'text/plain; charset=utf-8',
  '.exe': 'application/octet-stream',
};

function serveFile(res, baseDir, rel) {
  const fullPath = path.resolve(baseDir, rel);
  if (!fullPath.startsWith(baseDir + path.sep) && fullPath !== baseDir) {
    res.writeHead(403);
    res.end('Forbidden');
    return;
  }
  fs.readFile(fullPath, (err, data) => {
    if (err) {
      res.writeHead(404);
      res.end('Not found: ' + rel);
      return;
    }
    const ext = path.extname(fullPath).toLowerCase();
    res.writeHead(200, {
      'Content-Type': mime[ext] || 'application/octet-stream',
      'Cache-Control': 'no-store',
    });
    res.end(data);
  });
}

const server = http.createServer((req, res) => {
  const urlPath = decodeURIComponent((req.url || '/').split('?')[0]);
  if (assetsDir && urlPath.startsWith('/assets/')) {
    serveFile(res, assetsDir, urlPath.slice('/assets/'.length));
    return;
  }
  const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '');
  serveFile(res, distDir, rel);
});

server.listen(port, '127.0.0.1', () => {
  const extra = assetsDir ? `, /assets -> ${assetsDir}` : '';
  console.log(`SERVING http://127.0.0.1:${port} (${distDir}${extra})`);
});
