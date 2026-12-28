'use strict'
// Pliki Twojego Minecrafta: ustawienia grafiki i lista serwerow. Przed kazda zmiana powstaje kopia.
const fs = require('fs')
const path = require('path')
const { nbt } = require('./protocol')
const { javaProcesses } = require('./launch')

const BACKUP = '.przed-kontami'

// Nazwy i wartosci z options.txt wersji 1.21.11.
const FAST = {
  graphicsPreset: '"custom"',
  renderDistance: '5',
  simulationDistance: '5',
  maxFps: '60',
  enableVsync: 'false',
  inactivityFpsLimit: '"afk"',
  ao: 'false',
  biomeBlendRadius: '0',
  chunkSectionFadeInTime: '0.0',
  cutoutLeaves: 'false',
  entityDistanceScaling: '0.5',
  entityShadows: 'false',
  improvedTransparency: 'false',
  mipmapLevels: '0',
  textureFiltering: '0',
  particles: '2',
  renderClouds: '"false"',
  weatherRadius: '3',
  vignette: 'false',
  menuBackgroundBlurriness: '0',
  pauseOnLostFocus: 'false'
}

/** Foldery gry, ktore znamy: instancje FireClienta i folder zapamietanej gry. */
function folders (saved) {
  const found = []
  const base = process.env.APPDATA && path.join(process.env.APPDATA, '.fireclient', 'instances')
  if (base && fs.existsSync(base)) for (const name of fs.readdirSync(base)) found.push(path.join(base, name))
  if (saved && saved.dir) found.push(saved.dir)
  const full = found.flatMap(d => [d, path.join(d, '.minecraft'), path.join(d, 'minecraft')])
  return [...new Set(full)].filter(d => fs.existsSync(path.join(d, 'options.txt')))
}

async function assertClosed (dir) {
  let running = []
  try { running = await javaProcesses() } catch { return }
  const same = p => p && path.resolve(p).toLowerCase() === path.resolve(dir).toLowerCase()
  const open = running.some(p => {
    const at = p.args.indexOf('--gameDir')
    return at >= 0 && same(p.args[at + 1])
  })
  // Gra przy zamykaniu nadpisuje te pliki, wiec zmiana i tak by zniknela.
  if (open) throw new Error('Zamknij najpierw Minecrafta i spróbuj jeszcze raz')
}

function backup (file) {
  if (fs.existsSync(file) && !fs.existsSync(file + BACKUP)) fs.copyFileSync(file, file + BACKUP)
}

function write (file, data) {
  fs.writeFileSync(file + '.tmp', data)
  fs.renameSync(file + '.tmp', file)
}

async function optimize (dir) {
  await assertClosed(dir)
  const file = path.join(dir, 'options.txt')
  const text = fs.readFileSync(file, 'utf8')
  const eol = text.includes('\r\n') ? '\r\n' : '\n'
  const left = new Map(Object.entries(FAST))
  const lines = text.split(/\r?\n/).map(line => {
    const key = line.split(':')[0]
    if (!left.has(key)) return line
    const value = left.get(key)
    left.delete(key)
    return key + ':' + value
  })
  // Brakujace ustawienia dopisujemy; gra pominie te, ktorych nie zna.
  while (lines.length && !lines[lines.length - 1]) lines.pop()
  for (const [key, value] of left) lines.push(key + ':' + value)
  backup(file)
  write(file, lines.join(eol) + eol)
}

async function restore (dir) {
  await assertClosed(dir)
  const file = path.join(dir, 'options.txt')
  if (!fs.existsSync(file + BACKUP)) throw new Error('Nie ma kopii: te ustawienia nie były zmieniane')
  fs.copyFileSync(file + BACKUP, file)
  fs.unlinkSync(file + BACKUP)
}

const OURS = /^127\.0\.0\.1:256\d\d$/

/** Dopisuje konta na gorze listy serwerow w grze. Twoje serwery zostaja. */
async function addServers (dir, accounts) {
  await assertClosed(dir)
  const file = path.join(dir, 'servers.dat')
  let list = []
  if (fs.existsSync(file)) {
    const root = nbt.parseUncompressed(fs.readFileSync(file), 'big')
    list = root.value.servers ? root.value.servers.value.value : []
  }
  const rest = list.filter(s => !(s.ip && OURS.test(s.ip.value)))
  const mine = accounts.map(a => ({
    name: { type: 'string', value: 'Konto: ' + a.nick },
    ip: { type: 'string', value: '127.0.0.1:' + a.port },
    acceptTextures: { type: 'byte', value: 1 }
  }))
  backup(file)
  write(file, nbt.writeUncompressed({
    type: 'compound', name: '', value: { servers: { type: 'list', value: { type: 'compound', value: [...mine, ...rest] } } }
  }, 'big'))
}

module.exports = { folders, optimize, restore, addServers, FAST }
