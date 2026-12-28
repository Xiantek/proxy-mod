'use strict'
const { mcData } = require('./protocol')
const { plain, normalize } = require('./text')

const component = (item, type) => {
  const c = item && (item.components || []).find(c => c.type === type)
  return c && c.data
}
const info = item => item ? mcData.items[item.itemId] : null
const name = item => (info(item) || { name: '' }).name

function label (item) {
  const custom = component(item, 'custom_name') || component(item, 'item_name')
  return normalize(custom ? plain(custom) : (info(item) || { displayName: '' }).displayName)
}

const isLeaves = item => name(item).includes('leaves')
const isApple = item => name(item) === 'apple'
const isShears = item => name(item) === 'shears'
const isIron = item => name(item) === 'iron_ingot'
const isFood = item => !!item && (!!mcData.foods[item.itemId] || component(item, 'food') !== undefined)

function wear (item) {
  const max = component(item, 'max_damage') || (info(item) || {}).maxDurability
  const used = component(item, 'damage') || 0
  return max && component(item, 'unbreakable') === undefined ? { max, used, left: max - used } : null
}

module.exports = { name, label, isLeaves, isApple, isShears, isIron, isFood, wear }
