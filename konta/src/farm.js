'use strict'
// Farma jablek dla konta bez okna. Zasady dzialania przeniesione z moda Apple Bot 4.2
// (autor: bkubiakdev, licencja MIT). Roznica: klikniecia w ekwipunku czekaja na odpowiedz serwera.
const I = require('./items')
const { mcData } = require('./protocol')
const { normalize } = require('./text')

const DEFAULTS = {
  on: false,
  mode: 'farma', // farma | sprzedaz
  turbo: true,
  delay: 2,
  autoStop: true,
  eat: true,
  hunger: 14,
  repair: 1, // 0 nic, 1 komenda, 2 nozyce z zelaza
  repairCommand: '/repair',
  dump: false,
  dumpCycles: 1000,
  restock: false,
  applesRight: true,
  sellAlong: false,
  sellCommand: '/ah wystaw 4500',
  sellOnSale: true,
  sellRetry: 15,
  merge: true,
  pauseEvery: 0,
  pauseSeconds: 0
}

const STOPPED = Symbol('zatrzymane')
const CONTAINER = /chest|barrel|shulker/

class Farm {
  constructor (account) {
    this.a = account
    this.clock = 0
    this.job = null
    this.settle = 0
    this.note = ''
    this.stats = { cycles: 0, apples: 0, sold: 0, ticks: 0 }
    this.resetMarket()
  }

  get cfg () {
    this.a.cfg.farm = { ...DEFAULTS, ...this.a.cfg.farm }
    return this.a.cfg.farm
  }

  resetMarket () {
    this.market = { full: false, waiting: false, free: 0, readyAt: 0, titleAt: 0, saleAt: 0 }
  }

  summary () {
    return { on: this.cfg.on, mode: this.cfg.mode, note: this.cfg.on ? this.note : this.note && `zatrzymana, ${this.note}`, ...this.stats }
  }

  // ---- praca w krokach gry ----

  tick () {
    this.clock++
    if (!this.cfg.on) return this.pause()
    if (this.a.lobby.busy) { this.note = this.a.lobby.note; return this.pause() }
    if (this.job && this.job.mode !== this.cfg.mode) this.pause()
    if (!this.job) {
      // Po wejsciu albo zamknieciu okna dajemy swiatu chwile na wczytanie.
      if (++this.settle < 40) return
      this.begin()
    }
    this.stats.ticks++
    const step = this.job.step
    this.job.step = null
    if (step) step()
  }

  pause () {
    this.settle = 0
    if (!this.job) return
    const job = this.job
    this.job = null
    job.stopped = true
    if (job.step) job.step()
  }

  begin () {
    const job = this.job = { step: null, stopped: false, mode: this.cfg.mode }
    this.angle = { yaw: this.a.state.self.yaw, pitch: this.a.state.self.pitch }
    this.applesBefore = null
    this.fails = 0
    this.emptyChest = false
    this.nextDump = this.nextRestock = this.repairAt = 0
    this.sinceDump = 0
    this.leafSlot = 1
    if (this.a.state.window) this.a.closeWindow()
    const work = this.cfg.mode === 'sprzedaz' ? this.selling() : this.farming()
    work.catch(err => {
      if (err === STOPPED) return
      this.a.log('blad', 'Farma: ' + err.message)
      if (this.job === job) this.job = null
    })
  }

  /** Wylacza farme na dobre: czeka na ponowne wlaczenie w panelu. */
  halt (why) {
    this.note = why
    this.cfg.on = false
    this.a.log('farma', 'Farma zatrzymana: ' + why)
    this.a.emit('save')
    this.a.emit('change')
    throw STOPPED
  }

  wait (ticks = 1) {
    const job = this.job
    if (!job || job.stopped) return Promise.reject(STOPPED)
    return new Promise((resolve, reject) => {
      const step = () => {
        if (job.stopped) return reject(STOPPED)
        if (--ticks <= 0) return resolve()
        job.step = step
      }
      job.step = step
    })
  }

  async until (test, ticks) {
    for (let i = 0; i < ticks; i++) {
      if (test()) return true
      await this.wait()
    }
    return test()
  }

  async click (slot, button, mode) {
    const before = this.a.slotUpdates
    this.a.click(slot, button, mode)
    await this.until(() => this.a.slotUpdates > before, 20)
    await this.wait()
  }

  // ---- ekwipunek ----

  item (i) { return this.a.state.item(i) }

  sum (test, from = 0) {
    let stacks = 0
    let count = 0
    for (let i = from; i < 36; i++) {
      const it = this.item(i)
      if (it && test(it)) { stacks++; count += it.itemCount }
    }
    return { stacks, count }
  }

  find (test, from, to) {
    for (let i = from; i < to; i++) {
      const it = this.item(i)
      if (it && test(it)) return i
    }
    return -1
  }

  empty () {
    let n = 0
    for (let i = 0; i < 36; i++) if (!this.item(i)) n++
    return n
  }

  /** Pierwszy slot paska na liscie: slot 0 to nozyce, slot 1 jedzenie. */
  get firstLeaf () { return this.cfg.eat ? 2 : 1 }

  hasFarmItems () {
    return this.find(i => I.isShears(i) || I.isApple(i) || I.isLeaves(i), 0, 36) >= 0
  }

  countApples () {
    if (this.a.state.window) { this.applesBefore = null; return }
    const now = this.sum(I.isApple).count
    if (this.applesBefore !== null && now > this.applesBefore) this.stats.apples += now - this.applesBefore
    this.applesBefore = now
  }

  // ---- farma ----

  async farming () {
    let noShears = 0
    while (true) {
      await this.wait()
      this.countApples()
      if (!this.a.state.inventory.slots.length) { this.note = 'Czekam na ekwipunek'; continue }
      // Puste konto to zwykle lobby albo kolejka: farma ma poczekac, a nie wylaczyc sie na dobre.
      if (!this.hasFarmItems() && this.sum(I.isIron).count < 2) {
        this.note = 'Czekam: konto nie ma nożyc ani liści (lobby albo pusty ekwipunek)'
        await this.wait(20)
        continue
      }
      if (await this.eat()) continue
      const shears = await this.shears()
      if (shears === 'brak') {
        this.note = 'Brak nożyc w slocie 1'
        if (++noShears >= 10 && this.cfg.autoStop) this.halt('brak nożyc')
        await this.wait(10)
        continue
      }
      noShears = 0
      if (shears === 'czekaj' || await this.supply()) continue
      await this.cycle()
    }
  }

  async eat () {
    if (!this.cfg.eat || this.a.state.food > this.cfg.hunger) return false
    const slot = this.find(I.isFood, 0, 9)
    if (slot < 0) return false
    const before = this.a.state.food
    this.note = 'Je'
    this.a.select(slot)
    await this.wait()
    this.a.useItem()
    await this.until(() => this.a.state.food > before, 45)
    this.a.release()
    this.a.select(0)
    await this.wait(2)
    return true
  }

  async shears () {
    const held = this.item(0)
    if (!held || !I.isShears(held)) {
      const at = this.find(I.isShears, 1, 36)
      if (at >= 0) {
        await this.click(at < 9 ? 36 + at : at, 0, 2)
        return 'czekaj'
      }
      if (this.cfg.repair === 2) {
        if (this.sum(I.isIron).count >= 2) { await this.craft(); return 'czekaj' }
        if (this.cfg.restock && this.clock >= this.nextRestock) { await this.restock(); return 'czekaj' }
      }
      return 'brak'
    }
    const wear = I.wear(held)
    if (this.cfg.repair === 1 && wear && (wear.used > wear.max / 2 || wear.left <= 25)) {
      if (this.clock >= this.repairAt) {
        this.a.select(0)
        await this.wait()
        this.a.say('/' + this.cfg.repairCommand.replace(/^\//, ''))
        this.repairAt = this.clock + 60
        await this.wait(3)
        return 'czekaj'
      }
      if (wear.left <= 3) { this.note = 'Nożyce prawie zepsute, czekam na naprawę'; return 'czekaj' }
    }
    return 'ok'
  }

  /** Dwa zelaza po skosie w siatce 2x2 daja nozyce. */
  async craft () {
    const i = this.find(it => I.isIron(it) && it.itemCount >= 2, 0, 36)
    if (i < 0) return
    this.note = 'Robi nożyce'
    const iron = i < 9 ? 36 + i : i
    await this.click(iron, 0, 0)
    await this.click(2, 1, 0)
    await this.click(3, 1, 0)
    if (this.holding()) await this.click(iron, 0, 0)
    await this.click(0, 0, 0)
    if (this.holding()) await this.click(36, 0, 0)
    if (this.holding()) await this.click(this.freeSlot(), 0, 0)
    // Gdyby cos zostalo w siatce, wraca do plecaka.
    for (const slot of [1, 2, 3, 4]) {
      const left = this.a.state.inventory.slots[slot]
      if (left && left.itemCount > 0) await this.click(slot, 0, 1)
    }
  }

  holding () {
    const c = this.a.state.cursor
    return !!c && c.itemCount > 0
  }

  freeSlot () {
    for (let i = 9; i < 36; i++) if (!this.item(i)) return i
    for (let i = 1; i < 9; i++) if (!this.item(i)) return 36 + i
    return 9
  }

  /** Sprzedaz, skrzynki i liscie w pasku. Zwraca true, gdy cos zrobiono i trzeba sprawdzic wszystko od nowa. */
  async supply () {
    const c = this.cfg
    if (c.sellAlong && this.canList() && await this.sellFromInventory()) return true
    if (c.dump) {
      const crowded = this.clock >= this.nextDump && this.empty() <= 2 && this.sum(I.isApple).count >= 32
      if (crowded || (this.sinceDump >= c.dumpCycles && this.sum(I.isApple).count > 0)) {
        await this.dump()
        return true
      }
    }
    await this.refill()
    const leaves = this.sum(I.isLeaves)
    if (c.restock && !this.emptyChest && this.clock >= this.nextRestock) {
      const iron = c.repair === 2 && this.sum(I.isIron).count < 2
      if (leaves.count <= 64 || iron) { await this.restock(); return true }
    }
    if (!leaves.count) {
      if (c.autoStop && (!c.restock || this.emptyChest)) this.halt('brak liści')
      this.note = 'Brak liści'
      this.emptyChest = false
      await this.wait(40)
      return true
    }
    this.emptyChest = false
    return false
  }

  async refill () {
    for (let slot = this.firstLeaf; slot < 9; slot++) {
      if (this.item(slot)) continue
      const from = this.find(I.isLeaves, 9, 36)
      if (from < 0) return
      await this.click(from, slot, 2)
    }
  }

  nextLeafSlot () {
    const first = this.firstLeaf
    const n = 9 - first
    for (let i = 1; i <= n; i++) {
      const slot = first + (((this.leafSlot - first + i) % n) + n) % n
      if (I.isLeaves(this.item(slot))) return (this.leafSlot = slot)
    }
    return this.find(I.isLeaves, 1, 9)
  }

  async cycle () {
    const { a, cfg } = this
    if (!a.state.self.onGround) { this.note = 'Postać nie stoi na ziemi'; return this.wait(5) }
    const slot = this.nextLeafSlot()
    let hit = a.target()
    if (!hit) { this.note = 'Postać nie patrzy na żaden blok. Otwórz konto i wyceluj'; return this.wait(20) }
    if (CONTAINER.test(hit.block.name)) { this.note = 'Postać patrzy na skrzynkę. Otwórz konto i wyceluj w miejsce na liście'; return this.wait(20) }
    if (!hit.block.name.includes('leaves')) {
      if (slot < 0) return
      a.select(slot)
      if (!cfg.turbo) await this.wait(cfg.delay)
      const block = mcData.blocksByName[I.name(this.item(slot))]
      if (!block) return
      a.place(hit, block.defaultState)
      await this.wait(cfg.delay)
      a.select(0)
      if (!cfg.turbo) await this.wait(cfg.delay)
      hit = a.target()
      if (!hit || !hit.block.name.includes('leaves')) {
        if (++this.fails >= 20) this.note = 'Serwer nie pozwala tu stawiać liści'
        return
      }
    }
    a.select(0)
    a.punch(hit)
    if (this.fails < 20) this.note = 'Farmi'
    else if (hit) this.note = 'Serwer nie pozwala tu stawiać liści'
    this.fails = 0
    this.stats.cycles++
    this.sinceDump++
    await this.wait(Math.max(0, cfg.delay - 1))
    if (this.stats.cycles % 200 === 0) await this.wait(8)
    if (cfg.pauseEvery > 0 && cfg.pauseSeconds > 0 && this.stats.cycles % cfg.pauseEvery === 0) {
      this.note = `Przerwa ${cfg.pauseSeconds} s`
      await this.wait(cfg.pauseSeconds * 20)
    }
  }

  // ---- skrzynki ----

  /** Obraca postac, otwiera skrzynke i oddaje ja funkcji. Kat farmienia wraca zawsze. */
  async withChest (turn, use) {
    const { yaw, pitch } = this.angle
    try {
      if (turn) { this.a.look(yaw + turn, pitch); await this.wait(3) }
      const hit = this.a.target()
      if (!hit || !CONTAINER.test(hit.block.name)) { this.a.log('farma', 'Nie ma skrzynki tam, gdzie powinna być'); return false }
      this.a.useOn(hit)
      if (!await this.until(() => this.a.state.window && this.a.state.window.slots, 60)) return false
      await this.wait(2)
      await use(this.a.state.window)
      return true
    } finally {
      if (this.job && !this.job.stopped) {
        this.a.closeWindow()
        this.a.look(yaw, pitch)
        await this.wait(6)
      }
    }
  }

  chestItems (w) { return w.slots.slice(0, w.slots.length - 36).map(i => i && i.itemCount > 0 ? i : null) }

  /** Przenosi z shiftem do 6 pol naraz i czeka, az serwer pokaze skutek. */
  async move (slots) {
    const before = this.a.slotUpdates
    for (const slot of slots.slice(0, 6)) this.a.click(slot, 0, 1)
    await this.until(() => this.a.slotUpdates > before, 20)
    await this.wait(2)
  }

  async dump () {
    this.note = 'Odkłada jabłka do skrzynki'
    this.sinceDump = 0
    this.nextDump = this.clock + 360
    await this.withChest(this.cfg.applesRight ? 90 : -90, async w => {
      for (let pass = 0; pass < 10 && this.a.state.window === w; pass++) {
        const room = this.chestItems(w).some(i => !i || (I.isApple(i) && i.itemCount < 64))
        if (!room) {
          this.nextDump = this.clock + 600
          this.a.log('farma', 'Skrzynka na jabłka jest pełna')
          return
        }
        const start = w.slots.length - 36
        const apples = []
        for (let i = start; i < w.slots.length; i++) if (w.slots[i] && w.slots[i].itemCount > 0 && I.isApple(w.slots[i])) apples.push(i)
        if (!apples.length) return
        await this.move(apples)
      }
    })
    this.applesBefore = null
  }

  async restock () {
    this.note = 'Bierze liście ze skrzynki'
    this.nextRestock = this.clock + 240
    await this.withChest(this.cfg.applesRight ? -90 : 90, async w => {
      for (let pass = 0; pass < 12 && this.a.state.window === w; pass++) {
        const wantLeaves = Math.min(16 - this.sum(I.isLeaves).stacks, this.empty() - 2)
        const wantIron = this.cfg.repair === 2 && this.sum(I.isIron).count < 64 && this.empty() > 0
        const chest = this.chestItems(w)
        const pick = []
        chest.forEach((it, i) => { if (it && I.isLeaves(it) && pick.length < wantLeaves) pick.push(i) })
        if (wantIron) { const i = chest.findIndex(it => it && I.isIron(it)); if (i >= 0) pick.unshift(i) }
        if (!pick.length) return
        await this.move(pick)
      }
    })
    this.emptyChest = this.sum(I.isLeaves).count === 0
  }

  // ---- rynek ----

  canList () {
    const m = this.market
    return this.clock >= m.readyAt && !(this.cfg.sellOnSale && m.waiting)
  }

  async list (slot) {
    this.a.select(slot)
    await this.wait(2)
    this.a.say('/' + this.cfg.sellCommand.replace(/^\//, ''))
    const m = this.market
    if (this.cfg.sellOnSale && m.full) {
      m.free = Math.max(0, m.free - 1)
      if (!m.free) m.waiting = true
    }
    m.readyAt = this.clock + 55
    await this.wait(5)
    this.a.select(0)
  }

  async sellFromInventory () {
    const full = it => I.isApple(it) && it.itemCount === 64
    const slot = this.find(full, 0, 9)
    if (slot >= 0) { this.note = 'Wystawia jabłka'; await this.list(slot); return true }
    const pack = this.find(full, 9, 36)
    if (pack < 0) return false
    let to = 8
    for (let i = this.cfg.mode === 'sprzedaz' ? 0 : this.firstLeaf; i < 9; i++) if (!this.item(i)) { to = i; break }
    await this.click(pack, to, 2)
    return true
  }

  async selling () {
    while (true) {
      await this.wait()
      const m = this.market
      if (this.cfg.sellOnSale && m.waiting) { this.note = 'Rynek pełny, czeka aż ktoś kupi'; continue }
      if (this.clock < m.readyAt) { if (m.full) this.note = 'Rynek pełny, spróbuje za chwilę'; continue }
      if (await this.sellFromInventory()) continue
      const hit = this.a.target()
      if (!hit || !CONTAINER.test(hit.block.name)) {
        this.note = 'Otwórz konto i wyceluj w skrzynkę z jabłkami'
        await this.wait(40)
        continue
      }
      this.note = 'Bierze jabłka ze skrzynki'
      let moved = 0
      await this.withChest(0, async w => {
        while (moved < 9 && this.empty() > 0 && this.a.state.window === w) {
          const chest = this.chestItems(w)
          const pick = test => chest.map((it, i) => it && I.isApple(it) && test(it.itemCount) ? i : -1).filter(i => i >= 0)
          let slots = pick(n => n === 64)
          if (!slots.length && this.cfg.merge && !moved) {
            const partial = pick(n => n < 64)
            const have = this.sum(it => I.isApple(it) && it.itemCount < 64).count
            if (partial.reduce((s, i) => s + chest[i].itemCount, have) >= 64) slots = partial
          }
          slots = slots.slice(0, Math.min(6, 9 - moved, this.empty()))
          if (!slots.length) return
          moved += slots.length
          await this.move(slots)
        }
      })
      if (!moved) {
        this.note = 'W skrzynce nie ma pełnego staka jabłek, sprawdzi za 15 s'
        await this.wait(300)
      }
    }
  }

  /** Komunikaty serwera o rynku. */
  message (text, kind) {
    if (!this.cfg.on || (this.cfg.mode !== 'sprzedaz' && !this.cfg.sellAlong)) return
    if (kind === 'player_chat' || kind === 'profileless_chat') return
    const t = normalize(text)
    const has = (...words) => words.some(w => t.includes(w))
    const m = this.market
    const market = has('market', 'aukcj', 'rynk', 'rynek')
    if (kind === 'set_title_text' || kind === 'set_title_subtitle') {
      if (market) m.titleAt = Date.now()
      if ((has('przedmiot') && has('kupiony', 'sprzedany', 'kupil')) ||
        (Date.now() - m.titleAt < 4000 && has('kupion', 'sprzedan', 'kupil', 'sold', 'bought'))) this.sale()
    } else if (has('limit') && market) {
      m.full = true
      if (this.cfg.sellOnSale) { m.waiting = true; m.free = 0 } else m.readyAt = this.clock + this.cfg.sellRetry * 20
    } else if (has('wystawil', 'wystawiono') && market) {
      this.stats.sold++
    } else if (has('odczekaj') && has('komend')) {
      m.readyAt = Math.max(m.readyAt, this.clock + 40)
      if (this.cfg.sellOnSale && m.full && m.waiting) { m.free = Math.max(1, m.free); m.waiting = false }
    } else if ((has('przedmiot') && has('kupiony', 'sprzedany')) ||
      (has('kupil', 'sprzedal', 'sprzedano') && (market || has('jablk', 'apple') || text.includes('$')))) this.sale()
  }

  sale () {
    const m = this.market
    if (Date.now() - m.saleAt < 250) return
    m.saleAt = Date.now()
    m.free = Math.min(16, m.free + 1)
    m.waiting = false
    m.readyAt = Math.min(Math.max(m.readyAt, this.clock + 12), this.clock + 55)
  }
}

module.exports = { Farm, DEFAULTS }
