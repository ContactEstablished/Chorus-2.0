import { describe, expect, it } from 'vitest'
import { MAX_DISMISSED, parseDismissed, withDismissed, withoutDismissed } from './dismissedCards'

describe('dismissed cards', () => {
  it('reads only well-formed card keys', () => {
    expect(parseDismissed(null)).toEqual([])
    expect(parseDismissed('not json')).toEqual([])
    expect(parseDismissed('{"a":1}')).toEqual([])
    expect(parseDismissed('["asg-3","sub-12",7,"../x","asg-"]')).toEqual(['asg-3', 'sub-12'])
  })
  it('adds once and removes', () => {
    expect(withDismissed(['asg-1', 'asg-2'], 'asg-1')).toEqual(['asg-2', 'asg-1'])
    expect(withoutDismissed(['asg-1', 'asg-2'], 'asg-1')).toEqual(['asg-2'])
  })
  it('keeps the newest entries within the bound', () => {
    const many = Array.from({ length: MAX_DISMISSED }, (_, i) => `asg-${i}`)
    const next = withDismissed(many, 'asg-new')
    expect(next).toHaveLength(MAX_DISMISSED)
    expect(next[0]).toBe('asg-1')
    expect(next.at(-1)).toBe('asg-new')
    expect(parseDismissed(JSON.stringify([...many, 'asg-x']))).toHaveLength(MAX_DISMISSED)
  })
})
