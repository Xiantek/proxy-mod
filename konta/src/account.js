'use strict'
// Jedno konto: polaczenie z serwerem, zycie bez okna i oddanie sterowania prawdziwej grze.
const { EventEmitter } = require('events')
const crypto = require('crypto')
const http = require('http')
const https = require('https')
const tls = require('tls')
const P = require('./protocol')
const { Conn } = require('./conn')
const { parseProxy, connect, resolveServer, ProxyError } = require('./proxy')
const { State } = require('./state')
const { Body } = require('./physics')
const { Vec3 } = require('vec3')
const { FACES, blockOf } = require('./world')
const { plain, clean, normalize } = require('./text')
const { Farm } = require('./farm')
const { Lobby } = require('./lobby')

const TICK = 50
const SILENCE = 30000
const OUR_TELEPORT = 0x3fffff01
const RETRY = [5, 10, 20, 40, 60]
// Bez okna wystarcza najblizsze kawalki swiata: mniej pamieci i mniej danych z proxy.
const QUIET_SETTINGS = {
  locale: 'pl_pl', viewDistance: 2, chatFlags: 0, chatColors: true, skinParts: 127,
  mainHand: 1, enableTextFiltering: false, enableServerListing: true, particleStatus: 'minimal'
}

function offlineUuid (name) {
  const h = crypto.createHash('md5').update('OfflinePlayer:' + name).digest()
  h[6] = (h[6] & 0x0f) | 0x30
  h[8] = (h[8] & 0x3f) | 0x80
  return h.toString('hex').replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5')
}

class Account extends EventEmitter {
  constructor (cfg, options = {}) {
    super()
    this.cfg = cfg
    this.packBase = options.packBase || null
    this.lines = []
    this.wanted = false
    this.status = 'stop'
    this.detail = ''
    this.attempt = 0
    this.tries = 0
    this.conn = null
    this.local = null
    this.farm = new Farm(this)
    this.lobby = new Lobby(this)
    this.clear()
  }

  clear () {
    this.state = new State((name, err) => this.log('info', `Pominięto niezrozumiały pakiet ${name}: ${err.message}`))
    this.body = null
    this.inState = this.outState = 'login'
    this.owed = new Map()
    this.waiting = []
    this.bundle = false
    this.placed = false
    this.loaded = false
    this.ready = false
    this.sequence = 0
    this.slotUpdates = 0
    this.signedChats = 0
    this.hands = { sprint: false, input: false, using: false }
    this.sent = { x: 0, y: 0, z: 0, yaw: 0, pitch: 0, onGround: false, idle: 0 }
    this.configVersion = 0
    this.uuid = null
    this.success = null
  }

  log (kind, text) {
    const line = { time: Date.now(), kind, text }
    this.lines.push(line)
    if (this.lines.length > 300) this.lines.shift()
    this.emit('line', line)
  }

  setStatus (status, detail = '') {
    this.status = status
    this.detail = detail
    this.emit('change')
  }

  // ---- laczenie ----

  start () {
    if (this.wanted) return
    this.wanted = true
    this.tries = 0
    this.connect()
  }

  stop (why = 'Zatrzymane') {
    this.wanted = false
    clearTimeout(this.retryTimer)
    this.attempt++
    this.drop(why)
    this.setStatus('stop', why === 'Zatrzymane' ? '' : why)
  }

  drop (why) {
    clearInterval(this.timer)
    clearInterval(this.watch)
    clearTimeout(this.onlineTimer)
    this.farm.pause()
    this.lobby.reset()
    const conn = this.conn
    this.conn = null
    if (conn) conn.close(why)
    const locals = [this.local, ...this.waiting].filter(Boolean)
    this.local = null
    this.waiting = []
    for (const session of locals) session.kick(why)
    this.ready = false
  }

  async connect () {
    const attempt = ++this.attempt
    clearTimeout(this.retryTimer)
    this.clear()
    this.setStatus('laczenie')
    let socket
    try {
      const proxy = parseProxy(this.cfg.proxy)
      const target = await resolveServer(this.cfg.server)
      this.log('info', `Łączę z ${this.cfg.server}` + (proxy ? ` przez proxy ${proxy.host}:${proxy.port}` : ' bez proxy'))
      socket = await connect(proxy, target.host, target.port)
      if (attempt !== this.attempt) return void socket.destroy()
      this.open(socket, target)
    } catch (err) {
      if (socket) socket.destroy()
      if (attempt !== this.attempt) return
      const message = err instanceof ProxyError ? err.message : 'Nie można połączyć się z serwerem: ' + (err.code || err.message)
      this.lost(message, /haslo proxy|Proxy wpisz|Nieznany typ|Zly adres/.test(message))
    }
  }

  open (socket, target) {
    const conn = this.conn = new Conn(socket)
    conn.on('packet', raw => {
      if (conn !== this.conn) return
      this.heard = Date.now()
      try {
        this.receive(raw)
      } catch (err) {
        this.lost('Błąd: ' + err.message)
      }
    })
    conn.on('close', reason => { if (conn === this.conn) this.lost(reason) })
    this.heard = Date.now()
    this.watch = setInterval(() => {
      if (Date.now() - this.heard > SILENCE) this.lost('Serwer przestal odpowiadac')
    }, 5000)
    conn.send(P.encode('handshaking', 'toServer', 'set_protocol', {
      protocolVersion: P.PROTOCOL, serverHost: target.host, serverPort: target.port, nextState: 2
    }))
    conn.send(P.encode('login', 'toServer', 'login_start', { username: this.cfg.nick, playerUUID: offlineUuid(this.cfg.nick) }))
    socket.resume()
  }

  lost (reason, final = false) {
    this.attempt++
    this.drop(reason)
    this.log('blad', reason)
    if (/\bban\b|zbanowan|banned|white-?list|biala lista/.test(normalize(reason))) final = true
    if (!this.wanted) return
    if (final || this.cfg.reconnect === false) {
      this.wanted = false
      return this.setStatus('stop', reason)
    }
    const wait = RETRY[Math.min(this.tries++, RETRY.length - 1)] + Math.random() * 3
    this.setStatus('czekam', `${reason} - ponowię za ${Math.round(wait)} s`)
    this.retryTimer = setTimeout(() => this.connect(), wait * 1000)
  }

  // ---- pakiety od serwera ----

  send (name, params) {
    if (this.conn) this.conn.send(P.encode(this.outState, 'toServer', name, params))
  }

  forward (raw) {
    if (this.local) this.local.send(raw)
  }

  /** Odpowiedz, ktorej serwer oczekuje. Daje ja otwarta gra, a jesli zniknie, to my. */
  answer (key, reply) {
    if (this.local) this.owed.set(key, reply)
    else reply()
  }

  receive (raw) {
    const name = P.nameOf(this.inState, 'toClient', raw)
    if (this.inState === 'login') return this.onLogin(name, raw)
    if (this.common(name, raw)) return
    if (this.inState === 'configuration') this.onConfig(name, raw)
    else this.onPlay(name, raw)
    if (this.waiting.length) this.admit()
  }

  onLogin (name, raw) {
    const p = P.decode('login', 'toClient', raw)
    switch (name) {
      case 'compress':
        this.conn.threshold = p.threshold
        break
      case 'encryption_begin':
        this.lost('Ten serwer wymaga konta premium (online-mode=true), a aplikacja obsluguje tylko konta bez logowania Microsoft', true)
        break
      case 'login_plugin_request':
        this.send('login_plugin_response', { messageId: p.messageId })
        break
      case 'cookie_request':
        this.send('cookie_response', { key: p.cookie })
        break
      case 'disconnect': {
        let reason = p.reason
        try { reason = plain(JSON.parse(p.reason)) } catch { /* zwykly tekst */ }
        this.lost('Serwer odmówił: ' + clean(reason))
        break
      }
      case 'success':
        this.uuid = p.uuid
        this.success = p
        this.send('login_acknowledged')
        this.inState = this.outState = 'configuration'
        this.send('custom_payload', { channel: 'minecraft:brand', data: P.string('vanilla') })
        this.send('settings', QUIET_SETTINGS)
        break
    }
  }

  /** Pakiety wspolne dla obu faz. Zwraca true, gdy sprawa jest zalatwiona. */
  common (name, raw) {
    const from = this.inState
    const read = () => P.decode(from, 'toClient', raw)
    switch (name) {
      case 'keep_alive':
        this.send('keep_alive', read())
        return true
      case 'cookie_request': {
        const key = read().cookie
        this.send('cookie_response', { key, value: this.state.cookies.get(key) })
        return true
      }
      case 'store_cookie': {
        const p = read()
        this.state.cookies.set(p.key, p.value)
        return true
      }
      case 'transfer': {
        // Gra polaczylaby sie z nowym adresem sama, z pominieciem proxy. Dlatego nie puszczamy tego dalej.
        const p = read()
        this.lost(`Serwer kaze przejsc na ${p.host}:${p.port}. Wpisz ten adres w ustawieniach konta`, true)
        return true
      }
      case 'disconnect':
      case 'kick_disconnect':
        this.lost('Wyrzucono: ' + (clean(plain(read().reason)) || 'bez powodu'))
        return true
      case 'ping': {
        const { id } = read()
        this.answer('ping' + id, () => this.send('pong', { id }))
        this.forward(raw)
        return true
      }
      case 'add_resource_pack': {
        const p = read()
        this.state.packs.set(p.uuid, p)
        this.answer('pack' + p.uuid, () => { for (const result of [3, 4, 0]) this.send('resource_pack_receive', { uuid: p.uuid, result }) })
        if (this.local) this.local.offerPack(p, true)
        return true
      }
      case 'remove_resource_pack': {
        const { uuid } = read()
        if (uuid) this.state.packs.delete(uuid)
        else this.state.packs.clear()
        this.forward(raw)
        return true
      }
    }
    return false
  }

  onConfig (name, raw) {
    this.state.observeConfig(name, raw)
    switch (name) {
      case 'select_known_packs':
        this.answer('known', () => this.send('select_known_packs', { packs: [] }))
        break
      case 'code_of_conduct':
        this.answer('conduct', () => this.send('accept_code_of_conduct'))
        break
      case 'show_dialog':
        this.lobby.dialog(P.decode('configuration', 'toClient', raw).dialog)
        break
      case 'finish_configuration':
        this.state.finishConfig()
        this.configVersion++
        this.inState = 'play'
        this.answer('finish', () => { this.send('finish_configuration'); this.outState = 'play' })
        break
    }
    this.forward(raw)
  }

  onPlay (name, raw) {
    const p = this.state.observe(name, raw)
    switch (name) {
      case 'bundle_delimiter':
        this.bundle = !this.bundle
        break
      case 'login':
        this.onJoin()
        break
      case 'respawn':
        this.loaded = false
        break
      case 'start_configuration':
        this.state.startConfig()
        this.inState = 'configuration'
        this.farm.pause()
        this.answer('reconfigure', () => { this.send('configuration_acknowledged'); this.outState = 'configuration' })
        break
      case 'chunk_batch_finished':
        this.answer('batch', () => this.send('chunk_batch_received', { chunksPerTick: 20 }))
        break
      case 'position':
        if (!p) break
        this.placed = true
        this.answer('teleport', () => {
          this.send('teleport_confirm', { teleportId: p.teleportId })
          this.sendPosition(true)
        })
        break
      case 'update_health':
        if (p && p.health <= 0 && !this.local) {
          this.log('info', 'Postać zginęła')
          if (this.cfg.respawn !== false) setTimeout(() => this.respawn(), 1000)
        }
        this.emit('change')
        break
      case 'window_items': case 'set_slot': case 'set_player_inventory': case 'set_cursor_item':
        this.slotUpdates++
        break
      case 'show_dialog':
        this.lobby.dialog(P.decode('play', 'toClient', raw).dialog)
        break
      case 'system_chat': case 'profileless_chat': case 'player_chat':
      case 'set_title_text': case 'set_title_subtitle': case 'action_bar':
        this.onText(name, raw)
        break
    }
    this.forward(raw)
  }

  onText (name, raw) {
    let p
    try { p = P.decode('play', 'toClient', raw) } catch { return }
    let text
    if (name === 'player_chat') {
      if (p.signature) this.countSigned()
      text = `<${plain(p.networkName)}> ` + (p.unsignedChatContent ? plain(p.unsignedChatContent) : p.plainMessage)
    } else if (name === 'profileless_chat') text = `<${plain(p.name)}> ${plain(p.message)}`
    else text = plain(p.content !== undefined ? p.content : p.text)
    text = clean(text)
    if (!text.trim()) return
    const kind = name === 'system_chat' && p.isActionBar ? 'action_bar' : name
    const inChat = !['action_bar', 'set_title_text', 'set_title_subtitle'].includes(kind)
    if (inChat) this.log('czat', text)
    this.lobby.message(text)
    this.farm.message(text, kind)
  }

  /** Serwer rozlacza, gdy nikt nie potwierdza podpisanych wiadomosci. Otwarta gra robi to sama. */
  countSigned () {
    if (!this.local && ++this.signedChats >= 64) this.flushSigned()
  }

  flushSigned () {
    if (this.signedChats) this.send('message_acknowledgement', { count: this.signedChats })
    this.signedChats = 0
  }

  onJoin () {
    this.body = new Body(this.state)
    this.placed = this.loaded = false
    this.ready = true
    this.lobby.reset()
    this.setStatus('online')
    this.log('info', 'Konto jest na serwerze')
    clearTimeout(this.onlineTimer)
    this.onlineTimer = setTimeout(() => { this.tries = 0 }, 120000)
    clearInterval(this.timer)
    let next = Date.now() + TICK
    this.timer = setInterval(() => {
      // Zegar Windows bywa niedokladny: nadrabiamy najwyzej kilka krokow.
      const now = Date.now()
      let steps = 0
      while (now >= next && steps++ < 4) { this.tick(); next += TICK }
      if (now > next + 200) next = now
    }, 25)
  }

  // ---- zycie bez okna ----

  get quiet () {
    return this.ready && !this.local && this.inState === 'play' && this.outState === 'play'
  }

  tick () {
    try {
      if (this.waiting.length) this.admit()
      if (!this.quiet || !this.placed) return
      const s = this.state
      if (!this.loaded && s.world.has(s.self.x, s.self.z)) {
        this.loaded = true
        this.send('player_loaded')
      }
      if (this.loaded && s.health > 0) {
        this.lobby.tick()
        this.farm.tick()
        if (s.vehicle === null) {
          this.body.tick()
          this.sendPosition(false)
        }
      }
      if (this.quiet) this.send('tick_end')
    } catch (err) {
      this.log('blad', 'Błąd wewnętrzny: ' + err.message)
    }
  }

  sendPosition (force) {
    const me = this.state.self
    const was = this.sent
    const flags = { onGround: me.onGround, hasHorizontalCollision: false }
    was.idle++
    const moved = force || was.idle >= 20 || (me.x - was.x) ** 2 + (me.y - was.y) ** 2 + (me.z - was.z) ** 2 > 4e-8
    const turned = force || me.yaw !== was.yaw || me.pitch !== was.pitch
    const { x, y, z, yaw, pitch } = me
    if (moved && turned) this.send('position_look', { x, y, z, yaw, pitch, flags })
    else if (moved) this.send('position', { x, y, z, flags })
    else if (turned) this.send('look', { yaw, pitch, flags })
    else if (me.onGround !== was.onGround) this.send('flying', { flags })
    if (moved) Object.assign(was, { x, y, z, idle: 0 })
    Object.assign(was, { yaw, pitch, onGround: me.onGround })
  }

  respawn () {
    if (this.quiet && this.state.health <= 0) this.send('client_command', { actionId: 'perform_respawn' })
  }

  // ---- czynnosci, z ktorych korzysta farma ----

  say (text) {
    text = text.trim()
    if (!text || !this.ready || this.outState !== 'play') return false
    if (text.startsWith('/')) {
      // Haslo z /login i /register nie trafia do dziennika.
      this.log('ja', /^\/(l|login|reg|register|changepass\w*)\b/i.test(text) ? text.split(' ')[0] + ' ***' : text)
      this.send('chat_command', { command: text.slice(1) })
    } else {
      this.log('ja', text)
      this.send('chat_message', {
        message: text.slice(0, 256), timestamp: BigInt(Date.now()), salt: 0n, offset: 0, acknowledged: Buffer.alloc(3), checksum: 0
      })
    }
    return true
  }

  select (slot) {
    if (this.state.heldSlot === slot) return
    this.state.heldSlot = slot
    this.send('held_item_slot', { slotId: slot })
  }

  look (yaw, pitch) {
    this.state.self.yaw = yaw
    this.state.self.pitch = pitch
    this.sendPosition(false)
  }

  target () {
    const me = this.state.self
    return this.state.world.look(new Vec3(me.x, me.y + 1.62, me.z), me.yaw, me.pitch)
  }

  swing () { this.send('arm_animation', { hand: 0 }) }

  useOn (hit) {
    this.send('block_place', {
      hand: 0, location: hit.block.position, direction: hit.face, cursorX: hit.cursor.x, cursorY: hit.cursor.y, cursorZ: hit.cursor.z,
      insideBlock: false, worldBorderHit: false, sequence: ++this.sequence
    })
    this.swing()
  }

  /** Stawia blok na wskazanej scianie i zwraca jego miejsce. */
  place (hit, stateId) {
    const [dx, dy, dz] = FACES[hit.face]
    const at = hit.block.position.offset(dx, dy, dz)
    this.useOn(hit)
    if (this.state.world.state(at.x, at.y, at.z) === 0) this.state.world.predict(at, stateId, this.sequence)
    return at
  }

  /** Bloki niszczone jednym uderzeniem (liscie nozycami). */
  punch (hit) {
    this.send('block_dig', { status: 0, location: hit.block.position, face: hit.face, sequence: ++this.sequence })
    this.state.world.predict(hit.block.position, 0, this.sequence)
    this.swing()
  }

  useItem () {
    const me = this.state.self
    this.send('use_item', { hand: 0, sequence: ++this.sequence, rotation: { x: me.yaw, y: me.pitch } })
  }

  release () {
    this.send('block_dig', { status: 5, location: { x: 0, y: 0, z: 0 }, face: 0, sequence: 0 })
  }

  /** Nie zgadujemy wyniku klikniecia: serwer sam odesle zmienione pola. */
  click (slot, button = 0, mode = 0) {
    const w = this.state.window || { id: 0, stateId: this.state.inventory.stateId }
    this.send('window_click', { windowId: w.id, stateId: w.stateId, slot, mouseButton: button, mode, changedSlots: [], cursorItem: undefined })
  }

  closeWindow () {
    if (!this.state.window) return
    this.send('close_window', { windowId: this.state.window.id })
    this.state.window = null
    this.refreshInventory()
  }

  /** Puste klikniecie ze starym numerem stanu: serwer odpowiada pelnym ekwipunkiem. */
  refreshInventory () {
    this.send('window_click', { windowId: 0, stateId: -1, slot: -999, mouseButton: 0, mode: 0, changedSlots: [], cursorItem: undefined })
  }

  blockName (state) { return blockOf(state).name }

  // ---- otwieranie w Minecrafcie ----

  /** Gra czeka w kolejce, az konto bedzie w stanie, ktory da sie jej pokazac. */
  admit () {
    if (!this.ready || !this.placed || this.bundle || this.inState !== 'play' || this.outState !== 'play') return
    const session = this.waiting.shift()
    if (!session) return
    if (session.configVersion !== this.configVersion) return session.kick('Konto właśnie zmieniło serwer. Wejdź jeszcze raz')
    this.farm.pause()
    this.flushSigned()
    for (const raw of this.state.replay(OUR_TELEPORT)) session.send(raw)
    this.local = session
    session.joined = true
    session.swallow = { batch: this.state.world.chunks.size > 0 }
    for (const [uuid, p] of this.state.packs) if (!session.packs.has(uuid)) session.offerPack(p, false)
    if (session.settings) this.conn.send(P.reid(session.settings, 'play', 'toServer', 'settings'))
    for (const raw of session.payloads) this.conn.send(P.reid(raw, 'play', 'toServer', 'custom_payload'))
    this.log('info', 'Otwarto konto w Minecrafcie')
    this.emit('change')
  }

  detach (session) {
    this.waiting = this.waiting.filter(s => s !== session)
    if (this.local !== session) return
    this.local = null
    if (!this.conn) return
    // Najpierw to, na co serwer czeka, potem puszczenie wszystkich przyciskow.
    const owed = [...this.owed.values()]
    this.owed.clear()
    for (const reply of owed) reply()
    if (this.outState === 'play') {
      if (this.hands.input) this.send('player_input', { inputs: {} })
      if (this.hands.sprint) this.send('entity_action', { entityId: this.state.entityId, actionId: 'stop_sprinting', jumpBoost: 0 })
      if (this.hands.using) this.release()
      this.hands = { sprint: false, input: false, using: false }
      if (this.state.window) this.closeWindow()
      else this.refreshInventory()
      this.send('settings', { ...QUIET_SETTINGS, ...(session.look || {}) })
      if (this.state.health <= 0 && this.cfg.respawn !== false) setTimeout(() => this.respawn(), 1000)
    }
    this.sent.idle = 20
    this.lobby.reset()
    this.log('info', 'Zamknięto okno, konto gra dalej w tle')
    this.emit('change')
  }

  /** Pakiet od otwartej gry: zapamietaj, co trzeba, i przekaz serwerowi. */
  fromLocal (session, raw) {
    if (session !== this.local || !this.conn) return
    const state = this.outState
    const name = P.nameOf(state, 'toServer', raw)
    const read = () => P.decode(state, 'toServer', raw)
    const me = this.state.self
    switch (name) {
      case 'keep_alive': case 'cookie_response': case 'chat_session_update':
        return
      case 'resource_pack_receive': {
        const { uuid, result } = read()
        if (session.packs.get(uuid) === 'replay') return
        // 3 i 4 to dopiero "przyjeta" i "pobrana", serwer czeka jeszcze na wynik.
        if (result !== 3 && result !== 4) this.owed.delete('pack' + uuid)
        break
      }
      case 'pong': this.owed.delete('ping' + read().id); break
      case 'settings': session.look = this.lookOf(raw, state); break
      // faza konfiguracji
      case 'select_known_packs':
        // Zawsze prosimy o pelne dane, bo z nich bedzie korzystac nastepne otwarte okno.
        this.owed.delete('known')
        return this.send('select_known_packs', { packs: [] })
      case 'accept_code_of_conduct': this.owed.delete('conduct'); break
      case 'finish_configuration':
        this.owed.delete('finish')
        this.conn.send(raw)
        this.outState = 'play'
        return
      case 'configuration_acknowledged':
        this.owed.delete('reconfigure')
        this.conn.send(raw)
        this.outState = 'configuration'
        return
      // faza gry
      case 'teleport_confirm':
        if (read().teleportId === OUR_TELEPORT) return
        this.owed.delete('teleport')
        break
      case 'chunk_batch_received':
        if (session.swallow.batch) { session.swallow.batch = false; return }
        this.owed.delete('batch')
        break
      case 'player_loaded':
        if (this.loaded) return
        this.loaded = true
        break
      case 'position': case 'position_look': case 'look': case 'flying': {
        const p = read()
        for (const k of ['x', 'y', 'z', 'yaw', 'pitch']) if (p[k] !== undefined) me[k] = p[k]
        me.onGround = p.flags.onGround
        me.vel = { x: 0, y: 0, z: 0 }
        break
      }
      case 'vehicle_move': {
        const p = read()
        this.state.moveEntity(this.state.vehicle, p.x, p.y, p.z)
        break
      }
      case 'held_item_slot': this.state.heldSlot = read().slotId; break
      case 'abilities': this.state.flying = (read().flags & 2) !== 0; break
      case 'player_input': this.hands.input = Object.values(read().inputs).some(v => v === true); break
      case 'entity_action': {
        const { actionId } = read()
        if (actionId === 'start_sprinting') this.hands.sprint = true
        if (actionId === 'stop_sprinting') this.hands.sprint = false
        break
      }
      case 'use_item': this.hands.using = true; break
      case 'block_dig': if (read().status === 5) this.hands.using = false; break
      case 'close_window': this.state.window = null; break
      case 'custom_click_action': this.state.dialog = null; break
    }
    this.conn.send(raw)
  }

  /** Z ustawien gry zostawiamy po zamknieciu okna tylko wyglad postaci i jezyk. */
  lookOf (raw, state) {
    const { locale, skinParts, mainHand } = P.decode(state, 'toServer', raw)
    return { locale, skinParts, mainHand }
  }

  // ---- paczki zasobow ----

  /** Adres paczki dla gry. Przy koncie z proxy paczka tez idzie przez to proxy. */
  packUrl (pack) {
    return this.cfg.proxy && this.packBase ? `${this.packBase}/${this.cfg.id}/${pack.uuid}` : pack.url
  }

  async fetchPack (uuid, redirects = 5, url = null) {
    const pack = this.state.packs.get(uuid)
    if (!pack) throw new Error('Nie ma takiej paczki')
    const at = new URL(url || pack.url)
    if (!/^https?:$/.test(at.protocol)) throw new Error('Zły adres paczki')
    const secure = at.protocol === 'https:'
    let socket = await connect(parseProxy(this.cfg.proxy), at.hostname, Number(at.port) || (secure ? 443 : 80))
    if (secure) {
      const raw = socket
      socket = await new Promise((resolve, reject) => {
        const t = tls.connect({ socket: raw, servername: at.hostname }, () => resolve(t))
        t.once('error', reject)
      })
    }
    const response = await new Promise((resolve, reject) => {
      const lib = secure ? https : http
      lib.get(at, { createConnection: () => socket, agent: false, headers: { 'User-Agent': 'Minecraft Java/' + P.VERSION } }, resolve).once('error', reject)
    })
    if (response.statusCode >= 300 && response.statusCode < 400 && response.headers.location && redirects > 0) {
      response.destroy()
      return this.fetchPack(uuid, redirects - 1, new URL(response.headers.location, at).href)
    }
    return response
  }

  summary () {
    const s = this.state
    const online = this.status === 'online'
    let proxy = ''
    try { const p = parseProxy(this.cfg.proxy); proxy = p ? `${p.host}:${p.port}` : '' } catch { proxy = 'zly zapis' }
    return {
      id: this.cfg.id,
      nick: this.cfg.nick,
      server: this.cfg.server,
      proxy,
      port: this.cfg.port,
      status: this.status,
      detail: this.detail,
      open: !!this.local,
      health: online ? Math.ceil(s.health) : null,
      food: online ? s.food : null,
      pos: online && this.placed ? [s.self.x, s.self.y, s.self.z].map(v => Math.floor(v)) : null,
      players: online ? s.players.size : null,
      farm: this.farm.summary()
    }
  }
}

module.exports = { Account, offlineUuid }
