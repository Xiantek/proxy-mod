'use strict'
// Kodowanie pakietow Minecrafta 1.21.11. Pakiety zostaja w surowych bajtach
// tak dlugo, jak sie da: blad w opisie jednego przedmiotu nie moze zerwac gry.
const { ProtoDefCompiler } = require('protodef').Compiler
const nbt = require('prismarine-nbt')
const compilerTypes = require('minecraft-protocol/src/datatypes/compiler-minecraft')
const mcData = require('minecraft-data')('1.21.11')

const VERSION = '1.21.11'
const PROTOCOL = mcData.version.version

const codecs = {}
function codec (state, dir) {
  const key = state + '.' + dir
  if (codecs[key]) return codecs[key]
  const compiler = new ProtoDefCompiler()
  compiler.addTypes(compilerTypes)
  compiler.addProtocol(mcData.protocol, [state, dir])
  nbt.addTypesToCompiler('big', compiler)
  const proto = compiler.compileProtoDefSync()
  const mappings = mcData.protocol[state][dir].types.packet[1][0].type[1].mappings
  const names = []
  const ids = {}
  for (const [id, name] of Object.entries(mappings)) {
    names[Number(id)] = name
    ids[name] = Number(id)
  }
  return (codecs[key] = { proto, names, ids })
}

function readVarInt (buf, offset = 0) {
  let value = 0
  let shift = 0
  let pos = offset
  while (true) {
    if (pos >= buf.length) return null
    const b = buf[pos++]
    value |= (b & 0x7f) << shift
    if (!(b & 0x80)) return { value, size: pos - offset }
    shift += 7
    if (shift > 28 + 7) throw new Error('Zbyt dluga liczba w pakiecie')
  }
}

function varInt (value) {
  const out = []
  let v = value >>> 0
  do {
    let b = v & 0x7f
    v >>>= 7
    if (v) b |= 0x80
    out.push(b)
  } while (v)
  return Buffer.from(out)
}

function string (s) {
  const b = Buffer.from(s, 'utf8')
  return Buffer.concat([varInt(b.length), b])
}

/** Nazwa pakietu; dir to 'toClient' albo 'toServer'. */
function nameOf (state, dir, raw) {
  const id = readVarInt(raw)
  return id && codec(state, dir).names[id.value]
}

function decode (state, dir, raw) {
  return codec(state, dir).proto.parsePacketBuffer('packet', raw).data.params
}

function encode (state, dir, name, params = {}) {
  return codec(state, dir).proto.createPacketBuffer('packet', { name, params })
}

/** Ten sam pakiet, inne id: uzywane tam, gdzie uklad w obu stanach jest identyczny. */
function reid (raw, state, dir, name) {
  return Buffer.concat([varInt(codec(state, dir).ids[name]), body(raw)])
}

function body (raw) {
  return raw.subarray(readVarInt(raw).size)
}

module.exports = { VERSION, PROTOCOL, mcData, nbt, codec, readVarInt, varInt, string, nameOf, decode, encode, reid, body }
