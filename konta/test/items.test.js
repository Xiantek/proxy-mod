'use strict'
const test = require('node:test')
const assert = require('node:assert')
const { parseProxy } = require('../src/proxy')
const { splitWindows, sanitize, expand } = require('../src/launch')
const { normalize, plain } = require('../src/text')
const { Latest } = require('../src/state')
const { answerDialog, customClick } = require('../src/lobby')
const { offlineUuid } = require('../src/account')

test('proxy: wszystkie zapisy', () => {
  const full = { type: null, host: '1.2.3.4', port: 1080, user: 'u', pass: 'p:x' }
  assert.deepEqual(parseProxy('1.2.3.4:1080:u:p:x'), full)
  assert.deepEqual(parseProxy('u:p:x@1.2.3.4:1080'), full)
  assert.deepEqual(parseProxy('socks5://u:p%3Ax@1.2.3.4:1080'), { ...full, type: 'socks5' })
  assert.equal(parseProxy('http://a.pl:80').type, 'http')
  assert.equal(parseProxy('  '), null)
  for (const bad of ['1.2.3.4', '1.2.3.4:99999', 'ftp://1.2.3.4:1', 'a b:1', '1.2.3.4:1:u']) assert.throws(() => parseProxy(bad), bad)
})

test('wiersz polecen Windows', () => {
  assert.deepEqual(splitWindows('"C:\\Program Files\\Java\\javaw.exe" -Xmx2G "-Da=b c" --gameDir "C:\\a b\\\\" x\\y ""'),
    ['C:\\Program Files\\Java\\javaw.exe', '-Xmx2G', '-Da=b c', '--gameDir', 'C:\\a b\\', 'x\\y', ''])
})

test('klucz logowania nie zostaje w zapisie', () => {
  const out = sanitize(['-cp', 'x', 'Main', '--username', 'Ja', '--accessToken', 'TAJNE', '--clientId=TAJNE2', '--server', 'a.pl', '--gameDir', 'd'])
  assert.deepEqual(out, ['-cp', 'x', 'Main', '--username', 'Ja', '--gameDir', 'd', '--accessToken', '0'])
})

test('napisy z serwerow', () => {
  assert.equal(normalize('§aᴇᴀʀᴛʜ  SMP Żółć'), 'earth smp zolc')
  assert.equal(plain({ text: 'a', extra: ['b', { text: 'c' }] }), 'abc')
  assert.equal(plain({ translate: 'commands.list.players', with: ['1', '20', 'X'] }), 'There are 1 of a max of 20 players online: X')
})

test('Latest trzyma tylko potrzebne pakiety', () => {
  const l = new Latest()
  l.add('a', [1, 2]); l.add('b', [2]); l.add('c', [1])
  assert.deepEqual(l.raws(), ['b', 'c'])
  l.drop([2])
  assert.deepEqual(l.raws(), ['c'])
})

test('okienko logowania', () => {
  const base = { type: 'minecraft:multi_action', title: 'Zaloguj się', inputs: [{ type: 'minecraft:text', key: 'haslo', label: 'Hasło' }] }
  const cancel = { label: 'Rozłącz', action: { type: 'minecraft:dynamic/custom', id: 'x:nie' } }
  const go = { label: 'Zaloguj', action: { type: 'minecraft:dynamic/run_command', template: '/login $(haslo)' } }
  assert.deepEqual(answerDialog({ ...base, actions: [cancel, go] }, 'abc'), { command: 'login abc' })
  const custom = { label: 'Zaloguj', action: { type: 'minecraft:dynamic/custom', id: 'x:tak', additions: { n: 1 } } }
  assert.deepEqual(answerDialog({ ...base, actions: [cancel, custom] }, 'abc'), { id: 'x:tak', payload: { n: 1, haslo: 'abc' } })
  assert.equal(answerDialog({ ...base, actions: [cancel] }, 'abc'), null)
  assert.equal(answerDialog({ ...base, title: 'Sklep', inputs: [{ type: 'minecraft:text', key: 'ile', label: 'Ile' }], actions: [{ ...go, label: 'OK' }] }, 'abc'), null)
  assert.equal(answerDialog({ ...base, actions: [go] }, ''), null)
  assert.ok(Buffer.isBuffer(customClick('play', 'x:tak', { haslo: 'abc' })))
})

test('UUID jak na serwerze offline', () => {
  assert.equal(offlineUuid('Notch'), 'b50ad385-829d-3141-a216-7e7d7539ba7f')
})

test('argumenty launchera w pliku', () => {
  const file = require('path').join(require('os').tmpdir(), `konta-test-${process.pid}.txt`)
  require('fs').writeFileSync(file, '-Xmx2G\n-cp "C:\\\\a b\\\\c.jar"\nMain --gameDir "C:\\\\g"')
  try {
    assert.deepEqual(expand(['@' + file, '--username', 'Ja'], null), ['-Xmx2G', '-cp', 'C:\\a b\\c.jar', 'Main', '--gameDir', 'C:\\g', '--username', 'Ja'])
    assert.deepEqual(expand(['@/nie/ma'], null), ['@/nie/ma'])
  } finally { require('fs').unlinkSync(file) }
})
