'use strict'
// Tekst z komponentow czatu (NBT albo JSON) i porownywanie napisow z serwerow.
const { nbt, mcData } = require('./protocol')

function simplify (value) {
  return value && typeof value === 'object' && 'type' in value && 'value' in value ? nbt.simplify(value) : value
}

function plain (component, depth = 0) {
  const c = depth ? component : simplify(component)
  if (c == null || depth > 20) return ''
  if (typeof c !== 'object') return String(c)
  if (Array.isArray(c)) return c.map(x => plain(x, depth + 1)).join('')
  let out = ''
  if (c.text != null) out += c.text
  else if (c[''] != null) out += plain(c[''], depth + 1)
  else if (c.translate) {
    const args = (c.with || []).map(x => plain(x, depth + 1))
    let next = 0
    out += (mcData.language[c.translate] || c.fallback || c.translate)
      .replace(/%(?:(\d+)\$)?([sd%])/g, (_, i, kind) => kind === '%' ? '%' : args[i ? i - 1 : next++] ?? '')
  } else if (c.keybind) out += c.keybind
  if (c.extra) out += plain(c.extra, depth + 1)
  return out
}

function clean (s) {
  return s.replace(/§./g, '')
}

const LOOKALIKE = {
  Ł: 'l', ł: 'l', ʟ: 'l', ᴌ: 'l', ǫ: 'q', ꞯ: 'q', ɢ: 'g', ɪ: 'i', І: 'i', і: 'i', ɴ: 'n', ʀ: 'r', ʏ: 'y', У: 'y', у: 'y',
  ʙ: 'b', ʜ: 'h', Н: 'h', н: 'h', Ѕ: 's', ѕ: 's', ꜱ: 's', А: 'a', а: 'a', ᴀ: 'a', Е: 'e', е: 'e', ᴇ: 'e', К: 'k', к: 'k', ᴋ: 'k',
  М: 'm', м: 'm', ᴍ: 'm', О: 'o', о: 'o', ᴏ: 'o', Р: 'p', р: 'p', ᴘ: 'p', С: 'c', с: 'c', ᴄ: 'c', Т: 't', т: 't', ᴛ: 't',
  Х: 'x', х: 'x', ᴅ: 'd', ᴊ: 'j', ᴜ: 'u', ᴠ: 'v', ᴡ: 'w', ᴢ: 'z', ꜰ: 'f'
}

/** Male litery, bez kolorow, polskich znakow i ozdobnych czcionek. Tabela z Apple Bot (MIT). */
function normalize (s) {
  return [...clean(s || '')].map(c => LOOKALIKE[c] || c).join('')
    .normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().replace(/\s+/g, ' ').trim()
}

module.exports = { plain, clean, normalize, simplify }
