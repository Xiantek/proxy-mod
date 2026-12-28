'use strict'
// Otwieranie konta w zwyklym oknie gry. Aplikacja nie zna Twojego launchera, wiec raz
// podglada, jak uruchomil on Minecrafta, i potem robi to samo z adresem wybranego konta.
const fs = require('fs')
const path = require('path')
const { spawn, execFile } = require('child_process')

/** Dzieli wiersz polecen Windows tak, jak robi to sam system (CommandLineToArgvW). */
function splitWindows (line) {
  const args = []
  let i = 0
  while (i < line.length) {
    while (line[i] === ' ' || line[i] === '\t') i++
    if (i >= line.length) break
    let arg = ''
    let quoted = false
    while (i < line.length && (quoted || (line[i] !== ' ' && line[i] !== '\t'))) {
      let slashes = 0
      while (line[i] === '\\') { slashes++; i++ }
      if (line[i] === '"') {
        arg += '\\'.repeat(slashes >> 1)
        if (slashes & 1) arg += '"'
        else if (quoted && line[i + 1] === '"') { arg += '"'; i++ } else quoted = !quoted
        i++
      } else if (slashes) arg += '\\'.repeat(slashes)
      else arg += line[i++]
    }
    args.push(arg)
  }
  return args
}

function run (file, args) {
  return new Promise((resolve, reject) => {
    execFile(file, args, { maxBuffer: 1 << 25, windowsHide: true, encoding: 'utf8' }, (err, out) => err ? reject(err) : resolve(out))
  })
}

async function javaProcesses () {
  if (process.platform === 'win32') {
    const script = '[Console]::OutputEncoding=[Text.Encoding]::UTF8;' +
      "Get-CimInstance Win32_Process -Filter \"Name='javaw.exe' OR Name='java.exe'\" | ForEach-Object { [pscustomobject]@{pid=$_.ProcessId;exe=$_.ExecutablePath;line=$_.CommandLine} } | ConvertTo-Json -Compress"
    const out = (await run('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script])).trim()
    return out ? [].concat(JSON.parse(out)).filter(p => p.line).map(p => ({ exe: p.exe, args: splitWindows(p.line).slice(1), cwd: null })) : []
  }
  const found = []
  for (const pid of fs.readdirSync('/proc').filter(n => /^\d+$/.test(n))) {
    try {
      const args = fs.readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0').slice(0, -1)
      if (/java/.test(path.basename(args[0]))) found.push({ exe: fs.readlinkSync(`/proc/${pid}/exe`), args: args.slice(1), cwd: fs.readlinkSync(`/proc/${pid}/cwd`) })
    } catch { /* proces zniknal albo nie jest nasz */ }
  }
  return found
}

/** Niektore launchery przekazuja argumenty w pliku: java @plik. */
function expand (args, cwd) {
  return args.flatMap(arg => {
    if (!/^@[^@]/.test(arg)) return [arg]
    let text
    try { text = fs.readFileSync(path.resolve(cwd || '.', arg.slice(1)), 'utf8') } catch { return [arg] }
    const out = []
    for (const m of text.replace(/^\uFEFF/, '').matchAll(/"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|([^\s"']+)/g)) {
      const quoted = m[1] ?? m[2]
      out.push(quoted === undefined ? m[3] : quoted.replace(/\\(.)/g, '$1'))
    }
    return out
  })
}

const DROP = new Set(['--accessToken', '--xuid', '--clientId', '--userProperties', '--profileProperties',
  '--server', '--port', '--quickPlayPath', '--quickPlaySingleplayer', '--quickPlayMultiplayer', '--quickPlayRealms'])

/** Zostawia tylko to, czego trzeba do startu gry. Klucz logowania Microsoft nie jest nigdzie zapisywany. */
function sanitize (args) {
  const out = []
  for (let i = 0; i < args.length; i++) {
    const name = args[i].split('=')[0]
    if (DROP.has(name)) { if (!args[i].includes('=')) i++; continue }
    out.push(args[i])
  }
  out.push('--accessToken', '0')
  return out
}

async function capture () {
  const all = (await javaProcesses()).map(p => ({ ...p, args: expand(p.args, p.cwd) }))
  const game = all.find(p => p.args.includes('--gameDir') || p.args.includes('--accessToken') || p.args.some(a => a.startsWith('--gameDir=')))
  if (!game) {
    throw new Error(all.length
      ? 'Java działa, ale launcher ukrywa sposób uruchomienia gry. Wchodź na konto z listy serwerów w grze'
      : 'Nie widzę włączonego Minecrafta. Włącz go i poczekaj na ekran główny')
  }
  const at = game.args.indexOf('--gameDir')
  const eq = game.args.find(a => a.startsWith('--gameDir='))
  const dir = at >= 0 ? game.args[at + 1] : eq ? eq.slice(10) : game.cwd
  if (!game.exe) throw new Error('Nie mogę odczytać, gdzie jest Java. Uruchom aplikację tak samo jak launcher (nie jako administrator)')
  return { exe: game.exe, args: sanitize(game.args), dir: dir && path.isAbsolute(dir) ? dir : game.cwd, version: game.args[game.args.indexOf('--version') + 1] || '' }
}

/** Uruchamia gre od razu na wskazanym porcie. Blad, jesli gra zamknie sie w pierwszych sekundach. */
function open (saved, port, grace = 15000) {
  return new Promise((resolve, reject) => {
    if (!fs.existsSync(saved.exe)) return reject(new Error('Nie ma już Javy, której używał launcher. Zapamiętaj grę jeszcze raz'))
    const child = spawn(saved.exe, [...saved.args, '--quickPlayMultiplayer', `127.0.0.1:${port}`], {
      cwd: saved.dir && fs.existsSync(saved.dir) ? saved.dir : undefined, detached: true, stdio: 'ignore'
    })
    const timer = setTimeout(() => { child.removeAllListeners(); child.unref(); resolve(child.pid) }, grace)
    const fail = why => { clearTimeout(timer); reject(new Error(why)) }
    child.once('error', err => fail('Gra się nie uruchomiła: ' + err.message))
    child.once('exit', code => fail(`Gra od razu się zamknęła (kod ${code}). Zapamiętaj ją jeszcze raz albo wejdź z listy serwerów w grze`))
  })
}

module.exports = { capture, open, sanitize, splitWindows, expand, javaProcesses }
