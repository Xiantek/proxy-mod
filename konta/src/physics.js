'use strict'
// Spadanie, woda i odrzut dla konta bez okna. Bez tego postac wisialaby w powietrzu
// i serwer wyrzucalby ja za latanie.
const { Physics, PlayerState } = require('prismarine-physics')
const { Vec3 } = require('vec3')
const { registry } = require('./world')

const STILL = { forward: false, back: false, left: false, right: false, jump: false, sprint: false, sneak: false }

class Body {
  constructor (state) {
    this.state = state
    this.physics = Physics(registry, { getBlock: pos => state.world.getBlock(pos) })
    this.extra = {}
  }

  tick () {
    const s = this.state
    const me = s.self
    if (s.health <= 0 || s.flying || s.gamemode === 'spectator' || !s.world.has(me.x, me.z)) return
    const bot = {
      version: '1.21.11',
      jumpTicks: 0,
      jumpQueued: false,
      fireworkRocketDuration: 0,
      inventory: { slots: [] },
      entity: {
        position: new Vec3(me.x, me.y, me.z),
        velocity: new Vec3(me.vel.x, me.vel.y, me.vel.z),
        onGround: me.onGround,
        isInWater: false,
        isInLava: false,
        isInWeb: false,
        isCollidedHorizontally: false,
        isCollidedVertically: false,
        elytraFlying: false,
        attributes: {},
        effects: Object.fromEntries(s.effects),
        yaw: 0,
        pitch: 0,
        ...this.extra
      }
    }
    const next = new PlayerState(bot, STILL)
    this.physics.simulatePlayer(next, { getBlock: pos => s.world.getBlock(pos) })
    const { x, y, z } = next.pos
    if (![x, y, z].every(Number.isFinite)) return
    Object.assign(me, { x, y, z, onGround: next.onGround, vel: { x: next.vel.x, y: next.vel.y, z: next.vel.z } })
    this.extra = { isInWater: next.isInWater, isInLava: next.isInLava, isInWeb: next.isInWeb, isCollidedHorizontally: next.isCollidedHorizontally }
  }
}

module.exports = { Body }
