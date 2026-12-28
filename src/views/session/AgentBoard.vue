<script setup lang="ts">
/**
 * P19 S2: delegated work as a grid of cards (or a compact list), one card per agent, updated in
 * place. The header counts the agents and how many reports are in; a card opens its report.
 * Columns follow the space the board has, not the window, so the details panel reflows it.
 * Finished cards (accepted, stopped, failed) and cards the user set aside move into a folded Done
 * drawer of one-line rows; only work that is running or needs the user stays as a full card.
 */
import { computed, ref, watch } from 'vue'
import Icon from '../../components/Icon.vue'
import { STATE_LABEL, canDismiss, doneSummary, reportsIn, splitDone, type AgentCard } from './agents'
import { useDismissed } from './dismissedCards'

const props = defineProps<{ cards: AgentCard[]; heading?: string }>()
const emit = defineEmits<{ open: [index: number] }>()

const KEY = 'chorus.agents.layout'
function stored(): 'cards' | 'list' {
  try {
    return localStorage.getItem(KEY) === 'list' ? 'list' : 'cards'
  } catch {
    return 'cards'
  }
}
const layout = ref<'cards' | 'list'>(stored())
watch(layout, (v) => {
  try {
    localStorage.setItem(KEY, v)
  } catch {
    // Not remembered; the toggle still works.
  }
})

let boards = 0
const bodyId = `done-body-${++boards}`
const OPEN_KEY = 'chorus.agents.doneOpen'
function storedOpen(): boolean {
  try {
    return localStorage.getItem(OPEN_KEY) === '1'
  } catch {
    return false
  }
}
const doneOpen = ref(storedOpen())
watch(doneOpen, (v) => {
  try {
    localStorage.setItem(OPEN_KEY, v ? '1' : '0')
  } catch {
    // Not remembered; the drawer still works.
  }
})
const { dismissed, dismiss, restore } = useDismissed()
const split = computed(() => splitDone(props.cards, dismissed.value))
const doneText = computed(() => doneSummary(split.value.done))
const tally = computed(() => reportsIn(props.cards))
const pct = (c: AgentCard) => (c.steps && c.steps[1] ? Math.round((100 * c.steps[0]) / c.steps[1]) : null)
const flagged = (c: AgentCard) => c.state === 'failed' || c.state === 'stopped' || c.state === 'needs-you'
const setAside = (c: AgentCard) => canDismiss(c) && dismissed.value.has(c.key)
</script>

<template>
  <section class="board" aria-label="Sub-agents">
    <header class="toolbar">
      <h2>{{ heading ?? 'Sub-agents' }}</h2>
      <span class="counter">{{ cards.length }}</span>
      <span class="track" aria-hidden="true"><i :style="{ width: `${tally.total ? (100 * tally.done) / tally.total : 0}%` }" /></span>
      <span class="muted">{{ tally.done }} of {{ tally.total }} reports in</span>
      <span class="spacer" />
      <div v-if="split.active.length" class="seg" role="group" aria-label="Layout">
        <button :class="{ active: layout === 'cards' }" :aria-pressed="layout === 'cards'" @click="layout = 'cards'">Cards</button>
        <button :class="{ active: layout === 'list' }" :aria-pressed="layout === 'list'" @click="layout = 'list'">List</button>
      </div>
    </header>
    <div v-if="split.active.length" class="grid" :class="layout">
      <div v-for="{ card: c, index: i } in split.active" :key="c.key" class="cell" :class="{ 'has-dismiss': canDismiss(c) }">
        <button class="agent" :class="`s-${c.state}`" aria-haspopup="dialog" @click="emit('open', i)">
          <span class="top">
            <span class="who"><span class="square">{{ c.letter }}</span>Agent {{ c.letter }}</span>
            <span class="pill"><span class="dot" :class="{ pulse: c.state === 'working' }" />{{ STATE_LABEL[c.state] }}</span>
          </span>
          <span class="mid">
            <span class="title">{{ c.title }}</span>
            <span class="brief">{{ c.brief }}</span>
          </span>
          <span class="foot">
            <template v-if="c.state === 'working'">
              <span v-if="pct(c) !== null" class="metric"><span class="track"><i :style="{ width: `${pct(c)}%` }" /></span>{{ c.steps![0] }} of {{ c.steps![1] }} steps</span>
              <span v-else class="metric muted">No plan yet</span>
              <Icon name="chevronRight" :size="15" class="chev" />
            </template>
            <template v-else>
              <span class="signal" :class="{ flag: flagged(c) }"><Icon :name="flagged(c) ? 'alert' : 'check'" :size="14" />{{ c.signal ?? STATE_LABEL[c.state] }}</span>
              <span class="open">Report <Icon name="chevronRight" :size="14" /></span>
            </template>
          </span>
        </button>
        <button v-if="canDismiss(c)" class="dismiss" :aria-label="`Move Agent ${c.letter} to Done`" title="Move to Done" @click="dismiss(c.key)">
          <Icon name="close" :size="14" />
        </button>
      </div>
    </div>
    <section v-if="split.done.length" class="done" aria-label="Done">
      <button class="acc-head" :aria-expanded="doneOpen" :aria-controls="bodyId" @click="doneOpen = !doneOpen">
        <Icon :name="doneOpen ? 'chevronDown' : 'chevronRight'" :size="14" />
        <span class="acc-title">Done</span>
        <span class="counter">{{ split.done.length }}</span>
        <span class="acc-sum">{{ doneText }}</span>
      </button>
      <ul v-if="doneOpen" :id="bodyId" class="done-rows">
        <li v-for="{ card: c, index: i } in split.done" :key="c.key" class="done-row" :class="`s-${c.state}`">
          <button class="row-main" aria-haspopup="dialog" @click="emit('open', i)">
            <span class="square sm">{{ c.letter }}</span>
            <span class="row-title" :title="c.title">{{ c.title }}</span>
            <span class="pill"><span class="dot" />{{ STATE_LABEL[c.state] }}</span>
            <span class="open">Report <Icon name="chevronRight" :size="14" /></span>
          </button>
          <button v-if="setAside(c)" class="restore" :aria-label="`Move Agent ${c.letter} back to the board`" title="Move back to the board" @click="restore(c.key)">
            <Icon name="restore" :size="14" />
          </button>
        </li>
      </ul>
    </section>
  </section>
</template>

<style scoped>
.board { container-type: inline-size; display: grid; gap: 12px; }
.toolbar { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
.toolbar h2 { margin: 0; font-size: 16px; letter-spacing: -0.2px; }
.counter { display: inline-flex; min-width: 22px; justify-content: center; padding: 0 7px; border-radius: var(--radius-pill); background: var(--surface-chip); color: var(--text-2); font-size: 12px; font-weight: 600; }
.track { display: block; height: 5px; border-radius: 20px; background: var(--border-strong); overflow: hidden; }
.toolbar > .track { width: 112px; }
.track i { display: block; height: 100%; border-radius: inherit; background: var(--accent); }
.muted { color: var(--text-muted); font-size: 13px; }
.spacer { flex: 1; }
.seg { display: flex; gap: 2px; padding: 3px; border: 1px solid var(--border); border-radius: 9px; background: var(--bg); }
.seg button { padding: 3px 12px; border: 0; border-radius: 6px; background: none; color: var(--text-muted); font-size: 12.5px; font-weight: 600; }
.seg button.active { background: var(--surface-raised); color: var(--text); box-shadow: inset 0 0 0 1px var(--border-strong); }

.grid { display: grid; gap: 14px; grid-template-columns: 1fr; }
@container (min-width: 520px) { .grid.cards { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
@container (min-width: 820px) { .grid.cards { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
@container (min-width: 1100px) { .grid.cards { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
.grid.list { gap: 8px; }

.agent { display: flex; flex-direction: column; align-items: stretch; min-width: 0; padding: 16px 17px 13px; text-align: left; background: var(--surface); border: 1px solid var(--border); border-radius: 14px; color: var(--text); transition: border-color 0.12s, background 0.12s; }
.agent:hover, .agent:focus-visible { background: var(--surface-raised); border-color: var(--accent-line); }
.top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.who { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 600; color: var(--text-2); }
.square { display: inline-grid; place-items: center; width: 26px; height: 26px; border-radius: 8px; font-size: 11.5px; font-weight: 700; color: #e7c3a4; background: color-mix(in srgb, #e7c3a4 12%, transparent); }
.pill { --tone: var(--status-working); display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border-radius: var(--radius-pill); font-size: 12px; font-weight: 600; white-space: nowrap; color: var(--tone); background: color-mix(in srgb, var(--tone) 12%, transparent); }
.pill .dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
.s-reported .pill, .s-verifying .pill { --tone: var(--accent); }
.s-accepted .pill { --tone: var(--status-ready); }
.s-needs-you .pill { --tone: var(--status-needs); }
.s-failed .pill, .s-stopped .pill { --tone: var(--status-failed); }
.s-proposed .pill { --tone: var(--text-2); }
.mid { flex: 1; display: block; padding: 14px 0 13px; }
.title { display: block; margin-bottom: 6px; font-size: 16px; font-weight: 600; line-height: 1.3; letter-spacing: -0.2px; }
.brief { display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; min-height: 3em; font-size: 13.5px; line-height: 1.5; color: var(--text-2); }
.foot { display: flex; align-items: center; gap: 9px; min-height: 32px; padding-top: 11px; border-top: 1px solid var(--border); font-size: 12.5px; }
.metric { flex: 1; display: flex; align-items: center; gap: 10px; color: var(--text-2); white-space: nowrap; }
.metric .track { flex: 1; min-width: 38px; }
.metric .track i { background: var(--status-working); }
.chev { color: var(--text-muted); }
.signal { display: flex; align-items: center; gap: 6px; color: var(--text-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.signal.flag { color: var(--status-needs); }
.open { margin-left: auto; display: flex; align-items: center; gap: 4px; color: var(--accent); font-weight: 600; }

.list .agent { display: grid; grid-template-columns: 200px minmax(0, 1fr) 220px; align-items: center; gap: 20px; padding: 12px 16px; }
.list .top { flex-direction: column; align-items: flex-start; gap: 6px; }
.list .mid { padding: 0; }
.list .title { font-size: 14.5px; margin: 0 0 2px; }
.list .brief { min-height: 0; -webkit-line-clamp: 2; line-clamp: 2; font-size: 13px; }
.list .foot { padding: 0; border: 0; }
@container (max-width: 760px) {
  .list .agent { grid-template-columns: minmax(0, 1fr); gap: 8px; }
  .list .top { flex-direction: row; align-items: center; }
  .toolbar > .track { display: none; }
}
.cell { position: relative; display: grid; min-width: 0; }
.agent.s-needs-you, .agent.s-proposed { border-color: var(--status-needs); box-shadow: inset 0 0 0 1px var(--status-needs); }
.has-dismiss .top { padding-right: 30px; }
.list .has-dismiss .agent { padding-right: 46px; }
.dismiss, .restore { display: inline-grid; place-items: center; width: 26px; height: 26px; padding: 0; border: 0; border-radius: 7px; background: none; color: var(--text-muted); }
.dismiss { position: absolute; top: 15px; right: 12px; }
.dismiss:hover, .dismiss:focus-visible, .restore:hover, .restore:focus-visible { background: var(--surface-chip); color: var(--text); }
.done { display: grid; gap: 8px; }
.acc-sum { overflow: hidden; color: var(--text-muted); font-weight: 400; white-space: nowrap; text-overflow: ellipsis; }
.done-rows { display: grid; gap: 4px; margin: 0; padding: 0; list-style: none; }
.done-row { display: flex; align-items: center; gap: 4px; min-width: 0; }
.row-main { flex: 1; display: flex; align-items: center; gap: 10px; min-width: 0; height: 36px; padding: 0 12px; border: 1px solid var(--border); border-radius: 9px; background: var(--surface); color: var(--text); font-size: 13px; text-align: left; }
.row-main:hover, .row-main:focus-visible { background: var(--surface-raised); border-color: var(--accent-line); }
.square.sm { width: 22px; height: 22px; border-radius: 6px; font-size: 10.5px; flex: none; }
.row-title { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font-weight: 600; }
.row-main .pill { padding: 2px 8px; font-size: 11.5px; }
.row-main .open { margin-left: 0; font-size: 12.5px; }
.acc-head { display: flex; align-items: center; gap: 8px; width: 100%; height: 34px; padding: 0 12px; border: 1px solid var(--border); border-radius: 9px; background: var(--surface); color: var(--text-2); font-size: 13px; font-weight: 600; text-align: left; }
.acc-head:hover, .acc-head:focus-visible { background: var(--surface-raised); border-color: var(--accent-line); }
.acc-title { flex: 0 1 auto; }
</style>
