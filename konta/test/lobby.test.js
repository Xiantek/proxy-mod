'use strict'
const test = require('node:test')
const assert = require('node:assert')
const { Lobby } = require('../src/lobby')
const { mcData } = require('../src/protocol')

const item = (name, label) => ({ itemId: mcData.itemsByName[name].id, itemCount: 1, components: label ? [{ type: 'custom_name', data: { type: 'string', value: label } }] : [] })

function account () {
  const done = []
  const bar = [null, null, null, null, item('compass', '§aWybór trybu')]
  return {
    done,
    cfg: { password: 'tajne', mode: 'EARTH SMP' },
    local: null,
    farm: { hasFarmItems: () => false },
    state: { item: i => bar[i] || null, window: null },
    log () {},
    say: t => done.push('say ' + t),
    select: i => done.push('select ' + i),
    useItem: () => done.push('use'),
    swing () {},
    click: s => done.push('click ' + s),
    closeWindow: () => done.push('close')
  }
}
const run = (l, n) => { for (let i = 0; i < n; i++) l.tick() }

test('lobby: kompas, a potem wlasciwy tryb', () => {
  const a = account()
  const l = new Lobby(a)
  run(l, 5)
  assert.equal(l.busy, true)
  assert.deepEqual(a.done, ['select 4', 'use'])
  const menu = [null, item('stone', 'ʙᴏxᴘᴠᴘ'), item('grass_block', '§2ᴇᴀʀᴛʜsᴍᴘ')]
  a.state.window = { slots: [...menu, ...Array(36).fill(null)] }
  run(l, 40)
  assert.deepEqual(a.done.slice(2), ['click 2'])
})

test('lobby: /login tylko na prosbe serwera i najwyzej dwa razy', () => {
  const a = account()
  a.cfg.mode = ''
  const l = new Lobby(a)
  l.message('Witaj na serwerze')
  run(l, 50)
  assert.deepEqual(a.done, [])
  for (let i = 0; i < 4; i++) { l.message('Zaloguj się: /login <hasło>'); run(l, 50) }
  assert.deepEqual(a.done, ['say /login tajne', 'say /login tajne'])
})
