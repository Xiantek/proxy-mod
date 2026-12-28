'use strict'
const fs = require('fs')
const path = require('path')
const crypto = require('crypto')
const { parseProxy } = require('./proxy')
const { DEFAULTS } = require('./farm')

const FIRST_PORT = 25601

class Store {
  constructor (dir) {
    this.dir = dir
    this.file = path.join(dir, 'konta.json')
    this.data = { accounts: [], game: null }
    this.warning = null
    fs.mkdirSync(dir, { recursive: true })
    if (!fs.existsSync(this.file)) return
    try {
      const data = JSON.parse(fs.readFileSync(this.file, 'utf8'))
      if (!Array.isArray(data.accounts)) throw new Error('brak listy kont')
      this.data = { ...this.data, ...data }
    } catch (err) {
      const copy = this.file + '.uszkodzony'
      fs.renameSync(this.file, copy)
      this.warning = `Plik z kontami był uszkodzony (${err.message}). Stara wersja leży w ${copy}`
    }
  }

  save () {
    const temp = this.file + '.tmp'
    fs.writeFileSync(temp, JSON.stringify(this.data, null, 2), { mode: 0o600 })
    fs.renameSync(temp, this.file)
  }

  get (id) { return this.data.accounts.find(a => a.id === id) }

  /** Sprawdza dane z formularza i zapisuje konto. */
  put (input) {
    const old = input.id ? this.get(input.id) : null
    if (input.id && !old) throw new Error('Nie ma takiego konta')
    const text = (key, max = 200) => String(input[key] ?? (old ? old[key] : '') ?? '').trim().slice(0, max)
    const cfg = {
      id: old ? old.id : crypto.randomBytes(4).toString('hex'),
      port: old ? old.port : this.freePort(),
      nick: text('nick'),
      server: text('server'),
      proxy: text('proxy', 500),
      password: String(input.password ?? (old ? old.password : '') ?? '').slice(0, 100),
      mode: text('mode'),
      respawn: input.respawn ?? (old ? old.respawn : true),
      reconnect: input.reconnect ?? (old ? old.reconnect : true),
      farm: farmSettings(input.farm, old ? old.farm : DEFAULTS)
    }
    if (!/^[A-Za-z0-9_]{3,16}$/.test(cfg.nick)) throw new Error('Nick ma od 3 do 16 znaków: litery bez polskich znaków, cyfry i _')
    if (!/^[^\s:/]+(:\d{1,5})?$/.test(cfg.server)) throw new Error('Wpisz adres serwera, np. serwer.pl albo serwer.pl:25565')
    parseProxy(cfg.proxy)
    if (/[\s]/.test(cfg.password)) throw new Error('Hasło nie może mieć spacji')
    if (this.data.accounts.some(a => a.id !== cfg.id && a.nick.toLowerCase() === cfg.nick.toLowerCase() && a.server === cfg.server)) {
      throw new Error('To konto jest już na liście')
    }
    if (old) Object.assign(old, cfg)
    else this.data.accounts.push(cfg)
    this.save()
    return old || cfg
  }

  remove (id) {
    this.data.accounts = this.data.accounts.filter(a => a.id !== id)
    this.save()
  }

  freePort () {
    let port = FIRST_PORT
    while (this.data.accounts.some(a => a.port === port)) port++
    return port
  }
}

const LIMITS = { delay: [1, 40], hunger: [1, 19], repair: [0, 2], dumpCycles: [10, 100000], sellRetry: [5, 600], pauseEvery: [0, 100000], pauseSeconds: [0, 3600] }

function farmSettings (input = {}, base = DEFAULTS) {
  const out = { ...DEFAULTS, ...base }
  for (const [key, def] of Object.entries(DEFAULTS)) {
    const v = input[key]
    if (v === undefined) continue
    if (typeof def === 'boolean') out[key] = v === true
    else if (typeof def === 'number') {
      const [min, max] = LIMITS[key]
      const n = Math.round(Number(v))
      if (!Number.isFinite(n)) throw new Error('Wpisz liczbę')
      out[key] = Math.max(min, Math.min(max, n))
    } else out[key] = String(v).trim().slice(0, 100)
  }
  if (!['farma', 'sprzedaz'].includes(out.mode)) out.mode = 'farma'
  return out
}

module.exports = { Store, farmSettings }
