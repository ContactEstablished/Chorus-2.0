/**
 * P19 S2: one shape for every delegated piece of work shown as a card: Claude Code's own
 * sub-agents now, Chorus coordinator assignments next. Only recorded facts are shown; a missing
 * report is never read as "everything passed".
 */
import type { AssignmentView, Section, SubagentView } from '../../ipc'

export type CardState = 'proposed' | 'working' | 'reported' | 'verifying' | 'accepted' | 'needs-you' | 'failed' | 'stopped'

export interface AgentCard {
  key: string
  /** Claude Code's id for a sub-agent, to match its hand-back. */
  agentId: string | null
  /** "A", "B", … in launch order. */
  letter: string
  title: string
  /** Two or three lines: what it is doing while working, its headline once it has reported. */
  brief: string
  state: CardState
  doing: string | null
  steps: [number, number] | null
  /** A short factual footer, such as "Report in" or "Ended without a report". */
  signal: string | null
  /** The task it was given, in full. */
  task: string
  headline: string
  opening: string
  sections: Section[]
  report: string | null
  provider: string
  model: string | null
  kind: string | null
  startedSecs: number
  endedSecs: number | null
  turnId: number | null
  /** The Chorus session of an assignment's agent, to open it; None for Claude Code's own sub-agents. */
  workerSession: number | null
}

export const STATE_LABEL: Record<CardState, string> = {
  proposed: 'Proposed',
  working: 'Working',
  reported: 'Reported',
  verifying: 'Verifying',
  accepted: 'Accepted',
  'needs-you': 'Needs you',
  failed: 'Failed',
  stopped: 'Stopped',
}

/** A, B, … Z, AA, AB, … */
export function letter(i: number): string {
  let n = i
  let s = ''
  do {
    s = String.fromCharCode(65 + (n % 26)) + s
    n = Math.floor(n / 26) - 1
  } while (n >= 0)
  return s
}

/** "claude-opus-5-5" → "Opus 5.5"; anything else as given. */
export function modelLabel(model: string | null): string | null {
  if (!model) return null
  const m = /^claude-([a-z]+)-(\d+)(?:-(\d+))?/.exec(model)
  const [, family = '', major = '', minor] = m ?? []
  if (!family) return model
  return `${family.charAt(0).toUpperCase()}${family.slice(1)} ${major}${minor ? `.${minor}` : ''}`
}

export function fromSubagent(v: SubagentView, i: number): AgentCard {
  const state: CardState = v.state === 'reported' ? 'reported' : v.state === 'failed' ? 'failed' : v.state === 'stopped' ? 'stopped' : 'working'
  const s = v.shaped
  const brief =
    state === 'working' ? (v.doing ?? 'Starting…') : state === 'reported' ? s?.headline || 'Report in.' : state === 'failed' ? 'The agent failed before it reported.' : 'Its session ended before it reported.'
  return {
    key: `sub-${v.id}`,
    agentId: v.agentId,
    letter: letter(i),
    title: v.description,
    brief,
    state,
    doing: v.doing,
    steps: null,
    signal: state === 'reported' ? 'Report in' : state === 'failed' ? 'Failed' : state === 'stopped' ? 'Ended without a report' : null,
    task: v.brief,
    headline: s?.headline ?? '',
    opening: s?.opening ?? '',
    sections: s?.sections ?? [],
    report: v.report,
    provider: 'Claude Code',
    model: modelLabel(v.model),
    kind: v.agentType,
    startedSecs: v.startedAtSecs,
    endedSecs: v.endedAtSecs,
    turnId: v.turnId,
    workerSession: null,
  }
}

/** A coordinator's assignment as a card: its agent is a full Chorus session in its own worktree. */
export function fromAssignment(a: AssignmentView, i: number): AgentCard {
  const state: CardState = a.state === 'taken-over' ? 'stopped' : a.state
  const sh = a.shaped
  const done = a.checklist?.filter((c) => c.done).length ?? 0
  const total = a.checklist?.length ?? 0
  const brief =
    state === 'proposed'
      ? a.brief
      : state === 'working'
        ? (a.checklist?.find((c) => !c.done)?.text ?? 'Starting…')
        : state === 'stopped'
          ? a.state === 'taken-over' ? 'You took this over; the agent is now your own session.' : 'Stopped. Its work was not used.'
          : state === 'needs-you'
            ? `It needs your decision after ${a.attempt} attempt${a.attempt === 1 ? '' : 's'}.`
            : sh?.headline || 'Report in.'
  const signal: Record<string, string> = {
    proposed: 'Waiting for your Start',
    reported: 'Report in',
    verifying: 'Being verified',
    accepted: 'Accepted',
    'needs-you': 'Needs you',
    stopped: a.state === 'taken-over' ? 'Yours now' : 'Stopped',
  }
  return {
    key: `asg-${a.id}`,
    agentId: null,
    letter: letter(i),
    title: a.summary,
    brief,
    state,
    doing: state === 'working' ? brief : null,
    steps: total ? [a.state === 'accepted' ? total : done, total] : null,
    signal: state === 'working' ? null : (signal[state] ?? null),
    task: a.brief,
    headline: sh?.headline ?? '',
    opening: sh?.opening ?? '',
    sections: sh?.sections ?? [],
    report: sh ? [sh.opening, ...sh.sections.map((x) => `${x.title}\n${x.body}`)].filter(Boolean).join('\n\n') : null,
    provider: 'Claude Code',
    model: null,
    kind: a.attempt > 1 ? `attempt ${a.attempt} of ${a.allowed}` : 'agent',
    startedSecs: a.updatedAtSecs,
    endedSecs: ['reported', 'verifying', 'accepted', 'needs-you'].includes(a.state) ? a.updatedAtSecs : null,
    turnId: null,
    workerSession: a.workerSessionId,
  }
}

/** How many have a report in, out of how many; a report in is not the same as accepted. */
export function reportsIn(cards: AgentCard[]): { done: number; total: number } {
  return { done: cards.filter((c) => c.state !== 'working' && c.state !== 'proposed').length, total: cards.length }
}

/** A card with its position in the original array, which is what the report window navigates by. */
export interface IndexedCard {
  card: AgentCard
  index: number
}

/** Finished for good: nothing more can happen to these, so they move into Done by themselves. */
export const FINISHED: ReadonlySet<CardState> = new Set<CardState>(['accepted', 'stopped', 'failed'])

/**
 * The user may set a card aside only when its agent has handed in and nothing is asked of them.
 * Proposed, working and needs-you cards can never be hidden, so a dismissed card that comes back
 * needing a decision shows again.
 */
export function canDismiss(card: AgentCard): boolean {
  return card.state === 'reported' || card.state === 'verifying'
}

/** Splits cards into the board and Done, each keeping its original order and original index. */
export function splitDone(cards: AgentCard[], dismissed: ReadonlySet<string>): { active: IndexedCard[]; done: IndexedCard[] } {
  const active: IndexedCard[] = []
  const done: IndexedCard[] = []
  cards.forEach((card, index) => {
    const isDone = FINISHED.has(card.state) || (canDismiss(card) && dismissed.has(card.key))
    ;(isDone ? done : active).push({ card, index })
  })
  return { active, done }
}

const DONE_ORDER: CardState[] = ['accepted', 'reported', 'verifying', 'stopped', 'failed']

/** "12 accepted · 1 stopped": what is in Done, by state. */
export function doneSummary(done: IndexedCard[]): string {
  return DONE_ORDER.map((s) => [s, done.filter((d) => d.card.state === s).length] as const)
    .filter(([, n]) => n > 0)
    .map(([s, n]) => `${n} ${STATE_LABEL[s].toLowerCase()}`)
    .join(' · ')
}

/** Sections that carry problems open by default; the rest stay folded, the first open when nothing precedes it. */
export function openByDefault(section: Section, index: number, hasOpening: boolean): boolean {
  if (/unverif|not verified|couldn.t confirm/i.test(section.title)) return false
  if (/miss|risk|issue|problem|fail|concern|finding|handled/i.test(section.title)) return true
  return index === 0 && !hasOpening
}

/** The agent id in a hand-back envelope, so its line can open that agent's report. */
export function handbackAgent(prompt: string | null): string | null {
  const m = /^\s*<agent-message from="([A-Za-z0-9_-]{6,64})">\s*\[Subagent hand-back\]/.exec(prompt ?? '')
  return m?.[1] ?? null
}

/** The report inside a hand-back envelope, for hand-backs recorded before Chorus tracked sub-agents. */
export function handbackBody(prompt: string | null): string {
  const text = prompt ?? ''
  const start = text.indexOf('The report follows:')
  const body = start >= 0 ? text.slice(start + 'The report follows:'.length) : text
  const end = body.indexOf('</agent-message>')
  return (end >= 0 ? body.slice(0, end) : body)
    .split('\n')
    .map((l) => (l.startsWith('  ') ? l.slice(2) : l))
    .join('\n')
    .trim()
}
