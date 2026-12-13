<script setup lang="ts">
/**
 * A section with a clear header that opens and closes it (P20). The header is a full-width button
 * with a chevron, the title and an optional count; whether it is open is remembered per `id`.
 */
import { ref, watch } from 'vue'
import Icon from './Icon.vue'

const props = withDefaults(defineProps<{ id: string; title: string; count?: number | null; defaultOpen?: boolean }>(), {
  count: null,
  defaultOpen: false,
})

const KEY = `chorus.accordion.${props.id}`
function stored(): boolean {
  try {
    const v = localStorage.getItem(KEY)
    return v === null ? props.defaultOpen : v === '1'
  } catch {
    return props.defaultOpen
  }
}
const open = ref(stored())
watch(open, (v) => {
  try {
    localStorage.setItem(KEY, v ? '1' : '0')
  } catch {
    // Storage full or unavailable: the section still opens and closes, it just isn't remembered.
  }
})
const bodyId = `accordion-${props.id}`
</script>

<template>
  <section class="accordion" :class="{ open }">
    <button class="head" :aria-expanded="open" :aria-controls="bodyId" @click="open = !open">
      <Icon class="chev" name="chevronRight" :size="14" />
      <span class="title">{{ title }}</span>
      <span v-if="count !== null" class="count">{{ count }}</span>
    </button>
    <div v-show="open" :id="bodyId" class="body">
      <slot />
    </div>
  </section>
</template>

<style scoped>
.accordion {
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--surface);
}
.head {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--text-2);
  font-size: 12.5px;
  font-weight: 700;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  text-align: left;
  cursor: pointer;
}
.head:hover {
  background: var(--surface-raised);
  color: var(--text);
}
.chev {
  flex: none;
  transition: transform 0.15s ease;
  color: var(--text-muted);
}
.open .chev {
  transform: rotate(90deg);
}
.title {
  flex: 1;
}
.count {
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: var(--surface-chip);
  color: var(--text-muted);
  font-size: 11px;
  letter-spacing: 0;
}
.open .head {
  border-bottom-left-radius: 0;
  border-bottom-right-radius: 0;
  border-bottom: 1px solid var(--border);
}
.body {
  padding: 12px;
}
@media (prefers-reduced-motion: reduce) {
  .chev {
    transition: none;
  }
}
</style>
