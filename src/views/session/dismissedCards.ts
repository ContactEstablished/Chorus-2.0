/**
 * Cards the user has set aside into Done, by card key (`sub-<id>` or `asg-<id>`, database ids, so
 * unique across sessions). One shared list for every board, remembered in localStorage and bounded.
 */
import { computed, ref } from 'vue'

export const DISMISSED_KEY = 'chorus.agents.dismissed'
export const MAX_DISMISSED = 500

/** Reads the stored list, dropping anything that isn't a short card key. */
export function parseDismissed(raw: string | null): string[] {
  if (!raw) return []
  try {
    const v: unknown = JSON.parse(raw)
    if (!Array.isArray(v)) return []
    return v.filter((k): k is string => typeof k === 'string' && /^[a-z]+-\d{1,18}$/.test(k)).slice(-MAX_DISMISSED)
  } catch {
    return []
  }
}

/** Adds a key once, keeping the newest MAX_DISMISSED. */
export function withDismissed(list: readonly string[], key: string): string[] {
  return [...list.filter((k) => k !== key), key].slice(-MAX_DISMISSED)
}

export function withoutDismissed(list: readonly string[], key: string): string[] {
  return list.filter((k) => k !== key)
}

function load(): string[] {
  try {
    return parseDismissed(localStorage.getItem(DISMISSED_KEY))
  } catch {
    return []
  }
}

const list = ref<string[]>(load())
const set = computed(() => new Set(list.value))

function save(next: string[]): void {
  list.value = next
  try {
    localStorage.setItem(DISMISSED_KEY, JSON.stringify(next))
  } catch {
    // Not remembered past this run; the card still moves.
  }
}

export function useDismissed() {
  return {
    dismissed: set,
    dismiss: (key: string) => save(withDismissed(list.value, key)),
    restore: (key: string) => save(withoutDismissed(list.value, key)),
  }
}
