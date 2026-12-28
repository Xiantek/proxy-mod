'use strict'
// Bloki wokol gracza. Kolumny czytamy dopiero wtedy, gdy ktos o nie zapyta:
// konto, ktore tylko stoi, dotyka jednej lub dwoch z nich.
const registry = require('prismarine-registry')('1.21.11')
const Chunk = require('prismarine-chunk')(registry)
const Block = require('prismarine-block')(registry)
const { RaycastIterator } = require('prismarine-world/src/iterators')
const { Vec3 } = require('vec3')
const { decode } = require('./protocol')

const FACES = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]]
const blocks = new Map()

function blockOf (state) {
  let b = blocks.get(state)
  if (!b) blocks.set(state, (b = Block.fromStateId(state, 0)))
  return b
}

class World {
  constructor () {
    this.minY = -64
    this.height = 384
    this.clear()
  }

  clear () {
    this.chunks = new Map()
    this.predicted = new Map()
  }

  chunk (cx, cz) {
    return this.chunks.get(cx + ',' + cz)
  }

  has (x, z) {
    return this.chunks.has((Math.floor(x) >> 4) + ',' + (Math.floor(z) >> 4))
  }

  /** Id stanu bloku albo null, gdy kawalek swiata nie jest wczytany. */
  state (x, y, z) {
    const key = x + ',' + y + ',' + z
    const guess = this.predicted.get(key)
    if (guess) return guess.state
    const c = this.chunk(x >> 4, z >> 4)
    if (!c) return null
    if (y < this.minY || y >= this.minY + this.height) return 0
    const changed = c.blocks.get(key)
    if (changed !== undefined) return changed
    if (c.column === undefined) {
      try {
        c.column = new Chunk({ minY: this.minY, worldHeight: this.height })
        c.column.load(decode('play', 'toClient', c.raw).chunkData)
      } catch {
        c.column = null
      }
    }
    return c.column ? c.column.getBlockStateId({ x: x & 15, y, z: z & 15 }) : null
  }

  // Tego ksztaltu oczekuje prismarine-physics.
  getBlock (pos) {
    const x = Math.floor(pos.x); const y = Math.floor(pos.y); const z = Math.floor(pos.z)
    const state = this.state(x, y, z)
    if (state === null) return null
    const b = Object.create(blockOf(state))
    b.position = new Vec3(x, y, z)
    return b
  }

  /** Zgadujemy wynik wlasnego klikniecia, dopoki serwer go nie potwierdzi (tak robi tez gra). */
  predict (pos, state, sequence) {
    this.predicted.set(pos.x + ',' + pos.y + ',' + pos.z, { state, sequence })
  }

  acknowledge (sequence) {
    for (const [key, p] of this.predicted) if (p.sequence <= sequence) this.predicted.delete(key)
  }

  /** Blok, na ktory patrzy gracz: { block, face, cursor } albo null. */
  look (eye, yaw, pitch, range = 4.5) {
    const ry = yaw * Math.PI / 180
    const rp = pitch * Math.PI / 180
    const dir = new Vec3(-Math.sin(ry) * Math.cos(rp), -Math.sin(rp), Math.cos(ry) * Math.cos(rp))
    const it = new RaycastIterator(eye, dir, range)
    for (let at = it.block; at; at = it.next()) {
      const block = this.getBlock(at)
      if (!block || !block.shapes.length) continue
      const hit = it.intersect(block.shapes, block.position)
      if (hit && hit.pos.distanceTo(eye) <= range) {
        return { block, face: hit.face, cursor: hit.pos.minus(block.position) }
      }
    }
    return null
  }
}

module.exports = { World, FACES, blockOf, registry }
