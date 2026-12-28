import { defineStore } from 'pinia'
import { ref, watch } from 'vue'

/** Local view preferences, separate from session state and shared across views. */
export const useLayoutStore = defineStore('layout', () => {
  function preference(key: string, fallback: boolean) {
    let initial = fallback
    try {
      const saved = localStorage.getItem(key)
      if (saved !== null) initial = saved === 'true'
    } catch { /* The layout still works when storage is unavailable. */ }
    const value = ref(initial)
    watch(value, (next) => {
      try { localStorage.setItem(key, String(next)) } catch { /* Keep the in-memory choice. */ }
    })
    return value
  }

  const railCollapsed = preference('chorus.layout.railCollapsed', window.matchMedia('(max-width: 720px)').matches)
  // P20: hidden by default; the choice is remembered.
  const detailsOpen = preference('chorus.layout.detailsOpen', false)
  const progressOpen = preference('chorus.layout.progressOpen', true)
  // Folded, the Progress panel is a single line in every session; the choice is remembered.
  const progressFolded = preference('chorus.layout.progressFolded', false)
  return { railCollapsed, detailsOpen, progressOpen, progressFolded }
})
