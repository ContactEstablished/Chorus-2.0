<script setup lang="ts">
/**
 * P19 C1: a coordinator's assignments, plain. The header counts the agents, each row shows its
 * state, attempt and checklist progress (or "No plan yet"), and the user's moves sit where they
 * apply: Start, Start all and Dismiss on proposals; Continue, Stop and I'll take it at Needs you.
 * The latest end-of-turn summary sits below, headline first. C2 replaces this with the board.
 */
import { computed, onUnmounted, ref, watch } from 'vue'
import Icon from '../../components/Icon.vue'
import { commands, unwrap, type AssignmentView, type Board, type Decision, type SessionSummary } from '../../ipc'
import { useViewStore } from '../../stores/view'
import AgentBoard from './AgentBoard.vue'
import AgentReport from './AgentReport.vue'
import { fromAssignment, splitDone } from './agents'
import { choiceAfter, isCollapsed, isQuiet, needsAttention, readChoice, writeChoice, type CollapseChoice } from './coordinatorCollapse'
import { useDismissed } from './dismissedCards'

const props = defineProps<{ session: SessionSummary }>()
const view = useViewStore()

const board = ref<Board | null>(null)
const error = ref('')
const busy = ref(false)
const detailsOpen = ref(false)
const choice = ref<CollapseChoice>(readChoice(props.session.id))
watch(() => props.session.id, (id) => {
  board.value = null
  choice.value = readChoice(id)
})
function setChoice(next: CollapseChoice): void {
  choice.value = next
  writeChoice(props.session.id, next)
}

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
const cards = computed(() => list.value.map(fromAssignment))
const reportOpen = ref<number | null>(null)
const asking = computed(() => list.value.filter((a) => a.state === 'proposed' || a.state === 'needs-you'))
const proposals = computed(() => list.value.filter((a) => a.state === 'proposed'))
const attention = computed(() => needsAttention(list.value))
const { dismissed } = useDismissed()
// Null until this session's board has loaded, so a load never reads as "the work just finished".
const quiet = computed<boolean | null>(() =>
  board.value ? isQuiet(cards.value.length, splitDone(cards.value, dismissed.value).active.length, asking.value.length) : null,
)
watch(quiet, (now, before) => {
  const next = choiceAfter(choice.value, before ?? null, now)
  if (next !== choice.value) setChoice(next)
})
const collapsed = computed(() => isCollapsed(choice.value, quiet.value === true))
function toggle(): void {
  setChoice(collapsed.value ? 'expanded' : 'collapsed')
}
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
  const stopped = count('stopped') + count('taken-over')
  if (stopped) parts.push(`${stopped} stopped`)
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
</script>

<template>
  <section v-if="board && board.role === 'coordinator'" class="coord" :class="{ collapsed, attention: collapsed && attention }" aria-label="Assignments">
    <header class="head">
      <strong>{{ headline }}</strong>
      <span v-if="overall && overall.total" class="muted">
        · {{ overall.done }} of {{ overall.total }} steps<template v-if="overall.withoutPlan"> · {{ overall.withoutPlan }} without a plan</template>
      </span>
      <span class="muted">· {{ board.working }} of {{ board.maxWorking }} agents at once</span>
      <span class="spacer" />
      <span v-if="collapsed && attention" class="badge" role="status">{{ asking.length }} need{{ asking.length === 1 ? 's' : '' }} you</span>
      <button v-if="proposals.length > 1" class="primary" :disabled="busy" @click="startAll">Start all</button>
      <button class="quiet toggle" :aria-label="collapsed ? 'Expand agents' : 'Collapse agents'" :aria-expanded="!collapsed" :title="collapsed ? 'Expand agents' : 'Collapse agents'" @click="toggle">
        <Icon :name="collapsed ? 'chevronRight' : 'chevronDown'" :size="16" />
      </button>
    </header>
    <div v-if="overall && overall.total" class="bar" aria-hidden="true"><span :style="{ width: `${(100 * overall.done) / overall.total}%` }" /></div>
    <p v-if="error" class="error" role="alert">{{ error }}</p>

    <div v-show="!collapsed" class="body">
    <ul v-if="asking.length" class="rows" aria-label="Waiting on you">
      <li v-for="a in asking" :key="a.id" class="row" :class="`s-${a.state}`">
        <span class="label mono">{{ a.label }}</span>
        <span class="summary" :title="a.brief">{{ a.summary }}</span>
        <span class="chip">{{ LABEL[a.state] ?? a.state }}</span>
        <span v-if="a.attempt > 1" class="muted">attempt {{ a.attempt }} of {{ a.allowed }}</span>
        <span class="spacer" />
        <template v-if="a.state === 'proposed'">
          <button class="primary" :disabled="busy" @click="start(a)">Start</button>
          <button class="quiet" :disabled="busy" @click="dismiss(a)">Dismiss</button>
        </template>
        <template v-else>
          <button class="primary" :disabled="busy" :title="'The same assignment gets 5 more attempts'" @click="decide(a, 'continue')">Continue</button>
          <button :disabled="busy" title="It ends, and its work isn't used" @click="decide(a, 'stop')">Stop</button>
          <button :disabled="busy" title="Its agent becomes your own session" @click="decide(a, 'take-over')">I'll take it</button>
        </template>
      </li>
    </ul>

    <AgentBoard v-if="cards.length" class="agents" heading="Agents" :cards="cards" @open="reportOpen = $event" />

    <article v-if="summary && !collapsed" class="summary-card">
      <pre class="headline-text">{{ summary.headline }}</pre>
      <button v-if="summary.details" class="quiet link" @click="detailsOpen = !detailsOpen">{{ detailsOpen ? 'Hide details' : 'Details' }}</button>
      <pre v-if="detailsOpen" class="details-text">{{ summary.details }}</pre>
    </article>
    </div>
    <AgentReport v-if="reportOpen !== null" :cards="cards" :index="reportOpen" :session-id="session.id" @move="reportOpen = $event" @close="reportOpen = null" @session="view.openSession($event)" />

  </section>
</template>

<style scoped>
.coord {
  /* Shrinks before the conversation does (SessionView keeps room for the composer). */
  flex: 0 1 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
  margin: 0 20px 8px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: var(--surface);
  font-size: 13px;
}
.head {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.spacer {
  flex: 1;
}
.coord.attention {
  border-color: var(--status-needs);
  box-shadow: inset 0 0 0 1px var(--status-needs);
}
.badge {
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: var(--surface-chip);
  color: var(--status-needs);
  font-size: 12px;
  font-weight: 600;
}
.toggle {
  display: inline-flex;
  align-items: center;
  padding: 2px 6px;
}
.body {
  flex: 0 1 auto;
  min-height: 0;
  max-height: 45vh;
  overflow-y: auto;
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
  flex: none;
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
.agents {
  margin-top: 10px;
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
