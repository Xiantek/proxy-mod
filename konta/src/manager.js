'use strict'
// Wszystkie konta razem.
const { EventEmitter } = require('events')
const { Account } = require('./account')
const { listen } = require('./local')
const { connect, parseProxy } = require('./proxy')
const { farmSettings } = require('./store')
const launch = require('./launch')
const game = require('./game')

// Serwery ograniczaja wejscia z jednego adresu do jednego na kilka sekund.
const STAGGER = 5000

class Manager extends EventEmitter {
  constructor (store, packBase) {
    super()
    this.store = store
    this.packBase = packBase
    this.accounts = new Map()
    this.queue = []
  }

  async init () {
    for (const cfg of this.store.data.accounts) await this.add(cfg)
  }

  async add (cfg) {
    const account = new Account(cfg, { packBase: this.packBase })
    this.accounts.set(cfg.id, account)
    account.on('line', line => this.emit('line', cfg.id, line))
    account.on('change', () => this.emit('change'))
    account.on('save', () => this.store.save())
    for (let i = 0; i < 50; i++) {
      try {
        account.door = await listen(account, cfg.port)
        break
      } catch (err) {
        if (err.code !== 'EADDRINUSE' && err.code !== 'EACCES') throw err
        cfg.port++
        while (this.store.data.accounts.some(a => a !== cfg && a.port === cfg.port)) cfg.port++
      }
    }
    this.store.save()
    return account
  }

  get (id) {
    const account = this.accounts.get(id)
    if (!account) throw new Error('Nie ma takiego konta')
    return account
  }

  list () { return this.store.data.accounts.map(c => this.accounts.get(c.id)).filter(Boolean) }

  async put (input) {
    const before = input.id ? { ...this.get(input.id).cfg } : null
    const cfg = this.store.put(input)
    if (!before) return this.add(cfg)
    const account = this.get(cfg.id)
    // Zmiana adresu, nicku albo proxy dziala dopiero po ponownym wejsciu, wiec robimy je od razu.
    if (account.wanted && ['nick', 'server', 'proxy'].some(k => before[k] !== cfg[k])) {
      account.stop()
      account.start()
    }
    this.emit('change')
    return account
  }

  remove (id) {
    const account = this.get(id)
    account.stop()
    if (account.door) account.door.close()
    this.accounts.delete(id)
    this.store.remove(id)
    this.emit('change')
  }

  start (id) { this.get(id).start() }

  stop (id) {
    this.queue = this.queue.filter(q => q !== id)
    this.get(id).stop()
  }

  startAll () {
    this.queue = this.list().filter(a => !a.wanted).map(a => a.cfg.id)
    for (const id of this.queue) this.get(id).setStatus('czekam', 'Czeka na swoją kolej')
    clearInterval(this.starter)
    const next = () => {
      const id = this.queue.shift()
      if (id === undefined) return clearInterval(this.starter)
      if (this.accounts.has(id)) this.get(id).start()
    }
    next()
    this.starter = setInterval(next, STAGGER)
  }

  stopAll () {
    this.queue = []
    for (const a of this.list()) a.stop()
  }

  farm (id, on) {
    const account = this.get(id)
    account.cfg.farm = farmSettings({ on: !!on }, account.cfg.farm)
    account.farm.note = ''
    this.store.save()
    this.emit('change')
  }

  copyFarm (id) {
    const { on, mode, ...rest } = this.get(id).cfg.farm
    for (const a of this.list()) if (a.cfg.id !== id) a.cfg.farm = farmSettings(rest, a.cfg.farm)
    this.store.save()
  }

  /** Sprawdza proxy tak, jak uzyje go gra, i podaje IP widoczne w internecie. */
  async testProxy (text) {
    const proxy = parseProxy(text)
    const started = Date.now()
    const socket = await connect(proxy, 'checkip.amazonaws.com', 80)
    return new Promise((resolve, reject) => {
      let got = ''
      const timer = setTimeout(() => { socket.destroy(); reject(new Error('Proxy nie odpowiada')) }, 10000)
      socket.on('data', d => { got += d })
      socket.on('error', () => { clearTimeout(timer); reject(new Error('Proxy zerwało połączenie')) })
      socket.on('close', () => {
        clearTimeout(timer)
        const ip = (/\r\n\r\n\s*([0-9a-f.:]+)\s*$/i.exec(got) || [])[1]
        if (ip) resolve({ ip, ms: Date.now() - started })
        else reject(new Error('Proxy połączyło się, ale nie przepuszcza danych'))
      })
      socket.write('GET / HTTP/1.1\r\nHost: checkip.amazonaws.com\r\nConnection: close\r\n\r\n')
      socket.resume()
    })
  }

  async capture () {
    this.store.data.game = await launch.capture()
    this.store.save()
    return this.store.data.game.version
  }

  async open (id) {
    const account = this.get(id)
    if (account.local) throw new Error('To konto jest już otwarte')
    if (account.status !== 'online') throw new Error('Najpierw uruchom konto i poczekaj, aż będzie na serwerze')
    if (!this.store.data.game) throw new Error('Najpierw kliknij „Zapamiętaj grę”')
    await launch.open(this.store.data.game, account.cfg.port, 8000)
  }

  async everyFolder (work) {
    const dirs = game.folders(this.store.data.game)
    if (!dirs.length) throw new Error('Nie znalazłem folderu gry. Uruchom Minecrafta i kliknij „Zapamiętaj grę”')
    for (const dir of dirs) await work(dir)
    return dirs
  }

  optimize () { return this.everyFolder(game.optimize) }
  addServers () { return this.everyFolder(dir => game.addServers(dir, this.store.data.accounts)) }

  async restore () {
    let done = 0
    let last
    await this.everyFolder(async dir => { try { await game.restore(dir); done++ } catch (err) { last = err } })
    if (!done) throw last
  }
}

module.exports = { Manager }
