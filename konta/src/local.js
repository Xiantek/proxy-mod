'use strict'
// Drzwi dla prawdziwego Minecrafta: kazde konto ma swoj port na 127.0.0.1.
const net = require('net')
const P = require('./protocol')
const { Conn } = require('./conn')

class Session {
  constructor (account, socket) {
    this.account = account
    this.conn = new Conn(socket)
    this.phase = 'handshaking'
    this.settings = null
    this.look = null
    this.payloads = []
    this.packs = new Map()
    this.swallow = {}
    this.joined = false
    this.configVersion = -1
    this.conn.on('packet', raw => {
      try {
        this.receive(raw)
      } catch (err) {
        account.log('blad', 'Okno gry: ' + err.message)
        this.conn.close(err.message)
      }
    })
    this.conn.on('close', () => account.detach(this))
    // Klient, ktory sie nie przedstawi, nie moze wisiec w nieskonczonosc.
    this.timer = setTimeout(() => { if (this.phase !== 'game') this.kick('Konto nie zdążyło wejść na serwer. Spróbuj ponownie') }, 60000)
    this.timer.unref()
    socket.resume()
  }

  send (raw) { this.conn.send(raw) }

  kick (text) {
    const reason = { type: 'string', value: text }
    if (this.phase === 'login') this.send(P.encode('login', 'toClient', 'disconnect', { reason: JSON.stringify({ text }) }))
    else if (this.phase === 'configuration') this.send(P.encode('configuration', 'toClient', 'disconnect', { reason }))
    else if (this.phase === 'game') {
      // Gra moze byc akurat w dowolnej z dwoch faz, zaleznie od tego, co dostala od serwera.
      const state = this.joined && this.account.inState === 'configuration' ? 'configuration' : 'play'
      this.send(P.encode(state, 'toClient', state === 'play' ? 'kick_disconnect' : 'disconnect', { reason }))
    }
    this.conn.close(text)
  }

  offerPack (pack, live) {
    // Na paczke z przeszlosci serwer dostal juz odpowiedz, wiec odpowiedzi gry nie przekazujemy.
    this.packs.set(pack.uuid, live ? 'live' : 'replay')
    const state = this.phase === 'game' ? this.account.inState : 'configuration'
    this.send(P.encode(state, 'toClient', 'add_resource_pack', { ...pack, url: this.account.packUrl(pack) }))
  }

  receive (raw) {
    if (this.phase === 'game') {
      // Zanim konto przejmie okno, gra nic waznego nie wysyla.
      if (this.account.local === this) this.account.fromLocal(this, raw)
      return
    }
    const name = P.nameOf(this.phase, 'toServer', raw)
    this['in_' + this.phase](name, raw)
  }

  in_handshaking (name, raw) {
    if (name !== 'set_protocol') throw new Error('To nie jest Minecraft')
    const p = P.decode('handshaking', 'toServer', raw)
    if (p.nextState === 1) this.phase = 'status'
    else {
      this.phase = 'login'
      if (p.protocolVersion !== P.PROTOCOL) this.kick('Wejdź wersją ' + P.VERSION)
    }
  }

  in_status (name, raw) {
    if (name === 'ping_start') {
      const s = this.account.summary()
      const word = { online: s.open ? '§eotwarte w innym oknie' : '§agotowe, wchodź', laczenie: '§6łączy się', czekam: '§6czeka na ponowne połączenie', stop: '§cwyłączone' }[s.status]
      this.send(P.encode('status', 'toClient', 'server_info', {
        response: JSON.stringify({
          version: { name: P.VERSION, protocol: P.PROTOCOL },
          players: { max: s.players || 0, online: s.players || 0 },
          description: { text: `§f${s.nick} §7- ${word}` }
        })
      }))
    } else if (name === 'ping') this.send(P.encode('status', 'toClient', 'ping', P.decode('status', 'toServer', raw)))
  }

  in_login (name) {
    const a = this.account
    if (name === 'login_start') {
      if (!a.success) return this.kick(a.status === 'stop' ? `Konto ${a.cfg.nick} jest wyłączone. Kliknij „Uruchom” w panelu` : `Konto ${a.cfg.nick} jeszcze się łączy. Spróbuj za chwilę`)
      if (a.local || a.waiting.length) return this.kick(`Konto ${a.cfg.nick} jest już otwarte w innym oknie`)
      this.send(P.encode('login', 'toClient', 'success', a.success))
    } else if (name === 'login_acknowledged') {
      this.phase = 'configuration'
      this.configVersion = a.configVersion
      for (const p of a.state.config.raws) this.send(p.raw)
      for (const pack of a.state.packs.values()) this.offerPack(pack, false)
      this.send(P.encode('configuration', 'toClient', 'finish_configuration'))
    }
  }

  in_configuration (name, raw) {
    if (name === 'settings') {
      this.settings = raw
      this.look = this.account.lookOf(raw, 'configuration')
    } else if (name === 'custom_payload') {
      // Marke klienta serwer juz zna. Kanaly modow przekazujemy przy wejsciu.
      if (P.decode('configuration', 'toServer', raw).channel === 'minecraft:register') this.payloads.push(raw)
    } else if (name === 'finish_configuration') {
      this.phase = 'game'
      this.account.waiting.push(this)
      this.account.admit()
    }
  }
}

function listen (account, port) {
  return new Promise((resolve, reject) => {
    const server = net.createServer(socket => new Session(account, socket))
    server.once('error', reject)
    server.listen(port, '127.0.0.1', () => { server.off('error', reject); resolve(server) })
  })
}

module.exports = { listen }
