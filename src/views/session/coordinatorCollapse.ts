/**
 * Collapse state for the Coordinator panel: pure helpers plus guarded localStorage access.
 *
 * With no choice from the user the panel follows the work: it folds to its one-line bar when
 * nothing is running or waiting on them, and opens when something is. A click records a choice,
 * which holds until the work next finishes; then the panel goes back to following the work.
 */

export type CollapseChoice = 'collapsed' | 'expanded' | null

export const collapsedKey = (sessionId: number | string): string => `chorus.coordinator.collapsed.${sessionId}`

/** A request is waiting on the user when any assignment is proposed or needs them. */
export function needsAttention(assignments: ReadonlyArray<{ state: string }>): boolean {
  return assignments.some((a) => a.state === 'needs-you' || a.state === 'proposed')
}

/** Quiet: there is work, and none of it is on the board (all of it is in Done) or asking. */
export function isQuiet(cards: number, active: number, asking: number): boolean {
  return cards > 0 && active === 0 && asking === 0
}

export function isCollapsed(choice: CollapseChoice, quiet: boolean): boolean {
  return choice === null ? quiet : choice === 'collapsed'
}

/** A user's choice lasts until the work finishes; `before` is null until the board has loaded. */
export function choiceAfter(choice: CollapseChoice, before: boolean | null, now: boolean | null): CollapseChoice {
  return before === false && now === true ? null : choice
}

export function parseChoice(raw: string | null): CollapseChoice {
  return raw === '1' ? 'collapsed' : raw === '0' ? 'expanded' : null
}

export function readChoice(sessionId: number | string): CollapseChoice {
  try {
    return parseChoice(localStorage.getItem(collapsedKey(sessionId)))
  } catch {
    return null
  }
}

export function writeChoice(sessionId: number | string, choice: CollapseChoice): void {
  try {
    if (choice === null) localStorage.removeItem(collapsedKey(sessionId))
    else localStorage.setItem(collapsedKey(sessionId), choice === 'collapsed' ? '1' : '0')
  } catch {
    // Storage unavailable: the choice just won't persist.
  }
}
