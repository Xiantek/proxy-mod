'use strict'
// Pamieta wszystko, co serwer powiedzial o swiecie, tak zeby w kazdej chwili
// mozna bylo pokazac to zwyklemu Minecraftowi, jakby byl tu od poczatku.
const { decode, encode, readVarInt } = require('./protocol')
const { simplify } = require('./text')
const { World } = require('./world')

/** Zbior pakietow, z ktorych kazdy nadpisuje jakies klucze. Zbedne znikaja, wiec nie rosnie bez konca. */
class Latest {
  constructor () { this.items = [] }

  add (raw, keys) {
    this.drop(keys)
    if (keys.length) this.items.push({ raw, keys: new Set(keys) })
  }

  drop (keys) {
    if (!this.items.length) return
    for (const item of this.items) for (const k of keys) item.keys.delete(k)
    this.items = this.items.filter(i => i.keys.size)
  }

  raws () { return this.items.map(i => i.raw) }
}

const toByte = degrees => (Math.floor(degrees * 256 / 360) << 24) >> 24
const step = (from, delta) => (Math.round(from * 4096) + delta) / 4096

// Pakiety, z ktorych liczy sie tylko ostatni.
const SINGLE = [
  'difficulty', 'declare_recipes', 'recipe_book_settings', 'declare_commands', 'server_data', 'playerlist_header',
  'initialize_world_border', 'world_border_center', 'world_border_lerp_size', 'world_border_size',
  'world_border_warning_delay', 'world_border_warning_reach', 'update_time', 'spawn_position',
  'set_ticking_state', 'update_view_position', 'simulation_distance', 'tags', 'custom_report_details',
  'server_links', 'abilities', 'experience', 'update_health', 'select_advancement_tab', 'camera'
]
const SINGLE_SET = new Set(SINGLE)

class State {
  constructor (onError = () => {}) {
    this.onError = onError
    this.failed = new Set()
    this.config = { round: [], raws: [], registries: new Map() }
    this.cookies = new Map()
    this.packs = new Map()
    this.reset()
  }

  reset () {
    this.login = null
    this.world = new World()
    this.single = new Map()
    this.weather = new Latest()
    this.opLevel = null
    this.recipes = []
    this.advancements = []
    this.players = new Map()
    this.teams = new Map()
    this.objectives = new Map()
    this.scores = new Map()
    this.displays = new Map()
    this.bossBars = new Map()
    this.biomes = new Latest()
    this.waypoints = new Map()
    this.maps = new Map()
    this.dialog = null
    this.self = { x: 0, y: 0, z: 0, yaw: 0, pitch: 0, onGround: false, vel: { x: 0, y: 0, z: 0 } }
    this.health = 20
    this.food = 20
    this.flying = false
    this.heldSlot = 0
    this.effects = new Map()
    this.inventory = { raws: new Latest(), slots: [], stateId: 0 }
    this.window = null
    this.cursor = null
    this.clearEntities()
    this.selfEntity = this.newEntity(null)
  }

  newEntity (spawn) {
    return { spawn, meta: new Latest(), attributes: new Latest(), equipment: new Latest(), effects: new Latest(), leash: null }
  }

  clearEntities () {
    this.entities = new Map()
    this.passengers = new Map()
  }

  get entityId () { return this.login ? this.login.entityId : -1 }
  get gamemode () { return this.login ? this.login.worldState.gamemode : 'survival' }

  /** Pojazd, w ktorym siedzi gracz, albo null. */
  get vehicle () {
    for (const [id, p] of this.passengers) if (p.list.includes(this.entityId)) return id
    return null
  }

  entity (id) {
    return id === this.entityId ? this.selfEntity : this.entities.get(id)
  }

  // ---- faza konfiguracji ----

  startConfig () {
    this.config.round = []
  }

  observeConfig (name, raw) {
    if (['registry_data', 'tags', 'feature_flags', 'custom_payload', 'custom_report_details', 'server_links'].includes(name)) {
      this.config.round.push({ name, raw })
    }
    if (name === 'registry_data') {
      try {
        const p = decode('configuration', 'toClient', raw)
        this.config.registries.set(p.id, p.entries)
      } catch (err) { this.fail('registry_data', err) }
    } else if (name === 'reset_chat') this.packs.clear()
  }

  finishConfig () {
    // Serwer, ktory przerzuca miedzy trybami, moze nie powtorzyc rejestrow. Gra zostaje wtedy przy starych.
    const has = n => this.config.round.some(p => p.name === n)
    const old = this.config.raws.filter(p => !has(p.name))
    this.config.raws = [...old, ...this.config.round].sort((a, b) => (a.name === 'tags') - (b.name === 'tags'))
    this.config.round = []
  }

  registryEntry (registry, index) {
    const list = this.config.registries.get(registry)
    const entry = list && list[index]
    return entry && { key: entry.key, value: entry.value ? simplify(entry.value) : null }
  }

  setDimension () {
    const type = this.registryEntry('minecraft:dimension_type', this.login.worldState.dimension)
    if (type && type.value) {
      this.world.minY = type.value.min_y
      this.world.height = type.value.height
    }
  }

  // ---- faza gry ----

  fail (name, err) {
    if (this.failed.has(name)) return
    this.failed.add(name)
    this.onError(name, err)
  }

  /** Zapisuje pakiet i zwraca jego tresc, jesli trzeba bylo ja odczytac. */
  observe (name, raw) {
    if (SINGLE_SET.has(name)) this.single.set(name, raw)
    const handler = this['on_' + name]
    if (!handler) return undefined
    try {
      return handler.call(this, raw)
    } catch (err) {
      this.fail(name, err)
      return undefined
    }
  }

  on_login (raw) {
    const p = decode('play', 'toClient', raw)
    this.reset()
    this.login = p
    this.single.set('update_view_distance', p.viewDistance)
    this.setDimension()
    return p
  }

  on_respawn (raw) {
    const p = decode('play', 'toClient', raw)
    const changed = p.worldState.name !== this.login.worldState.name
    this.login = { ...this.login, worldState: p.worldState }
    if (changed) {
      this.world = new World()
      this.biomes = new Latest()
      this.weather = new Latest()
      this.clearEntities()
    }
    this.setDimension()
    const keep = this.selfEntity
    this.selfEntity = this.newEntity(null)
    if (p.copyMetadata & 1) this.selfEntity.attributes = keep.attributes
    if (p.copyMetadata & 2) this.selfEntity.meta = keep.meta
    this.effects.clear()
    this.passengers.clear()
    this.window = null
    this.single.delete('camera')
    this.self.vel = { x: 0, y: 0, z: 0 }
    return p
  }

  on_update_view_distance (raw) {
    this.single.set('update_view_distance', decode('play', 'toClient', raw).viewDistance)
  }

  on_update_health (raw) {
    const p = decode('play', 'toClient', raw)
    this.health = p.health
    this.food = p.food
    return p
  }

  on_abilities (raw) {
    const p = decode('play', 'toClient', raw)
    this.flying = (p.flags & 2) !== 0
    return p
  }

  on_held_item_slot (raw) {
    const p = decode('play', 'toClient', raw)
    this.heldSlot = p.slot
    return p
  }

  on_game_state_change (raw) {
    const p = decode('play', 'toClient', raw)
    const key = { start_raining: 'rain', stop_raining: 'rain', rain_level_change: 'rainLevel', thunder_level_change: 'thunder' }[p.reason]
    if (key) this.weather.add(raw, [key])
    if (p.reason === 'change_game_mode') {
      const gamemode = ['survival', 'creative', 'adventure', 'spectator'][Math.floor(p.gameMode)]
      this.login = { ...this.login, worldState: { ...this.login.worldState, gamemode } }
    }
    return p
  }

  on_position (raw) {
    const p = decode('play', 'toClient', raw)
    const s = this.self
    const f = p.flags
    s.x = f.x ? s.x + p.x : p.x
    s.y = f.y ? s.y + p.y : p.y
    s.z = f.z ? s.z + p.z : p.z
    s.yaw = f.yaw ? s.yaw + p.yaw : p.yaw
    s.pitch = Math.max(-90, Math.min(90, f.pitch ? s.pitch + p.pitch : p.pitch))
    s.vel = { x: f.dx ? s.vel.x + p.dx : p.dx, y: f.dy ? s.vel.y + p.dy : p.dy, z: f.dz ? s.vel.z + p.dz : p.dz }
    return p
  }

  on_player_rotation (raw) {
    const p = decode('play', 'toClient', raw)
    this.self.yaw = p.relativeYaw ? this.self.yaw + p.yaw : p.yaw
    this.self.pitch = p.relativePitch ? this.self.pitch + p.pitch : p.pitch
  }

  // swiat

  on_map_chunk (raw) {
    const at = readVarInt(raw).size
    const cx = raw.readInt32BE(at)
    const cz = raw.readInt32BE(at + 4)
    this.world.chunks.set(cx + ',' + cz, { cx, cz, raw, blocks: new Map(), tiles: new Map(), light: new Latest() })
    this.biomes.drop([cx + ',' + cz])
  }

  on_unload_chunk (raw) {
    const p = decode('play', 'toClient', raw)
    const key = p.chunkX + ',' + p.chunkZ
    this.world.chunks.delete(key)
    this.biomes.drop([key])
  }

  setBlock (x, y, z, state) {
    const c = this.world.chunk(x >> 4, z >> 4)
    if (c) c.blocks.set(x + ',' + y + ',' + z, state)
  }

  on_block_change (raw) {
    const p = decode('play', 'toClient', raw)
    this.setBlock(p.location.x, p.location.y, p.location.z, p.type)
  }

  on_multi_block_change (raw) {
    const p = decode('play', 'toClient', raw)
    const at = p.chunkCoordinates
    for (const r of p.records) {
      // Stan bloku ma do 16 bitow, wiec calosc przekracza 32 bity tylko teoretycznie; >>> chroni przed znakiem.
      this.setBlock((at.x << 4) + ((r >> 8) & 15), (at.y << 4) + (r & 15), (at.z << 4) + ((r >> 4) & 15), r >>> 12)
    }
  }

  on_acknowledge_player_digging (raw) {
    this.world.acknowledge(decode('play', 'toClient', raw).sequenceId)
  }

  on_tile_entity_data (raw) {
    const { location: l } = decode('play', 'toClient', raw)
    const c = this.world.chunk(l.x >> 4, l.z >> 4)
    if (c) c.tiles.set(l.x + ',' + l.y + ',' + l.z, raw)
  }

  on_update_light (raw) {
    const p = decode('play', 'toClient', raw)
    const c = this.world.chunk(p.chunkX, p.chunkZ)
    if (!c) return
    const keys = []
    for (const [mask, kind] of [[p.skyLightMask, 's'], [p.emptySkyLightMask, 's'], [p.blockLightMask, 'b'], [p.emptyBlockLightMask, 'b']]) {
      mask.forEach((word, i) => {
        const bits = Array.isArray(word) ? (BigInt(word[0] >>> 0) << 32n) | BigInt(word[1] >>> 0) : BigInt.asUintN(64, BigInt(word))
        for (let b = 0; b < 64; b++) if ((bits >> BigInt(b)) & 1n) keys.push(kind + (i * 64 + b))
      })
    }
    c.light.add(raw, keys)
  }

  on_chunk_biomes (raw) {
    const p = decode('play', 'toClient', raw)
    this.biomes.add(raw, p.biomes.map(b => b.position.x + ',' + b.position.z))
  }

  // istoty

  on_spawn_entity (raw) {
    const p = decode('play', 'toClient', raw)
    this.entities.set(p.entityId, this.newEntity(p))
    this.passengers.delete(p.entityId)
    return p
  }

  on_entity_destroy (raw) {
    for (const id of decode('play', 'toClient', raw).entityIds) {
      this.entities.delete(id)
      this.passengers.delete(id)
    }
  }

  moveEntity (id, x, y, z, yaw, pitch) {
    const e = this.entities.get(id)
    if (!e) return
    Object.assign(e.spawn, { x, y, z })
    if (yaw !== undefined) Object.assign(e.spawn, { yaw, pitch })
  }

  relative (p, turns) {
    const e = this.entities.get(p.entityId)
    if (!e) return
    const s = e.spawn
    this.moveEntity(p.entityId, step(s.x, p.dX), step(s.y, p.dY), step(s.z, p.dZ), turns ? p.yaw : undefined, p.pitch)
  }

  on_rel_entity_move (raw) { this.relative(decode('play', 'toClient', raw), false) }
  on_entity_move_look (raw) { this.relative(decode('play', 'toClient', raw), true) }

  on_entity_look (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entities.get(p.entityId)
    if (e) Object.assign(e.spawn, { yaw: p.yaw, pitch: p.pitch })
  }

  on_entity_head_rotation (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entities.get(p.entityId)
    if (e) e.spawn.headPitch = p.headYaw
  }

  on_sync_entity_position (raw) {
    const p = decode('play', 'toClient', raw)
    this.moveEntity(p.entityId, p.x, p.y, p.z, toByte(p.yaw), toByte(p.pitch))
  }

  on_entity_teleport (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entities.get(p.entityId)
    if (!e) return
    const s = e.spawn
    const f = p.flags
    this.moveEntity(p.entityId, f.x ? s.x + p.x : p.x, f.y ? s.y + p.y : p.y, f.z ? s.z + p.z : p.z,
      f.yaw ? toByte(s.yaw * 360 / 256 + p.yaw) : toByte(p.yaw), f.pitch ? toByte(s.pitch * 360 / 256 + p.pitch) : toByte(p.pitch))
  }

  on_move_minecart (raw) {
    const p = decode('play', 'toClient', raw)
    const last = p.steps[p.steps.length - 1]
    if (last) this.moveEntity(p.entityId, last.position.x, last.position.y, last.position.z, toByte(last.yaw), toByte(last.pitch))
  }

  on_vehicle_move (raw) {
    const p = decode('play', 'toClient', raw)
    this.moveEntity(this.vehicle, p.x, p.y, p.z, toByte(p.yaw), toByte(p.pitch))
  }

  on_entity_velocity (raw) {
    const p = decode('play', 'toClient', raw)
    if (p.entityId === this.entityId) this.self.vel = { ...p.velocity }
    else if (this.entities.has(p.entityId)) this.entities.get(p.entityId).spawn.velocity = p.velocity
  }

  on_explosion (raw) {
    const k = decode('play', 'toClient', raw).playerKnockback
    if (k) for (const a of ['x', 'y', 'z']) this.self.vel[a] += k[a]
  }

  on_entity_metadata (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entity(p.entityId)
    if (e) e.meta.add(raw, p.metadata.map(m => m.key))
    return p
  }

  on_entity_update_attributes (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entity(p.entityId)
    if (e) e.attributes.add(raw, p.properties.map(a => a.key))
  }

  on_entity_equipment (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entity(p.entityId)
    if (e) e.equipment.add(raw, p.equipments.map(q => q.slot & 0x7f))
  }

  on_entity_effect (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entity(p.entityId)
    if (e) e.effects.add(raw, [p.effectId])
    if (p.entityId === this.entityId) this.effects.set(p.effectId, { id: p.effectId, amplifier: p.amplifier, duration: p.duration })
  }

  on_remove_entity_effect (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entity(p.entityId)
    if (e) e.effects.drop([p.effectId])
    if (p.entityId === this.entityId) this.effects.delete(p.effectId)
  }

  on_attach_entity (raw) {
    const p = decode('play', 'toClient', raw)
    const e = this.entities.get(p.entityId)
    if (e) e.leash = p.vehicleId > 0 ? raw : null
  }

  on_set_passengers (raw) {
    const p = decode('play', 'toClient', raw)
    if (p.passengers.length) this.passengers.set(p.entityId, { raw, list: p.passengers })
    else this.passengers.delete(p.entityId)
  }

  on_entity_status (raw) {
    const p = decode('play', 'toClient', raw)
    if (p.entityId === this.entityId && p.entityStatus >= 24 && p.entityStatus <= 28) this.opLevel = raw
  }

  // lista graczy, druzyny, tablice

  on_player_info (raw) {
    const p = decode('play', 'toClient', raw)
    for (const row of p.data) {
      let known = this.players.get(row.uuid)
      if (p.action.add_player) {
        known = known || { gamemode: 0, listed: 0, latency: 0, listPriority: 0, showHat: false }
        known.player = known.player || row.player
        this.players.set(row.uuid, known)
      }
      if (!known) continue
      if (p.action.initialize_chat) known.chatSession = row.chatSession
      if (p.action.update_game_mode) known.gamemode = row.gamemode
      if (p.action.update_listed) known.listed = row.listed
      if (p.action.update_latency) known.latency = row.latency
      if (p.action.update_display_name) known.displayName = row.displayName
      if (p.action.update_list_order) known.listPriority = row.listPriority
      if (p.action.update_hat) known.showHat = row.showHat
    }
  }

  on_player_remove (raw) {
    for (const uuid of decode('play', 'toClient', raw).players) this.players.delete(uuid)
  }

  on_teams (raw) {
    const p = decode('play', 'toClient', raw)
    const { team, mode, players, ...look } = p
    if (mode === 'add') return void this.teams.set(team, { look, players: new Set(players) })
    if (mode === 'remove') return void this.teams.delete(team)
    const known = this.teams.get(team)
    if (!known) return
    if (mode === 'change') known.look = look
    else for (const name of players) known.players[mode === 'join' ? 'add' : 'delete'](name)
  }

  on_scoreboard_objective (raw) {
    const p = decode('play', 'toClient', raw)
    if (p.action === 1) {
      this.objectives.delete(p.name)
      for (const [key, s] of this.scores) if (s.objective === p.name) this.scores.delete(key)
    } else this.objectives.set(p.name, { ...p, action: 0 })
  }

  on_scoreboard_score (raw) {
    const p = decode('play', 'toClient', raw)
    this.scores.set(p.scoreName + '\0' + p.itemName, { objective: p.scoreName, owner: p.itemName, raw })
  }

  on_reset_score (raw) {
    const p = decode('play', 'toClient', raw)
    for (const [key, s] of this.scores) {
      if (s.owner === p.entity_name && (p.objective_name == null || s.objective === p.objective_name)) this.scores.delete(key)
    }
  }

  on_scoreboard_display_objective (raw) {
    this.displays.set(decode('play', 'toClient', raw).position, raw)
  }

  on_boss_bar (raw) {
    const p = decode('play', 'toClient', raw)
    if (p.action === 1) this.bossBars.delete(p.entityUUID)
    else if (p.action === 0) this.bossBars.set(p.entityUUID, { add: raw, updates: new Latest() })
    else if (this.bossBars.has(p.entityUUID)) this.bossBars.get(p.entityUUID).updates.add(raw, [p.action])
  }

  on_tracked_waypoint (raw) {
    const p = decode('play', 'toClient', raw)
    const key = JSON.stringify(p.waypoint.uuid || p.waypoint.id)
    if (p.operation === 'untrack') this.waypoints.delete(key)
    else if (p.operation === 'track') this.waypoints.set(key, [raw])
    else if (this.waypoints.has(key)) this.waypoints.get(key)[1] = raw
  }

  on_map (raw) {
    const id = readVarInt(raw, readVarInt(raw).size).value
    const list = this.maps.get(id) || []
    list.push(raw)
    if (list.length > 64) list.shift()
    this.maps.set(id, list)
  }

  on_recipe_book_add (raw) {
    // Ostatni bajt mowi, czy to nowa ksiega, czy dopisek do starej.
    if (raw[raw.length - 1]) this.recipes = []
    this.recipes.push(raw)
  }

  on_recipe_book_remove (raw) { this.recipes.push(raw) }

  on_advancements (raw) {
    if (raw[readVarInt(raw).size]) this.advancements = []
    this.advancements.push(raw)
    if (this.advancements.length > 200) this.advancements.splice(1, 1)
  }

  on_show_dialog (raw) { this.dialog = raw }
  on_clear_dialog () { this.dialog = null }

  // ekwipunek i skrzynki

  on_open_window (raw) {
    const p = decode('play', 'toClient', raw)
    this.window = { id: p.windowId, type: p.inventoryType, title: p.windowTitle, open: raw, raws: new Latest(), slots: null, stateId: 0 }
    return p
  }

  on_close_window (raw) {
    const p = decode('play', 'toClient', raw)
    if (this.window && this.window.id === p.windowId) this.window = null
    return p
  }

  holder (windowId) {
    if (windowId === 0) return this.inventory
    return this.window && this.window.id === windowId ? this.window : null
  }

  on_window_items (raw) {
    const head = this.slotHead(raw)
    const w = this.holder(head.windowId)
    if (!w) return
    w.stateId = head.stateId
    w.raws = new Latest()
    w.raws.add(raw, ['all'])
    const p = decode('play', 'toClient', raw)
    w.slots = p.items
    this.cursor = p.carriedItem
  }

  slotHead (raw) {
    let at = readVarInt(raw).size
    const windowId = readVarInt(raw, at); at += windowId.size
    const stateId = readVarInt(raw, at); at += stateId.size
    return { windowId: windowId.value, stateId: stateId.value, at }
  }

  on_set_slot (raw) {
    const head = this.slotHead(raw)
    const w = this.holder(head.windowId)
    if (!w) return
    const slot = raw.readInt16BE(head.at)
    w.stateId = head.stateId
    w.raws.add(raw, [slot])
    if (w.slots) w.slots[slot] = decode('play', 'toClient', raw).item
  }

  on_set_player_inventory (raw) {
    const p = decode('play', 'toClient', raw)
    const i = p.slotId
    const slot = i < 9 ? 36 + i : i < 36 ? i : i < 40 ? 44 - i : 45
    this.inventory.raws.add(raw, [slot])
    this.inventory.slots[slot] = p.contents
  }

  on_set_cursor_item (raw) {
    this.inventory.raws.add(raw, ['cursor'])
    this.cursor = decode('play', 'toClient', raw).contents
  }

  on_craft_progress_bar (raw) {
    const p = decode('play', 'toClient', raw)
    if (this.window && this.window.id === p.windowId) this.window.raws.add(raw, ['property' + p.property])
  }

  on_trade_list (raw) {
    if (this.window) this.window.raws.add(raw, ['trades'])
  }

  /** Przedmiot w ekwipunku gracza: 0-8 pasek, 9-35 plecak. Dziala takze przy otwartej skrzynce. */
  item (index) {
    const w = this.window
    const fromChest = w && w.slots && w.slots.length >= 36
    const slot = index < 9 ? index + 27 : index - 9
    const item = fromChest
      ? w.slots[w.slots.length - 36 + slot]
      : this.inventory.slots[index < 9 ? 36 + index : index]
    return item && item.itemCount > 0 ? item : null
  }

  // ---- odtworzenie dla prawdziwej gry ----

  replay (teleportId) {
    const out = []
    const send = (name, params) => out.push(encode('play', 'toClient', name, params))
    const raw = r => { if (r) out.push(r) }
    const last = name => raw(this.single.get(name))
    const viewDistance = this.single.get('update_view_distance')

    send('login', { ...this.login, viewDistance })
    for (const n of ['difficulty', 'abilities']) last(n)
    send('held_item_slot', { slot: this.heldSlot })
    for (const n of ['tags', 'declare_recipes']) last(n)
    raw(this.opLevel)
    for (const n of ['declare_commands', 'recipe_book_settings']) last(n)
    this.recipes.forEach(raw)
    const s = this.self
    send('position', { teleportId, x: s.x, y: s.y, z: s.z, dx: 0, dy: 0, dz: 0, yaw: s.yaw, pitch: s.pitch, flags: {} })
    for (const n of ['server_data', 'custom_report_details', 'server_links', 'playerlist_header']) last(n)

    if (this.players.size) {
      const all = ['add_player', 'initialize_chat', 'update_game_mode', 'update_listed', 'update_latency', 'update_display_name', 'update_hat', 'update_list_order']
      send('player_info', {
        action: Object.fromEntries(all.map(a => [a, true])),
        data: [...this.players].map(([uuid, p]) => ({ uuid, ...p }))
      })
    }
    for (const n of ['initialize_world_border', 'world_border_center', 'world_border_size', 'world_border_lerp_size',
      'world_border_warning_delay', 'world_border_warning_reach', 'update_time', 'spawn_position']) last(n)
    this.weather.raws().forEach(raw)
    last('set_ticking_state')
    send('game_state_change', { reason: 'level_chunks_load_start', gameMode: 0 })
    last('update_view_position')
    last('simulation_distance')

    if (this.world.chunks.size) {
      send('chunk_batch_start')
      for (const c of this.world.chunks.values()) raw(c.raw)
      send('chunk_batch_finished', { batchSize: this.world.chunks.size })
      for (const c of this.world.chunks.values()) {
        for (const [key, type] of c.blocks) {
          const [x, y, z] = key.split(',').map(Number)
          send('block_change', { location: { x, y, z }, type })
        }
        c.tiles.forEach(raw)
        c.light.raws().forEach(raw)
      }
      this.biomes.raws().forEach(raw)
    }

    for (const e of [this.selfEntity, ...this.entities.values()]) {
      if (e.spawn) send('spawn_entity', e.spawn)
      for (const part of [e.meta, e.attributes, e.equipment, e.effects]) part.raws().forEach(raw)
    }
    for (const p of this.passengers.values()) raw(p.raw)
    for (const e of this.entities.values()) raw(e.leash)

    for (const [team, t] of this.teams) send('teams', { team, mode: 'add', ...t.look, players: [...t.players] })
    for (const o of this.objectives.values()) send('scoreboard_objective', o)
    for (const v of this.scores.values()) raw(v.raw)
    this.displays.forEach(raw)
    for (const b of this.bossBars.values()) { raw(b.add); b.updates.raws().forEach(raw) }
    for (const w of this.waypoints.values()) w.forEach(raw)
    for (const m of this.maps.values()) m.forEach(raw)

    this.inventory.raws.raws().forEach(raw)
    last('experience')
    last('update_health')
    this.advancements.forEach(raw)
    last('camera')
    if (this.window) { raw(this.window.open); this.window.raws.raws().forEach(raw) }
    raw(this.dialog)
    return out
  }
}

module.exports = { State, Latest }
