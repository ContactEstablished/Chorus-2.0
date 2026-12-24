/** Collapse state for the Coordinator panel: pure helpers plus guarded localStorage access. */

export const collapsedKey = (sessionId: number | string): string => `chorus.coordinator.collapsed.${sessionId}`

/** A request is waiting on the user when any assignment is proposed or needs them. */
export function needsAttention(assignments: ReadonlyArray<{ state: string }>): boolean {
  return assignments.some((a) => a.state === 'needs-you' || a.state === 'proposed')
}

export function readCollapsed(sessionId: number | string): boolean {
  try {
    return localStorage.getItem(collapsedKey(sessionId)) === '1'
  } catch {
    return false
  }
}

export function writeCollapsed(sessionId: number | string, collapsed: boolean): void {
  try {
    if (collapsed) localStorage.setItem(collapsedKey(sessionId), '1')
    else localStorage.removeItem(collapsedKey(sessionId))
  } catch {
    // Storage unavailable: the choice just won't persist.
  }
}
