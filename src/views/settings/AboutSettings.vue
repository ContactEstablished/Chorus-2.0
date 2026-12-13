<script setup lang="ts">
/**
 * About (P20): which build and which data are live (LESSONS L15). These used to sit in the status bar
 * all the time; now the bar only appears for a problem or a dev build.
 */
import { useAppStore } from '../../stores/app'

const app = useAppStore()
</script>

<template>
  <div class="group">
    <h2>About</h2>
    <dl v-if="app.info" class="facts">
      <dt>Version</dt>
      <dd>{{ app.info.productName }} {{ app.info.version }}<span v-if="app.info.flavor === 'dev'" class="dev">dev build</span></dd>
      <dt>App identifier</dt>
      <dd><code>{{ app.info.identifier }}</code></dd>
      <dt>Data folder</dt>
      <dd><code>{{ app.info.dataDir }}</code></dd>
      <dt>Tauri</dt>
      <dd>{{ app.info.tauriVersion }}</dd>
    </dl>
    <p v-else class="muted">{{ app.error ? `The back end didn't answer: ${app.error}` : 'Loading…' }}</p>
  </div>
</template>

<style scoped>
.facts {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 8px 18px;
  margin: 0;
  font-size: 13.5px;
}
dt {
  color: var(--text-muted);
}
dd {
  margin: 0;
  min-width: 0;
  overflow-wrap: anywhere;
}
code {
  font-family: var(--font-mono);
  font-size: 12.5px;
}
.dev {
  margin-left: 8px;
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--status-needs) 14%, transparent);
  color: var(--status-needs);
  font-size: 11.5px;
  font-weight: 600;
}
.muted {
  color: var(--text-muted);
}
</style>
