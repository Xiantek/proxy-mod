'use strict'
// Panel w przegladarce. Slucha tylko na 127.0.0.1 i nie przyjmuje polecen od innych stron.
const http = require('http')
const fs = require('fs')
const path = require('path')

function body (req) {
  return new Promise((resolve, reject) => {
    let text = ''
    req.on('data', d => {
      text += d
      if (text.length > 1e6) { req.destroy(); reject(new Error('Za dużo danych')) }
    })
    req.on('end', () => { try { resolve(text ? JSON.parse(text) : {}) } catch { reject(new Error('Złe dane')) } })
    req.on('error', reject)
  })
}

function serve (manager, port, quit) {
  const page = fs.readFileSync(path.join(__dirname, 'panel.html'))
  const listeners = new Set()
  const snapshot = () => JSON.stringify({
    accounts: manager.list().map(a => a.summary()),
    game: manager.store.data.game ? manager.store.data.game.version || 'zapamiętana' : null,
    memory: Math.round(process.memoryUsage().rss / 1048576),
    warning: manager.store.warning
  })
  const push = (event, data) => { for (const r of listeners) r.write(`event: ${event}\ndata: ${data}\n\n`) }
  let last = ''
  const refresh = () => {
    if (!listeners.size) return
    const now = snapshot()
    if (now !== last) push('state', (last = now))
  }
  setInterval(refresh, 1000).unref()
  manager.on('change', () => setImmediate(refresh))
  manager.on('line', (id, line) => push('line', JSON.stringify({ id, ...line })))

  const actions = {
    save: async d => ({ id: (await manager.put(d)).cfg.id }),
    remove: d => manager.remove(d.id),
    start: d => manager.start(d.id),
    stop: d => manager.stop(d.id),
    startAll: () => manager.startAll(),
    stopAll: () => manager.stopAll(),
    say: d => { if (!manager.get(d.id).say(String(d.text))) throw new Error('Konto nie jest na serwerze') },
    farm: d => manager.farm(d.id, d.on),
    copyFarm: d => manager.copyFarm(d.id),
    test: d => manager.testProxy(String(d.proxy || '')),
    capture: async () => ({ version: await manager.capture() }),
    open: d => manager.open(d.id),
    optimize: async () => ({ folders: await manager.optimize() }),
    restore: () => manager.restore(),
    servers: async () => ({ folders: await manager.addServers() }),
    config: d => manager.get(d.id).cfg,
    lines: d => manager.get(d.id).lines,
    quit: () => { setTimeout(quit, 200) }
  }

  const allowed = new Set([`127.0.0.1:${port}`, `localhost:${port}`])
  const server = http.createServer(async (req, res) => {
    const json = (code, data) => { res.writeHead(code, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' }); res.end(JSON.stringify(data)) }
    if (!allowed.has(req.headers.host)) return json(403, { error: 'Zły adres' })
    const url = req.url.split('?')[0]
    try {
      if (req.method === 'GET' && url === '/') {
        res.writeHead(200, {
          'Content-Type': 'text/html; charset=utf-8',
          'Cache-Control': 'no-store',
          'Content-Security-Policy': "default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; frame-ancestors 'none'"
        })
        return res.end(page)
      }
      if (req.method === 'GET' && url === '/api/events') {
        res.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-store', Connection: 'keep-alive' })
        listeners.add(res)
        req.on('close', () => listeners.delete(res))
        res.write(`event: state\ndata: ${snapshot()}\n\n`)
        return
      }
      const pack = /^\/paczka\/([0-9a-f]+)\/([0-9a-f-]+)$/.exec(url)
      if (req.method === 'GET' && pack) {
        const from = await manager.get(pack[1]).fetchPack(pack[2])
        const headers = {}
        for (const h of ['content-type', 'content-length', 'content-encoding']) if (from.headers[h]) headers[h] = from.headers[h]
        res.writeHead(from.statusCode, headers)
        from.on('error', () => res.destroy())
        return from.pipe(res)
      }
      const name = (/^\/api\/(\w+)$/.exec(url) || [])[1]
      if (req.method === 'POST' && name && Object.hasOwn(actions, name)) {
        // Tego naglowka inna strona nie wysle bez zgody przegladarki, a my jej nie dajemy.
        if (req.headers['x-konta'] !== '1') return json(403, { error: 'Brak dostępu' })
        return json(200, (await actions[name](await body(req))) ?? {})
      }
      json(404, { error: 'Nie ma takiej strony' })
    } catch (err) {
      if (res.headersSent) res.destroy()
      else json(400, { error: err.message })
    }
  })
  return new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, '127.0.0.1', () => resolve(server))
  })
}

module.exports = { serve }
