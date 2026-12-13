<script setup lang="ts">
/**
 * P19: a project's checks: the commands a coordinator's run_checks runs in an agent's worktree, in
 * order. Only the user sets them here; a coordinator can't choose what Chorus executes.
 */
import { ref, watch } from 'vue'
import { commands, unwrap, type Check } from '../../ipc'

const props = defineProps<{ projectId: number; name: string }>()
const emit = defineEmits<{ close: [] }>()

const rows = ref<Check[]>([])
const error = ref('')
const saved = ref('')
const busy = ref(false)

async function load(): Promise<void> {
  try {
    rows.value = await unwrap(commands.projectChecks(props.projectId))
    error.value = ''
  } catch (e) {
    error.value = String(e)
  }
}
watch(() => props.projectId, load, { immediate: true })

function add(): void {
  rows.value.push({ name: '', command: '', timeoutSecs: 600 })
}
function remove(i: number): void {
  rows.value.splice(i, 1)
}
async function save(): Promise<void> {
  busy.value = true
  saved.value = ''
  try {
    rows.value = await unwrap(commands.projectChecksSet(props.projectId, rows.value))
    error.value = ''
    saved.value = 'Saved.'
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <section class="checks" :aria-label="`${name} checks`">
    <header>
      <h3>Checks for {{ name }}</h3>
      <button class="quiet" @click="emit('close')">Close</button>
    </header>
    <p class="hint">
      A coordinator runs these in an agent's worktree before it accepts the work, one at a time, in this order. Each is one
      command line, run with <code>cmd /C</code>. Use the commands you run yourself, such as <code>npm test</code> or
      <code>cargo test</code>.
    </p>
    <p v-if="!rows.length" class="hint">No checks yet. Without them, a coordinator verifies by reading the report and the changes.</p>
    <div v-for="(c, i) in rows" :key="i" class="row">
      <input v-model="c.name" maxlength="60" placeholder="Name, such as Tests" aria-label="Check name" autocomplete="off" />
      <input v-model="c.command" class="mono" maxlength="2000" placeholder="Command, such as npm test" aria-label="Command" spellcheck="false" autocomplete="off" />
      <label class="secs">
        <input v-model.number="c.timeoutSecs" type="number" min="10" max="3600" aria-label="Time limit in seconds" />
        s
      </label>
      <button class="quiet danger" :aria-label="`Remove ${c.name || 'check'}`" @click="remove(i)">Remove</button>
    </div>
    <div class="actions">
      <button class="quiet" :disabled="rows.length >= 10" @click="add">Add a check</button>
      <button class="primary" :disabled="busy" @click="save">Save checks</button>
      <span v-if="saved" class="ok" role="status">{{ saved }}</span>
    </div>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
  </section>
</template>

<style scoped>
.checks {
  margin: 16px 0;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: var(--surface);
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
h3 {
  margin: 0;
  font-size: 15px;
}
.hint {
  color: var(--text-2);
  font-size: 13px;
  line-height: 1.5;
}
.row {
  display: grid;
  grid-template-columns: 180px 1fr auto auto;
  gap: 8px;
  align-items: center;
  margin-bottom: 6px;
}
.secs {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--text-muted);
}
.secs input {
  width: 80px;
}
.mono,
code {
  font-family: var(--font-mono);
}
.actions {
  display: flex;
  gap: 8px;
  align-items: center;
  margin-top: 8px;
}
.ok {
  color: var(--status-ready);
}
.error {
  color: var(--status-failed);
}
</style>
