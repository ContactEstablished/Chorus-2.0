import { describe, expect, it } from 'vitest'
import { collapsedKey, needsAttention } from './coordinatorCollapse'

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
})
