'use strict'
// Polaczenia wychodzace: bezposrednio albo przez proxy konta.
// Zasada: jesli konto ma ustawione proxy, nigdy nie laczy sie bez niego.
const net = require('net')
const dns = require('dns').promises
const { SocksClient } = require('socks')

const TIMEOUT = 10000

class ProxyError extends Error {}

/** host:port, host:port:user:haslo albo [typ://]user:haslo@host:port. Pusty tekst = brak proxy. */
function parseProxy (text) {
  let s = (text || '').trim()
  if (!s) return null
  let type = null
  const scheme = /^([a-z0-9]+):\/\//i.exec(s)
  if (scheme) {
    type = { socks5: 'socks5', socks5h: 'socks5', socks: 'socks5', socks4: 'socks4', http: 'http', https: 'http' }[scheme[1].toLowerCase()]
    if (!type) throw new ProxyError('Nieznany typ proxy: ' + scheme[1])
    s = s.slice(scheme[0].length).replace(/\/$/, '')
  }
  let user = ''
  let pass = ''
  const at = s.lastIndexOf('@')
  if (at >= 0) {
    const cred = s.slice(0, at)
    const colon = cred.indexOf(':')
    user = colon < 0 ? cred : cred.slice(0, colon)
    pass = colon < 0 ? '' : cred.slice(colon + 1)
    s = s.slice(at + 1)
    if (scheme) {
      try { user = decodeURIComponent(user); pass = decodeURIComponent(pass) } catch { /* zwykly znak % w hasle */ }
    }
  }
  const parts = s.split(':')
  if (at < 0 && parts.length >= 4) {
    user = parts[2]
    pass = parts.slice(3).join(':')
    parts.length = 2
  }
  const port = Number(parts[1])
  if (parts.length !== 2 || !/^[A-Za-z0-9.-]+$/.test(parts[0]) || !Number.isInteger(port) || port < 1 || port > 65535) {
    throw new ProxyError('Proxy wpisz jako IP:PORT:LOGIN:HASŁO')
  }
  return { type, host: parts[0], port, user, pass }
}

function tcp (host, port) {
  return new Promise((resolve, reject) => {
    const socket = net.connect({ host, port })
    const timer = setTimeout(() => socket.destroy(new Error('Brak odpowiedzi')), TIMEOUT)
    socket.once('connect', () => { clearTimeout(timer); socket.off('error', reject); resolve(socket) })
    socket.once('error', err => { clearTimeout(timer); reject(err) })
  })
}

async function viaSocks (proxy, version, host, port) {
  const options = {
    proxy: { host: proxy.host, port: proxy.port, type: version },
    command: 'connect',
    destination: { host, port },
    timeout: TIMEOUT
  }
  if (proxy.user) {
    options.proxy.userId = proxy.user
    options.proxy.password = proxy.pass
  }
  return (await SocksClient.createConnection(options)).socket
}

async function viaHttp (proxy, host, port) {
  const socket = await tcp(proxy.host, proxy.port)
  const target = `${host}:${port}`
  let head = `CONNECT ${target} HTTP/1.1\r\nHost: ${target}\r\n`
  if (proxy.user) head += 'Proxy-Authorization: Basic ' + Buffer.from(`${proxy.user}:${proxy.pass}`).toString('base64') + '\r\n'
  return new Promise((resolve, reject) => {
    let got = Buffer.alloc(0)
    const fail = msg => { cleanup(); socket.destroy(); reject(new ProxyError(msg)) }
    const timer = setTimeout(() => fail('Proxy nie odpowiada'), TIMEOUT)
    const onError = err => fail('Proxy zerwało połączenie: ' + err.message)
    const onClose = () => fail('Proxy zerwało połączenie')
    const onData = chunk => {
      got = Buffer.concat([got, chunk])
      const end = got.indexOf('\r\n\r\n')
      if (end < 0) {
        if (got.length > 16384) fail('Proxy odpowiedzialo niezrozumiale')
        return
      }
      const status = Number((/^HTTP\/1\.[01] (\d{3})/.exec(got.toString('latin1', 0, 20)) || [])[1])
      if (status === 407) return fail('Zły login lub hasło proxy')
      if (status !== 200) return fail('Proxy odmówiło połączenia z serwerem' + (status ? ` (${status})` : ''))
      cleanup()
      const rest = got.subarray(end + 4)
      if (rest.length) socket.unshift(rest)
      resolve(socket)
    }
    function cleanup () {
      clearTimeout(timer)
      socket.off('data', onData); socket.off('error', onError); socket.off('close', onClose)
    }
    socket.on('data', onData); socket.on('error', onError); socket.on('close', onClose)
    socket.write(head + '\r\n')
  })
}

function socksMessage (err) {
  const m = String(err.message)
  if (/auth/i.test(m)) return 'Zły login lub hasło proxy'
  if (/ECONNREFUSED|EHOSTUNREACH|ENETUNREACH|ENOTFOUND|EAI_AGAIN/.test(m)) return 'Nie można połączyć się z proxy'
  if (/timed out/i.test(m)) return 'Proxy nie odpowiada'
  if (/rejected|Failure|HostUnreachable|NetworkUnreachable|NotAllowed/i.test(m)) return 'Proxy odmówiło połączenia z serwerem'
  return 'Błąd proxy: ' + m
}

const knownTypes = new Map()

/** Laczy z host:port. Bez podanego typu probuje SOCKS5, a potem HTTP, i zapamietuje, co zadzialalo. */
async function connect (proxy, host, port) {
  if (!proxy) return tcp(host, port)
  const key = `${proxy.host}:${proxy.port}`
  const type = proxy.type || knownTypes.get(key)
  if (type === 'http') return viaHttp(proxy, host, port)
  try {
    const socket = await viaSocks(proxy, type === 'socks4' ? 4 : 5, host, port)
    if (!type) knownTypes.set(key, 'socks5')
    return socket
  } catch (err) {
    const message = socksMessage(err)
    // Zle haslo albo brak proxy pod adresem: drugi typ nic nie zmieni.
    if (type || /haslo|Nie mozna/.test(message)) throw new ProxyError(message)
    try {
      const socket = await viaHttp(proxy, host, port)
      knownTypes.set(key, 'http')
      return socket
    } catch (second) {
      throw new ProxyError(/haslo/.test(second.message) ? second.message : message)
    }
  }
}

/** Adres serwera tak, jak rozumie go gra: port z tekstu, inaczej rekord SRV, inaczej 25565. */
async function resolveServer (text) {
  const m = /^\s*([^\s:]+)(?::(\d+))?\s*$/.exec(text || '')
  if (!m) throw new Error('Zły adres serwera')
  const host = m[1]
  if (m[2]) return { host, port: Number(m[2]) }
  if (!net.isIP(host)) {
    try {
      const [srv] = await dns.resolveSrv('_minecraft._tcp.' + host)
      if (srv) return { host: srv.name, port: srv.port }
    } catch { /* wiekszosc serwerow nie ma rekordu SRV */ }
  }
  return { host, port: 25565 }
}

module.exports = { parseProxy, connect, resolveServer, ProxyError }
