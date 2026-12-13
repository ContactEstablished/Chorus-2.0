<script setup lang="ts">
/**
 * The problem bar (P20): hidden unless something needs saying. The back end isn't answering, the zoom
 * isn't 100% (click resets), or this is a dev build, whose version and data folder stay visible so it is
 * never mistaken for the installed app (LESSONS L15). Counts live on Home; the version is in Settings.
 */
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useAppStore } from '../stores/app'
import { usePrefsStore } from '../stores/prefs'

const app = useAppStore()
const prefs = usePrefsStore()

// The back end pulses once a second; three missed pulses means it isn't answering.
const now = ref(Date.now())
const lastPulseAt = ref(0)
let timer: ReturnType<typeof setInterval> | null = null
let lastSeq = -1
onMounted(() => {
  timer = setInterval(() => {
    now.value = Date.now()
    const seq = app.pulse?.seq ?? -1
    if (seq !== lastSeq) {
      lastSeq = seq
      lastPulseAt.value = now.value
    }
  }, 1000)
})
onUnmounted(() => {
  if (timer) clearInterval(timer)
})

const alive = computed(() => app.pulse !== null && now.value - lastPulseAt.value < 3500)
const zoom = computed(() => Math.round((prefs.prefs.zoom ?? 1) * 100))
const isDev = computed(() => app.info?.flavor === 'dev')
const visible = computed(() => !alive.value || zoom.value !== 100 || isDev.value)
</script>

<template>
  <footer v-if="visible" class="statusbar">
    <span v-if="!alive" class="item bad" title="No pulse from the back end for a few seconds">
      <span class="led" />{{ app.error ? `Back end unavailable: ${app.error}` : 'Back end not answering' }}
    </span>
    <span class="spacer" />
    <button v-if="zoom !== 100" class="item zoom" title="Reset zoom (Ctrl 0)" @click="prefs.zoomBy(0)">{{ zoom }}%</button>
    <template v-if="app.info && isDev">
      <span class="item">dev {{ app.info.version }}</span>
      <code class="item path" :title="`${app.info.identifier}\n${app.info.dataDir}`">{{ app.info.dataDir }}</code>
    </template>
  </footer>
</template>

<style scoped>
.statusbar {
  height: var(--statusbar-h);
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 0 14px;
  border-top: 1px solid var(--border);
  background: var(--bg-sidebar);
  color: var(--text-muted);
  font-size: 11.5px;
  white-space: nowrap;
  min-width: 0;
}
.item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.led {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--status-ready);
}
.bad {
  color: var(--status-failed);
}
.bad .led {
  background: var(--status-failed);
}
.spacer {
  flex: 1;
}
.zoom {
  padding: 0 6px;
  border: 0;
  background: var(--surface-chip);
  color: var(--text-2);
  font-size: 11px;
}
.path {
  font-size: 11px;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 34ch;
  display: block;
  direction: rtl;
  text-align: left;
}
@media (max-width: 720px) {
  .path {
    display: none;
  }
}
</style>
