import { describe, expect, it } from 'vitest'
import type { AssignmentView, SubagentView } from '../../ipc'
import { fromAssignment, fromSubagent, handbackAgent, handbackBody, letter, modelLabel, openByDefault, reportsIn, splitDone, canDismiss, doneSummary, type AgentCard, type CardState } from './agents'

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
  it('opens Handled and Misses, folds Also noted and Unverified', () => {
    expect(openByDefault({ title: 'Handled', body: '' }, 1, true)).toBe(true)
    expect(openByDefault({ title: 'Also noted', body: '' }, 2, true)).toBe(false)
    expect(openByDefault({ title: 'Unverified', body: '' }, 3, true)).toBe(false)
  })
  it('shows a coordinator assignment as a card with its steps and report', () => {
    const a = {
      id: 3, coordinatorId: 1, label: 'A3', number: 3, summary: 'Fix the parser', brief: 'Do it.', state: 'working', attempt: 2, allowed: 5,
      workerSessionId: 12, reportJson: null, updatedAtSecs: 50, checklist: [{ text: 'Read it', done: true }, { text: 'Fix it', done: false }], events: [], shaped: null,
    } as AssignmentView
    const w = fromAssignment(a, 0)
    expect([w.state, w.brief, w.steps, w.workerSession, w.kind]).toEqual(['working', 'Fix it', [1, 2], 12, 'attempt 2 of 5'])
    const r = fromAssignment({ ...a, state: 'reported', shaped: { headline: 'Done.', opening: 'Done.', sections: [{ title: 'Handled', body: '- x' }] } }, 1)
    expect([r.state, r.brief, r.signal, r.sections.length]).toEqual(['reported', 'Done.', 'Report in', 1])
    expect(fromAssignment({ ...a, state: 'taken-over' }, 2).state).toBe('stopped')
  })
})

describe('splitDone', () => {
  const mk = (states: CardState[]): AgentCard[] => states.map((state, i) => ({ key: `k${i}`, state }) as AgentCard)
  const none = new Set<string>()
  it('moves accepted, stopped and failed into Done, keeping order and original indices', () => {
    const { active, done } = splitDone(mk(['working', 'accepted', 'failed', 'stopped', 'proposed']), none)
    expect(active.map((x) => [x.card.key, x.index])).toEqual([['k0', 0], ['k4', 4]])
    expect(done.map((x) => [x.card.key, x.index])).toEqual([['k1', 1], ['k2', 2], ['k3', 3]])
  })
  it('moves a dismissed card only when it may be set aside', () => {
    const cards = mk(['reported', 'verifying', 'needs-you', 'working', 'proposed'])
    const all = new Set(cards.map((c) => c.key))
    const { active, done } = splitDone(cards, all)
    expect(done.map((x) => x.index)).toEqual([0, 1])
    expect(active.map((x) => x.index)).toEqual([2, 3, 4])
  })
  it('handles empty input', () => {
    expect(splitDone([], none)).toEqual({ active: [], done: [] })
  })
  it('offers dismiss only on reported and verifying cards', () => {
    const states: CardState[] = ['proposed', 'working', 'reported', 'verifying', 'accepted', 'needs-you', 'failed', 'stopped']
    expect(mk(states).filter(canDismiss).map((c) => c.state)).toEqual(['reported', 'verifying'])
  })
  it('summarises Done by state', () => {
    const { done } = splitDone(mk(['stopped', 'accepted', 'accepted', 'reported']), new Set(['k3']))
    expect(doneSummary(done)).toBe('2 accepted · 1 reported · 1 stopped')
    expect(doneSummary([])).toBe('')
  })
})
