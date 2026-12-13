import { describe, expect, it } from 'vitest'
import type { SubagentView } from '../../ipc'
import { fromSubagent, handbackAgent, handbackBody, letter, modelLabel, openByDefault, reportsIn } from './agents'

const view = (over: Partial<SubagentView> = {}): SubagentView => ({
  id: 1, sessionId: 9, turnId: 4, agentId: 'abc123def', description: 'Task A: PII review', brief: 'Review the scrubber.',
  agentType: 'general-purpose', model: 'claude-opus-5-5', background: true, state: 'working', report: null,
  startedAtSecs: 100, endedAtSecs: null, shaped: null, doing: 'Reading PiiScrubber.cs', ...over,
})

describe('agent cards', () => {
  it('letters agents in launch order past Z', () => {
    expect([0, 1, 25, 26, 27].map(letter)).toEqual(['A', 'B', 'Z', 'AA', 'AB'])
  })
  it('names Claude models plainly', () => {
    expect(modelLabel('claude-opus-5-5')).toBe('Opus 5.5')
    expect(modelLabel('claude-haiku-5')).toBe('Haiku 5')
    expect(modelLabel('gpt-x')).toBe('gpt-x')
    expect(modelLabel(null)).toBeNull()
  })
  it('shows what a working agent is doing, and a report headline once in', () => {
    const w = fromSubagent(view(), 0)
    expect([w.state, w.brief, w.signal, w.model]).toEqual(['working', 'Reading PiiScrubber.cs', null, 'Opus 5.5'])
    const r = fromSubagent(view({ state: 'reported', report: 'x', shaped: { headline: 'Two misses.', opening: '', sections: [] } }), 1)
    expect([r.letter, r.state, r.brief, r.signal]).toEqual(['B', 'reported', 'Two misses.', 'Report in'])
    const s = fromSubagent(view({ state: 'stopped' }), 2)
    expect([s.brief, s.signal]).toEqual(['Its session ended before it reported.', 'Ended without a report'])
  })
  it('counts reports in, not acceptance', () => {
    const cards = [fromSubagent(view(), 0), fromSubagent(view({ state: 'reported' }), 1), fromSubagent(view({ state: 'failed' }), 2)]
    expect(reportsIn(cards)).toEqual({ done: 2, total: 3 })
  })
  it('opens problem sections and folds unverified ones', () => {
    expect(openByDefault({ title: 'Misses', body: '' }, 2, true)).toBe(true)
    expect(openByDefault({ title: 'Unverified', body: '' }, 0, false)).toBe(false)
    expect(openByDefault({ title: 'Summary', body: '' }, 0, false)).toBe(true)
    expect(openByDefault({ title: 'Summary', body: '' }, 0, true)).toBe(false)
  })
  it('reads the agent id from a hand-back envelope only', () => {
    expect(handbackAgent('<agent-message from="aba1b6345fcd392d1">\n[Subagent hand-back] The text')).toBe('aba1b6345fcd392d1')
    expect(handbackAgent('please see <agent-message from="aba1b6345fcd392d1">')).toBeNull()
    expect(handbackAgent(null)).toBeNull()
  })
  it('unwraps an old hand-back for display', () => {
    expect(handbackBody('<agent-message from="abcdef12">\n[Subagent hand-back] Frame. The report follows:\n\n  Summary:\n  1. Fine.\n</agent-message>\nNote')).toBe('Summary:\n1. Fine.')
  })
})
