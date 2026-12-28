'use strict'
const path = require('path')
const http = require('http')
const { spawn } = require('child_process')
const { Store } = require('./store')
const { Manager } = require('./manager')
const { serve } = require('./web')

const PORT = Number(process.env.KONTA_PORT) || 25600
const DATA = process.env.KONTA_DANE || path.join(__dirname, '..', 'dane')
const url = `http://127.0.0.1:${PORT}/`

function openPanel () {
  if (process.env.KONTA_BEZ_PANELU) return
  const [cmd, args] = process.platform === 'win32'
    ? ['cmd.exe', ['/c', 'start', '', url]]
    : ['xdg-open', [url]]
  spawn(cmd, args, { stdio: 'ignore', detached: true, windowsHide: true }).on('error', () => {}).unref()
}

function alreadyRunning () {
  return new Promise(resolve => {
    http.get(url, res => {
      let text = ''
      res.on('data', d => { text += d })
      res.on('end', () => resolve(text.includes('<title>Konta Minecraft')))
    }).on('error', () => resolve(false))
  })
}

async function main () {
  if (await alreadyRunning()) {
    console.log('Aplikacja już działa. Otwieram panel.')
    openPanel()
    return setTimeout(() => process.exit(0), 1500)
  }
  const store = new Store(DATA)
  const manager = new Manager(store, url + 'paczka')

  const command = process.argv[2]
  if (command === '--optymalizuj' || command === '--cofnij') {
    const dirs = command === '--cofnij' ? await manager.restore() : await manager.optimize()
    console.log(command === '--cofnij' ? 'Przywrócono poprzednie ustawienia gry.' : 'Ustawiono najszybszą grafikę w:\n  ' + dirs.join('\n  '))
    return
  }

  if (store.warning) console.log(store.warning)
  await manager.init()
  const quit = () => { manager.stopAll(); setTimeout(() => process.exit(0), 500) }
  try {
    await serve(manager, PORT, quit)
  } catch (err) {
    console.log(err.code === 'EADDRINUSE' ? `Port ${PORT} zajmuje inny program. Zamknij go i spróbuj ponownie.` : err.message)
    return process.exit(1)
  }
  // Klikniecie w okno konsoli Windows wstrzymuje program przy najblizszym wypisaniu tekstu,
  // a konta wylecialyby z serwera. Dlatego czat widac tylko w panelu.
  const time = t => new Date(t).toLocaleTimeString('pl-PL')
  if (process.env.KONTA_LOG) manager.on('line', (id, line) => {
    const a = manager.accounts.get(id)
    // Znaki sterujace z czatu nie moga sterowac konsola.
    console.log(`${time(line.time)} [${a ? a.cfg.nick : id}] ${line.text.replace(/[\x00-\x1f\x7f-\x9f]/g, ' ')}`)
  })
  console.log(`Panel: ${url}\nNie zamykaj tego okna, dopóki konta mają grać.\n`)
  process.on('SIGINT', quit)
  process.on('SIGTERM', quit)
  openPanel()
}

process.on('uncaughtException', err => console.log('Błąd: ' + (err.stack || err)))
process.on('unhandledRejection', err => console.log('Błąd: ' + (err && err.stack || err)))
main().catch(err => { console.log(err.message); process.exitCode = 1 })
