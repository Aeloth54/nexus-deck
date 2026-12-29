import assert from 'node:assert/strict'
import { test } from 'node:test'
import { added, has, joined, placed, without, type Tile } from '../src/bar/tiles.ts'

const app = (name: string) => ({ name, path: name, exe: '' })
const all = ['a', 'b', 'c', 'd'].reduce<Tile[]>((list, name) => added(list, app(name)), [])
const names = (list: Tile[]) => list.map((t) => (t.items.length ? `${t.name}(${t.items.map((i) => i.name).join()})` : t.name)).join(' ')

test('apps are pinned once, and moved', () => {
  assert.equal(added(all, app('b')), all)
  assert.equal(names(placed(all, 0, 2)), 'b c a d')
  assert.equal(names(placed(all, 3, 0)), 'd a b c')
  assert.equal(names(placed(all, 1, 1)), 'a b c d')
})
test('one onto another makes a group, that ends with its last two', () => {
  const two = joined(all, 0, 2, 'Group')
  assert.equal(names(two), 'b Group(c,a) d')
  const three = joined(two, 0, 1, 'Other')
  assert.equal(names(three), 'Group(c,a,b) d')
  assert.ok(has(three, app('a')) && !has(three, app('z')))
  assert.equal(names(without(three, app('a'))), 'Group(c,b) d')
  assert.equal(names(without(two, app('a'))), 'b c d')
  assert.equal(joined(all, 1, 1, 'x'), all)
})
