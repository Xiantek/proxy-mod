'use strict'
// Ramki i kompresja na jednym gniezdzie TCP.
const { EventEmitter } = require('events')
const zlib = require('zlib')
const { readVarInt, varInt } = require('./protocol')

const MAX_FRAME = 1 << 21
const MAX_INFLATED = 1 << 23

class Conn extends EventEmitter {
  constructor (socket) {
    super()
    this.socket = socket
    this.threshold = -1
    this.buffer = Buffer.alloc(0)
    this.closed = false
    socket.setNoDelay(true)
    socket.on('data', chunk => this._data(chunk))
    socket.on('error', err => this.close(err.message))
    socket.on('close', () => this.close('Połączenie zostało zamknięte'))
    socket.on('end', () => this.close('Połączenie zostało zamknięte'))
  }

  _data (chunk) {
    if (this.closed) return
    this.buffer = this.buffer.length ? Buffer.concat([this.buffer, chunk]) : chunk
    try {
      while (!this.closed) {
        const len = readVarInt(this.buffer)
        if (!len) break
        if (len.value < 0 || len.value > MAX_FRAME) throw new Error('Nieprawidłowa ramka')
        const end = len.size + len.value
        if (this.buffer.length < end) break
        let frame = this.buffer.subarray(len.size, end)
        this.buffer = this.buffer.subarray(end)
        if (this.threshold >= 0) {
          const size = readVarInt(frame)
          frame = frame.subarray(size.size)
          if (size.value > MAX_INFLATED) throw new Error('Zbyt duży pakiet')
          if (size.value) frame = zlib.inflateSync(frame, { maxOutputLength: MAX_INFLATED })
        }
        // Kopia, bo pakiet moze zyc dlugo, a wycinek trzymalby caly bufor.
        if (frame.length) this.emit('packet', Buffer.from(frame))
      }
    } catch (err) {
      this.close('Błąd danych: ' + err.message)
    }
  }

  send (raw) {
    if (this.closed || !this.socket.writable) return
    let data = raw
    if (this.threshold >= 0) {
      data = raw.length >= this.threshold
        ? Buffer.concat([varInt(raw.length), zlib.deflateSync(raw)])
        : Buffer.concat([Buffer.from([0]), raw])
    }
    this.socket.write(Buffer.concat([varInt(data.length), data]))
  }

  /** Zamyka, ale najpierw wysyla to, co juz jest w kolejce. */
  close (reason) {
    if (this.closed) return
    this.closed = true
    this.socket.end()
    setTimeout(() => this.socket.destroy(), 1000).unref()
    this.emit('close', reason)
  }
}

module.exports = { Conn }
