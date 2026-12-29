'use strict'
// Robi data/gra.json.gz: opis pakietow, bloki, przedmioty i teksty tylko dla 1.21.11.
// Uzycie: npm i minecraft-data@3.120.0 prismarine-registry prismarine-block && node tools/dane.js
const fs = require('fs')
const path = require('path')
const zlib = require('zlib')
const V = '1.21.11'
const mc = require('minecraft-data')(V)
const Block = require('prismarine-block')(require('prismarine-registry')(V))

// Poprawki do opisu z minecraft-data, sprawdzone na serwerze 1.21.11: ul ma typ istoty przed danymi,
// a warunek na dane bloku jest zwyklym polem opcjonalnym.
const types = JSON.parse(JSON.stringify(mc.protocol.types))
const components = types.SlotComponent[1].find(f => f.name === 'data').type[1].fields
components.bees[1][0].type[1].type[1].unshift({ name: 'type', type: 'varint' })
types.ItemBlockPredicate[1].find(f => f.name === 'nbt').type = ['option', 'anonymousNbt']

const WATERLIKE = new Set(['seagrass', 'tall_seagrass', 'kelp', 'kelp_plant', 'bubble_column'])
const shapes = []
const shapeIds = new Map()
const names = mc.blocksArray.map(b => b.name)
const total = Math.max(...mc.blocksArray.map(b => b.maxStateId)) + 1
const block = Array(total).fill(0)
const shape = Array(total).fill(0)
const water = Array(total).fill(-1) // glebokosc wody 0-7, 8 = spadajaca, -1 = brak
const solid = Array(total).fill(0)
const down = []
mc.blocksArray.forEach((info, index) => {
  for (let id = info.minStateId; id <= info.maxStateId; id++) {
    const b = Block.fromStateId(id, 0)
    block[id] = index
    const key = JSON.stringify(b.shapes)
    if (!shapeIds.has(key)) { shapeIds.set(key, shapes.length); shapes.push(b.shapes) }
    shape[id] = shapeIds.get(key)
    solid[id] = b.boundingBox === 'empty' ? 0 : 1
    if (info.name === 'water') water[id] = b.metadata >= 8 ? 8 : b.metadata
    else if (WATERLIKE.has(info.name) || b.isWaterlogged) water[id] = 0
    if (info.name === 'bubble_column' && !b.metadata) down.push(id)
  }
})
// Kopanie: twardosc (-1 nie do zniszczenia), narzedzie (0 zadne, 1 kilof, 2 lopata, 3 siekiera, 4 motyka)
// i najslabszy material, ktorym cos z bloku wypada (0 obojetnie, 1 drewno, 2 kamien, 3 zelazo, 4 diament).
const PICKS = ['wooden_pickaxe', 'stone_pickaxe', 'iron_pickaxe', 'diamond_pickaxe'].map(n => mc.itemsByName[n].id)
const dig = mc.blocksArray.map(b => {
  const m = b.material || ''
  // Bloki, ktore wymagaja lepszego materialu, to same bloki pod kilof.
  const kind = m.startsWith('incorrect_for') || m.includes('mineable/pickaxe') ? 1 : m.includes('mineable/shovel') ? 2 : m.includes('mineable/axe') ? 3 : m.includes('mineable/hoe') ? 4 : 0
  const tier = !b.harvestTools ? 0 : kind === 1 ? PICKS.findIndex(id => b.harvestTools[id]) + 1 : 1
  return [b.diggable && b.hardness !== null ? b.hardness : -1, kind, tier]
})
const states = {}
for (const s of ['handshaking', 'status', 'login', 'configuration', 'play']) states[s] = mc.protocol[s]
const out = {
  version: V,
  protocol: mc.version.version,
  types,
  states,
  blocks: { names, defaults: mc.blocksArray.map(b => b.defaultState), block, shape, water, solid, shapes, down, dig },
  items: mc.itemsArray.map(i => [i.id, i.name, i.displayName, i.maxDurability || 0, i.stackSize]),
  foods: mc.foodsArray.map(f => [f.id, f.foodPoints]),
  entities: Object.fromEntries(['item', 'player', 'falling_block'].map(n => [n, mc.entitiesByName[n].id])),
  effects: Object.fromEntries(mc.effectsArray.map(e => [e.name, e.id])),
  language: mc.language
}
const file = path.join(__dirname, '..', 'data', 'gra.json.gz')
fs.writeFileSync(file, zlib.gzipSync(JSON.stringify(out), { level: 9 }))
console.log(file, fs.statSync(file).size, 'stany blokow', total, 'ksztalty', shapes.length)
