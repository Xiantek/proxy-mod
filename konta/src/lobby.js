'use strict'
// Droga z ekranu logowania na wlasciwy tryb: /login, okienko z haslem i wybor trybu w lobby.
const P = require('./protocol')
const I = require('./items')
const { plain, normalize, simplify } = require('./text')

const LOGIN_WORDS = /logow|zaloguj|login|log in|hasl|password|autoryz|auth/
const PASSWORD_FIELD = /hasl|pass/
const REFUSE = /rozlacz|disconnect|anuluj|cancel|wstecz|back|wyjdz|exit|ostrzez|warning/
const SUBMIT = /zaloguj|zarejestruj|login|log in|sign in|potwierdz|zatwierdz|wejdz|wyslij|submit|^ok$/

class Lobby {
  constructor (account) {
    this.a = account
    this.reset()
  }

  reset () {
    this.busy = false
    this.note = ''
    this.clock = 0
    this.loginAt = 0
    this.logins = 0
    this.next = 0
  }

  message (text) {
    if (!this.a.cfg.password || this.a.local || this.logins >= 2 || this.loginAt) return
    if (normalize(text).includes('/login') && !this.a.farm.hasFarmItems()) this.loginAt = this.clock + 30
  }

  tick () {
    this.clock++
    if (this.loginAt && this.clock >= this.loginAt) {
      this.loginAt = 0
      this.logins++
      this.a.say('/login ' + this.a.cfg.password)
    }
    this.busy = this.chooseMode()
  }

  /** Kompas lub "wybor trybu" w pasku znaczy, ze jestesmy w lobby. */
  chooseMode () {
    const wanted = normalize(this.a.cfg.mode || '')
    if (!wanted || this.a.farm.hasFarmItems()) return false
    const { state } = this.a
    let selector = -1
    for (let i = 0; i < 9; i++) {
      const item = state.item(i)
      if (!item) continue
      if (/wybor trybu|wybierz tryb|tryby|serwery|server selector/.test(I.label(item))) { selector = i; break }
      if (selector < 0 && I.name(item) === 'compass') selector = i
    }
    if (selector < 0) return false
    this.note = 'Lobby: wybiera tryb ' + this.a.cfg.mode
    if (this.clock < this.next) return true
    const w = state.window
    if (!w || !w.slots) {
      this.a.select(selector)
      this.a.useItem()
      this.a.swing()
      this.next = this.clock + 40
      return true
    }
    const tight = s => s.replace(/[^a-z0-9]/g, '')
    const slot = w.slots.slice(0, w.slots.length - 36)
      .findIndex(it => it && it.itemCount > 0 && (I.label(it).includes(wanted) || (tight(wanted) && tight(I.label(it)).includes(tight(wanted)))))
    if (slot >= 0) {
      this.a.click(slot)
      this.a.log('info', 'Lobby: wybieram ' + this.a.cfg.mode)
      this.next = this.clock + 80
    } else {
      this.a.log('info', `Lobby: w menu nie ma trybu "${this.a.cfg.mode}"`)
      this.a.closeWindow()
      this.next = this.clock + 200
    }
    return true
  }

  /** Okienko logowania (dialog z 1.21.6+). */
  dialog (holder) {
    let d = holder.data !== undefined ? simplify(holder.data) : null
    if (!d) {
      const entry = this.a.state.registryEntry('minecraft:dialog', typeof holder.dialog === 'number' ? holder.dialog : holder)
      d = entry && entry.value
    }
    const reply = d && answerDialog(d, this.a.cfg.password)
    if (!reply || this.logins >= 2) return
    this.logins++
    const conn = this.a.conn
    setTimeout(() => {
      // Gdy okno gry jest otwarte, haslo wpisuje czlowiek.
      if (this.a.local || !conn || conn !== this.a.conn) return
      this.a.log('info', 'Wypełniam okienko logowania')
      if (reply.command) {
        if (this.a.outState === 'play') this.a.send('chat_command', { command: reply.command })
      } else conn.send(customClick(this.a.outState, reply.id, reply.payload))
      this.a.state.dialog = null
    }, 800)
  }
}

/** Co wyslac po wpisaniu hasla i kliknieciu przycisku. null, gdy to nie jest okienko logowania. */
function answerDialog (d, password) {
  if (!password) return null
  const inputs = (d.inputs || []).filter(i => /text$/.test(i.type))
  const buttons = [d.yes, d.action, ...(d.actions || []), d.no].filter(b => b && b.label !== undefined)
  const words = normalize([d.title, d.body && [].concat(d.body).map(b => b.contents), ...inputs.map(i => i.label), ...buttons.map(b => b.label)]
    .flat().map(c => plain(c)).join(' '))
  if (!inputs.length || !LOGIN_WORDS.test(words)) return null
  const button = buttons.find(b => { const t = normalize(plain(b.label)); return SUBMIT.test(t) && !REFUSE.test(t) })
  if (!button || !button.action) return null
  let secret = inputs.filter(i => PASSWORD_FIELD.test(normalize(i.key + ' ' + plain(i.label))))
  if (!secret.length) secret = [inputs[0]]
  const values = Object.fromEntries((d.inputs || []).map(i => [i.key, String(i.initial ?? '')]))
  for (const i of secret) values[i.key] = password
  const { type, template, id, additions } = button.action
  if (/dynamic\/run_command$/.test(type)) {
    return { command: template.replace(/\$\(([^)]+)\)/g, (_, k) => values[k] ?? '').replace(/^\//, '') }
  }
  if (/dynamic\/custom$/.test(type)) return { id, payload: { ...(additions || {}), ...values } }
  return null
}

function tag (value) {
  if (typeof value === 'number') return { type: Number.isInteger(value) ? 'int' : 'double', value }
  if (value && typeof value === 'object') return { type: 'compound', value: Object.fromEntries(Object.entries(value).map(([k, v]) => [k, tag(v)])) }
  return { type: 'string', value: String(value) }
}

function customClick (state, id, payload) {
  const named = P.nbt.writeUncompressed({ name: '', ...tag(payload) })
  const anonymous = Buffer.concat([named.subarray(0, 1), named.subarray(3)])
  return Buffer.concat([
    P.varInt(P.codec(state, 'toServer').ids.custom_click_action), P.string(id), P.varInt(anonymous.length), anonymous
  ])
}

module.exports = { Lobby, answerDialog, customClick }
