<script setup lang="ts">
/**
 * P20: the tabs above a merged destination. Home is one place shown three ways (List, Cards, Grid,
 * which were Sessions, Overview and Grid); Library holds what is set up occasionally rather than
 * watched (Bots, Automations, Notes, Documents). Each tab is still its own view underneath.
 */
import { computed } from 'vue'
import { useViewStore, type ViewName } from '../stores/view'

const view = useViewStore()

const HOME: { name: ViewName; label: string }[] = [
  { name: 'sessions', label: 'List' },
  { name: 'overview', label: 'Cards' },
  { name: 'grid', label: 'Grid' },
]
const LIBRARY: { name: ViewName; label: string }[] = [
  { name: 'bots', label: 'Bots' },
  { name: 'automations', label: 'Automations' },
  { name: 'notes', label: 'Notes' },
  { name: 'documents', label: 'Documents' },
]

const section = computed(() => (HOME.some((t) => t.name === view.name) ? 'home' : LIBRARY.some((t) => t.name === view.name) ? 'library' : null))
const tabs = computed(() => (section.value === 'home' ? HOME : section.value === 'library' ? LIBRARY : []))
</script>

<template>
  <div v-if="section" class="tabs" role="tablist" :aria-label="section === 'home' ? 'Show sessions as' : 'Library'">
    <span class="title">{{ section === 'home' ? 'Home' : 'Library' }}</span>
    <div class="segmented">
      <button
        v-for="t in tabs"
        :key="t.name"
        role="tab"
        :aria-selected="view.name === t.name"
        :class="{ on: view.name === t.name }"
        @click="view.go(t.name)"
      >
        {{ t.label }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.tabs {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px 28px 0;
}
.title {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}
.segmented {
  display: inline-flex;
  padding: 3px;
  gap: 2px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--border);
}
.segmented button {
  border: 0;
  background: transparent;
  padding: 5px 14px;
  color: var(--text-2);
  font-weight: 600;
  font-size: 13px;
}
.segmented button.on {
  background: var(--accent-soft);
  color: var(--accent);
  box-shadow: inset 0 0 0 1px var(--accent-line);
}
</style>
