<script setup lang="ts">
/**
 * P19 C1: a coordinator's assignments, plain. The header counts the agents, each row shows its
 * state, attempt and checklist progress (or "No plan yet"), and the user's moves sit where they
 * apply: Start, Start all and Dismiss on proposals; Continue, Stop and I'll take it at Needs you.
 * The latest end-of-turn summary sits below, headline first. C2 replaces this with the board.
 */
import { computed, onUnmounted, ref, watch } from 'vue'
import { commands, unwrap, type AssignmentView, type Board, type Decision, type SessionSummary } from '../../ipc'
import { useViewStore } from '../../stores/view'

const props = defineProps<{ session: SessionSummary }>()
const view = useViewStore()

const board = ref<Board | null>(null)
const error = ref('')
const busy = ref(false)
const detailsOpen = ref(false)

let timer: ReturnType<typeof setTimeout> | undefined
async function load(): Promise<void> {
  try {
    board.value = await unwrap(commands.coordinatorBoard(props.session.id))
    error.value = ''
  } catch (e) {
    error.value = String(e)
  }
}
// The session's summary changes whenever an assignment does (the back end notifies the coordinator).
watch(
  () => props.session,
  () => {
    clearTimeout(timer)
    timer = setTimeout(() => void load(), 150)
  },
  { immediate: true },
)
onUnmounted(() => clearTimeout(timer))

async function act(f: () => Promise<Board>): Promise<void> {
  busy.value = true
  try {
    board.value = await f()
    error.value = ''
  } catch (e) {
    error.value = String(e)
    await load()
  } finally {
    busy.value = false
  }
}
const start = (a: AssignmentView) => act(() => unwrap(commands.assignmentStart(props.session.id, a.id)))
const startAll = () => act(() => unwrap(commands.assignmentStartAll(props.session.id)))
const dismiss = (a: AssignmentView) => act(() => unwrap(commands.assignmentDismiss(props.session.id, a.id)))
const decide = (a: AssignmentView, d: Decision) => act(() => unwrap(commands.assignmentDecide(props.session.id, a.id, d)))

const list = computed(() => board.value?.assignments ?? [])
const proposals = computed(() => list.value.filter((a) => a.state === 'proposed'))
const count = (s: string) => list.value.filter((a) => a.state === s).length
const headline = computed(() => {
  const parts: string[] = []
  const working = count('working')
  if (working) parts.push(`${working} agent${working === 1 ? '' : 's'} working`)
  const verifying = count('verifying') + count('reported')
  if (verifying) parts.push(`${verifying} verifying`)
  const needs = count('needs-you')
  if (needs) parts.push(`${needs} waiting on you`)
  if (proposals.value.length) parts.push(`${proposals.value.length} proposed`)
  const accepted = count('accepted')
  if (accepted) parts.push(`${accepted} accepted`)
  return parts.join(' · ') || 'No assignments yet'
})
const overall = computed(() => board.value?.overall ?? null)
const summary = computed(() => board.value?.summaries.at(-1) ?? null)

const LABEL: Record<string, string> = {
  proposed: 'Proposed',
  working: 'Working',
  reported: 'Reported',
  verifying: 'Verifying',
  accepted: 'Accepted',
  'needs-you': 'Needs you',
  stopped: 'Stopped',
  'taken-over': 'Yours now',
}
function steps(a: AssignmentView): string {
  if (!a.checklist || !a.checklist.length) return 'No plan yet'
  return `${a.checklist.filter((s) => s.done).length} of ${a.checklist.length} steps`
}
function pct(a: AssignmentView): number | null {
  if (!a.checklist || !a.checklist.length) return null
  return a.state === 'accepted' ? 100 : Math.round((100 * a.checklist.filter((s) => s.done).length) / a.checklist.length)
}
function lastCheck(a: AssignmentView): string {
  const e = [...a.events].reverse().find((x) => x.kind === 'check-passed' || x.kind === 'check-failed')
  return e ? `${e.kind === 'check-passed' ? 'Passed' : 'Failed'}: ${(e.detail ?? '').split(':')[0]}` : ''
}
</script>

<template>
  <section v-if="board && board.role === 'coordinator'" class="coord" aria-label="Assignments">
    <header class="head">
      <strong>{{ headline }}</strong>
      <span v-if="overall && overall.total" class="muted">
        · {{ overall.done }} of {{ overall.total }} steps<template v-if="overall.withoutPlan"> · {{ overall.withoutPlan }} without a plan</template>
      </span>
      <span class="muted">· {{ board.working }} of {{ board.maxWorking }} agents at once</span>
      <span class="spacer" />
      <button v-if="proposals.length > 1" class="primary" :disabled="busy" @click="startAll">Start all</button>
    </header>
    <div v-if="overall && overall.total" class="bar" aria-hidden="true"><span :style="{ width: `${(100 * overall.done) / overall.total}%` }" /></div>
    <p v-if="error" class="error" role="alert">{{ error }}</p>

    <ul v-if="list.length" class="rows">
      <li v-for="a in list" :key="a.id" class="row" :class="`s-${a.state}`">
        <span class="label mono">{{ a.label }}</span>
        <span class="summary" :title="a.brief">{{ a.summary }}</span>
        <span class="chip">{{ LABEL[a.state] ?? a.state }}</span>
        <span v-if="a.attempt > 1" class="muted">attempt {{ a.attempt }} of {{ a.allowed }}</span>
        <span class="steps muted">{{ steps(a) }}</span>
        <span v-if="pct(a) !== null" class="mini" aria-hidden="true"><span :style="{ width: `${pct(a)}%` }" /></span>
        <span v-if="lastCheck(a)" class="muted">{{ lastCheck(a) }}</span>
        <span class="spacer" />
        <template v-if="a.state === 'proposed'">
          <button class="primary" :disabled="busy" @click="start(a)">Start</button>
          <button class="quiet" :disabled="busy" @click="dismiss(a)">Dismiss</button>
        </template>
        <template v-else-if="a.state === 'needs-you'">
          <button class="primary" :disabled="busy" :title="'The same assignment gets 5 more attempts'" @click="decide(a, 'continue')">Continue</button>
          <button :disabled="busy" title="It ends, and its work isn't used" @click="decide(a, 'stop')">Stop</button>
          <button :disabled="busy" title="Its agent becomes your own session" @click="decide(a, 'take-over')">I'll take it</button>
        </template>
        <button v-if="a.workerSessionId !== null" class="quiet link" @click="view.openSession(a.workerSessionId)">Open agent</button>
      </li>
    </ul>

    <article v-if="summary" class="summary-card">
      <pre class="headline-text">{{ summary.headline }}</pre>
      <button v-if="summary.details" class="quiet link" @click="detailsOpen = !detailsOpen">{{ detailsOpen ? 'Hide details' : 'Details' }}</button>
      <pre v-if="detailsOpen" class="details-text">{{ summary.details }}</pre>
    </article>
  </section>
</template>

<style scoped>
.coord {
  margin: 0 20px 8px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: var(--surface);
  font-size: 13px;
}
.head {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.spacer {
  flex: 1;
}
.muted {
  color: var(--text-muted);
}
.bar,
.mini {
  display: block;
  height: 4px;
  border-radius: 2px;
  background: var(--surface-chip);
  overflow: hidden;
}
.bar {
  margin: 8px 0 4px;
}
.mini {
  width: 80px;
}
.bar > span,
.mini > span {
  display: block;
  height: 100%;
  background: var(--accent);
}
.rows {
  list-style: none;
  margin: 8px 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: var(--radius-control);
  background: var(--surface-raised);
}
.row.s-needs-you {
  box-shadow: inset 0 0 0 1px var(--status-needs);
}
.label {
  color: var(--text-muted);
}
.summary {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 40ch;
}
.chip {
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: var(--surface-chip);
  color: var(--text-2);
  font-size: 12px;
}
.s-working .chip {
  color: var(--status-working);
}
.s-verifying .chip,
.s-reported .chip {
  color: var(--accent);
}
.s-accepted .chip {
  color: var(--status-ready);
}
.s-needs-you .chip {
  color: var(--status-needs);
}
.row button {
  padding: 3px 10px;
  font-size: 12.5px;
}
.summary-card {
  margin-top: 10px;
  padding: 10px 12px;
  border-radius: var(--radius-control);
  background: var(--surface-raised);
}
.headline-text,
.details-text {
  margin: 0;
  white-space: pre-wrap;
  font-family: inherit;
}
.details-text {
  margin-top: 8px;
  color: var(--text-2);
}
.error {
  color: var(--status-failed);
}
.mono {
  font-family: var(--font-mono);
}
</style>
