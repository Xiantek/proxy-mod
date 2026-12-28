'use strict'
// Sklada gotowa paczke na Windows: dist/Konta-Minecraft.zip
const fs = require('fs')
const path = require('path')
const crypto = require('crypto')
const { execFileSync } = require('child_process')
const esbuild = require('esbuild')

const NODE = 'https://nodejs.org/dist/v22.24.0/'
const dist = path.join(__dirname, 'dist')
const out = path.join(dist, 'Konta-Minecraft')
const program = path.join(out, 'program')

// minecraft-data ma dane wszystkich wersji gry (ponad 500 MB). Zostaje tylko 1.21.11.
const oneVersion = {
  name: 'jedna-wersja',
  setup (build) {
    build.onLoad({ filter: /minecraft-data[\\/]data\.js$/ }, args => {
      const text = fs.readFileSync(args.path, 'utf8')
      const entry = /'1\.21\.11': \{[\s\S]*?\n {4}\}/.exec(text.slice(0, text.indexOf("'bedrock': {")))[0]
      return { contents: `module.exports = { pc: { ${entry} }, bedrock: {} }`, loader: 'js' }
    })
  }
}

function nodeExe () {
  const cache = path.join(dist, 'node-win-x64.exe')
  const get = file => execFileSync('curl', ['-sSfL', NODE + file], { maxBuffer: 1 << 28 })
  const want = get('SHASUMS256.txt').toString().split('\n').find(l => l.endsWith('  win-x64/node.exe')).split(' ')[0]
  const sum = data => crypto.createHash('sha256').update(data).digest('hex')
  if (!fs.existsSync(cache) || sum(fs.readFileSync(cache)) !== want) {
    const data = get('win-x64/node.exe')
    if (sum(data) !== want) throw new Error('Zla suma kontrolna node.exe')
    fs.writeFileSync(cache, data)
  }
  return cache
}

function licences (meta) {
  const dirs = new Set(Object.keys(meta.inputs).map(f => (/^(.*node_modules\/(?:@[^/]+\/)?[^/]+)\//.exec(f) || [])[1]).filter(Boolean))
  const parts = ['Apple Bot 4.2 (zasady farmienia), autor bkubiakdev, licencja MIT', 'Node.js: https://github.com/nodejs/node/blob/main/LICENSE']
  for (const dir of [...dirs].sort()) {
    const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, dir, 'package.json')))
    const file = fs.readdirSync(path.join(__dirname, dir)).find(f => /^licen[sc]e/i.test(f))
    parts.push(`${pkg.name} ${pkg.version} (${pkg.license || '?'})\n` + (file ? fs.readFileSync(path.join(__dirname, dir, file), 'utf8') : ''))
  }
  return parts.join('\n\n' + '-'.repeat(60) + '\n\n')
}

fs.rmSync(out, { recursive: true, force: true })
fs.mkdirSync(program, { recursive: true })

;(async () => {
  const result = await esbuild.build({
    absWorkingDir: __dirname,
    entryPoints: ['src/main.js'],
    bundle: true,
    platform: 'node',
    target: 'node22',
    minifyWhitespace: true,
    outfile: path.join(program, 'konta.js'),
    metafile: true,
    plugins: [oneVersion],
    logLevel: 'warning'
  })
  fs.copyFileSync(path.join(__dirname, 'src', 'panel.html'), path.join(program, 'panel.html'))
  fs.writeFileSync(path.join(program, 'LICENCJE.txt'), licences(result.metafile))
  for (const f of fs.readdirSync(path.join(__dirname, 'windows'))) {
    const text = fs.readFileSync(path.join(__dirname, 'windows', f), 'utf8').replace(/\r?\n/g, '\r\n')
    fs.writeFileSync(path.join(out, f), (f.endsWith('.txt') ? '\uFEFF' : '') + text)
  }
  fs.copyFileSync(nodeExe(), path.join(program, 'node.exe'))
  const zip = path.join(dist, 'Konta-Minecraft.zip')
  fs.rmSync(zip, { force: true })
  execFileSync('zip', ['-qr9', zip, 'Konta-Minecraft'], { cwd: dist })
  console.log(zip, (fs.statSync(zip).size / 1048576).toFixed(1) + ' MB')
})().catch(err => { console.error(err); process.exit(1) })
