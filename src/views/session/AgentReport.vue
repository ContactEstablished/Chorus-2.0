<script setup lang="ts">
/**
 * P19 S2: one agent's report in a window over the session: what it was asked, the headline and
 * opening first, then each part of the report folded under its own header. Previous and Next (and
 * the arrow keys) step through the agents; Escape or a click outside closes it, and focus goes back
 * to the card that opened it. Live updates change the content without resetting what is open.
 */
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import Icon from '../../components/Icon.vue'
import MessageContent from '../../components/MessageContent.vue'
import { STATE_LABEL, openByDefault, type AgentCard } from './agents'
import { duration, timeLabel } from './conversation'

const props = defineProps<{ cards: AgentCard[]; index: number; sessionId: number }>()
const emit = defineEmits<{ close: []; move: [index: number]; session: [id: number] }>()

const dialog = ref<HTMLDialogElement | null>(null)
const body = ref<HTMLElement | null>(null)
const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
const card = computed(() => props.cards[props.index] ?? null)
const ran = computed(() => (card.value ? duration(card.value.startedSecs, card.value.endedSecs) : null))

onMounted(() => dialog.value?.showModal())
onUnmounted(() => opener?.focus({ preventScroll: true }))
watch(
  () => props.index,
  async () => {
    await nextTick()
    if (body.value) body.value.scrollTop = 0
  },
)
function go(i: number): void {
  if (i >= 0 && i < props.cards.length) emit('move', i)
}
function key(e: KeyboardEvent): void {
  if (e.key === 'ArrowRight') go(props.index + 1)
  else if (e.key === 'ArrowLeft') go(props.index - 1)
}
function backdrop(e: MouseEvent): void {
  if (e.target === dialog.value) dialog.value?.close()
}
</script>

<template>
  <dialog ref="dialog" class="report" aria-labelledby="agent-report-title" @close="emit('close')" @click="backdrop" @keydown="key">
    <div v-if="card" class="modal">
      <header class="head">
        <span class="who"><span class="square">{{ card.letter }}</span>Agent {{ card.letter }}</span>
        <span class="muted">·</span>
        <span class="secondary">{{ card.provider }}</span>
        <span v-if="card.model" class="tag">{{ card.model }}</span>
        <span v-if="card.kind" class="tag">{{ card.kind }}</span>
        <span class="spacer" />
        <span class="pill" :class="`s-${card.state}`"><span class="dot" />{{ STATE_LABEL[card.state] }}</span>
        <button class="icon" aria-label="Close report" @click="dialog?.close()"><Icon name="close" :size="16" /></button>
      </header>
      <article ref="body" class="body">
        <h2 id="agent-report-title">{{ card.title }}</h2>
        <p class="meta">
          Started {{ timeLabel(card.startedSecs) }}<template v-if="card.endedSecs"> · reported {{ timeLabel(card.endedSecs) }}</template><template v-if="ran"> · ran {{ ran }}</template>
        </p>

        <template v-if="card.report">
          <h3>Report summary</h3>
          <p class="headline">{{ card.headline || 'The report has no opening line.' }}</p>
          <div v-if="card.opening && card.opening !== card.headline" class="opening">
            <MessageContent compact :session-id="sessionId" :text="card.opening" />
          </div>
          <details v-for="(s, i) in card.sections" :key="`${card.key}-${s.title}-${i}`" class="fold" :open="openByDefault(s, i, !!card.opening)">
            <summary><span class="fold-title">{{ s.title }}</span><Icon class="caret" name="chevronDown" :size="15" /></summary>
            <div class="fold-body"><MessageContent compact :session-id="sessionId" :text="s.body" /></div>
          </details>
        </template>
        <template v-else>
          <h3>{{ card.state === 'working' ? 'Progress update' : 'No report' }}</h3>
          <p class="headline">{{ card.brief }}</p>
          <p v-if="card.state === 'working'" class="muted small">The report appears here when the agent hands it back.</p>
        </template>

        <details class="fold quiet-fold">
          <summary><span class="fold-title">Task it was given</span><Icon class="caret" name="chevronDown" :size="15" /></summary>
          <div class="fold-body"><MessageContent compact :session-id="sessionId" :text="card.task || 'Not recorded.'" /></div>
        </details>
        <details v-if="card.report && card.sections.length" class="fold quiet-fold">
          <summary><span class="fold-title">Full report as written</span><Icon class="caret" name="chevronDown" :size="15" /></summary>
          <div class="fold-body"><pre>{{ card.report }}</pre></div>
        </details>
      </article>
      <footer class="foot">
        <span class="secondary small">Agent {{ index + 1 }} of {{ cards.length }}</span>
        <span class="spacer" />
        <button v-if="card?.workerSession != null" @click="emit('session', card.workerSession)">Open agent</button>
        <button :disabled="index === 0" @click="go(index - 1)"><Icon name="back" :size="14" /> Previous</button>
        <button :disabled="index === cards.length - 1" @click="go(index + 1)">Next <Icon name="chevronRight" :size="14" /></button>
      </footer>
    </div>
  </dialog>
</template>

<style scoped>
.report { width: min(760px, 94vw); max-height: 90dvh; padding: 0; overflow: hidden; color: var(--text); background: var(--surface); border: 1px solid var(--border-strong); border-radius: 16px; }
.report::backdrop { background: rgb(3 7 13 / 0.74); }
.modal { display: flex; flex-direction: column; max-height: calc(90dvh - 2px); }
.head { display: flex; align-items: center; gap: 10px; padding: 16px 22px; border-bottom: 1px solid var(--border); background: var(--surface-raised); flex-wrap: wrap; }
.who { display: flex; align-items: center; gap: 8px; font-weight: 600; color: var(--text-2); }
.square { display: inline-grid; place-items: center; width: 28px; height: 28px; border-radius: 8px; font-size: 12px; font-weight: 700; color: #e7c3a4; background: color-mix(in srgb, #e7c3a4 12%, transparent); }
.muted { color: var(--text-muted); }
.secondary { color: var(--text-2); }
.small { font-size: 12.5px; }
.tag { padding: 2px 9px; border-radius: var(--radius-pill); background: var(--surface-chip); color: var(--text-2); font-size: 12px; font-weight: 600; }
.spacer { flex: 1; }
.pill { --tone: var(--status-working); display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border-radius: var(--radius-pill); font-size: 12px; font-weight: 600; color: var(--tone); background: color-mix(in srgb, var(--tone) 12%, transparent); }
.pill .dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
.pill.s-reported, .pill.s-verifying { --tone: var(--accent); }
.pill.s-accepted { --tone: var(--status-ready); }
.pill.s-needs-you { --tone: var(--status-needs); }
.pill.s-failed, .pill.s-stopped { --tone: var(--status-failed); }
.icon { display: inline-grid; place-items: center; width: 30px; height: 30px; padding: 0; border: 0; border-radius: 8px; background: none; color: var(--text-2); }
.icon:hover { background: var(--surface-raised-alt); color: var(--text); }
.body { padding: 20px 24px; overflow: auto; scrollbar-width: thin; }
h2 { margin: 0; font-size: 21px; line-height: 1.28; letter-spacing: -0.4px; }
.meta { margin: 6px 0 18px; font-size: 12.5px; color: var(--text-muted); }
h3 { margin: 0 0 6px; font-size: 13.5px; }
.headline { margin: 0 0 12px; font-size: 15px; line-height: 1.55; color: var(--text); }
.opening { margin-bottom: 12px; color: var(--text-2); }
.fold { margin: 8px 0; border: 1px solid var(--border-strong); border-radius: 10px; background: var(--surface-raised); }
.fold > summary { display: flex; align-items: center; gap: 10px; padding: 11px 14px; list-style: none; cursor: pointer; font-size: 14px; font-weight: 600; }
.fold > summary::-webkit-details-marker { display: none; }
.caret { margin-left: auto; color: var(--text-muted); transition: transform 0.15s; }
.fold[open] > summary .caret { transform: rotate(180deg); }
.fold-body { padding: 0 16px 14px; color: var(--text-2); }
.quiet-fold { background: var(--surface); border-color: var(--border); }
.quiet-fold > summary { font-weight: 500; color: var(--text-2); font-size: 13px; }
pre { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; font: 12px/1.6 var(--font-mono); max-height: 360px; overflow: auto; }
.foot { display: flex; align-items: center; gap: 10px; padding: 12px 22px; border-top: 1px solid var(--border-strong); }
.foot button { display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px; }
</style>
