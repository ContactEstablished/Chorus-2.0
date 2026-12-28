import { describe, expect, it } from 'vitest'
import { choiceAfter, collapsedKey, isCollapsed, isQuiet, needsAttention, parseChoice } from './coordinatorCollapse'

describe('coordinatorCollapse', () => {
  it('keys per session', () => {
    expect(collapsedKey(7)).toBe('chorus.coordinator.collapsed.7')
    expect(collapsedKey('abc')).toBe('chorus.coordinator.collapsed.abc')
  })
  it('flags needs-you and proposed only', () => {
    expect(needsAttention([])).toBe(false)
    expect(needsAttention([{ state: 'working' }, { state: 'accepted' }])).toBe(false)
    expect(needsAttention([{ state: 'working' }, { state: 'needs-you' }])).toBe(true)
    expect(needsAttention([{ state: 'proposed' }])).toBe(true)
  })
  it('is quiet only when there is work and none of it is on the board or asking', () => {
    expect(isQuiet(0, 0, 0)).toBe(false)
    expect(isQuiet(13, 0, 0)).toBe(true)
    expect(isQuiet(13, 1, 0)).toBe(false)
    expect(isQuiet(13, 0, 1)).toBe(false)
  })
  it('follows the work unless the user chose', () => {
    expect(isCollapsed(null, true)).toBe(true)
    expect(isCollapsed(null, false)).toBe(false)
    expect(isCollapsed('expanded', true)).toBe(false)
    expect(isCollapsed('collapsed', false)).toBe(true)
  })
  it('drops the choice when the work finishes, not on load or when work starts', () => {
    expect(choiceAfter('expanded', false, true)).toBeNull()
    expect(choiceAfter('collapsed', false, true)).toBeNull()
    expect(choiceAfter('expanded', null, true)).toBe('expanded')
    expect(choiceAfter('collapsed', true, false)).toBe('collapsed')
    expect(choiceAfter('expanded', true, null)).toBe('expanded')
  })
  it('reads the stored choice, including the old collapsed flag', () => {
    expect([parseChoice('1'), parseChoice('0'), parseChoice(null), parseChoice('x')]).toEqual(['collapsed', 'expanded', null, null])
  })
})
