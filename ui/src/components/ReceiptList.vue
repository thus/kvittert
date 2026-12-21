<script setup lang="ts">
import { usePath, type Receipt } from '../books'
import { formatSize } from '../files'
import { t } from '../text'

/** Receipts, each opened in a tab of its own. With `removable`, they can be taken away. */
defineProps<{ receipts: Receipt[]; removable?: boolean }>()
const emit = defineEmits<{ remove: [receipt: Receipt] }>()
const path = usePath()
</script>

<template>
  <ul class="plain">
    <li v-for="receipt in receipts" :key="receipt.id">
      <a :href="`${path}/receipts/${receipt.id}`" target="_blank" rel="noopener">
        <img
          v-if="receipt.mediaType.startsWith('image/')"
          :src="`${path}/receipts/${receipt.id}`"
          alt=""
          loading="lazy"
        />
        <span v-else class="kind" aria-hidden="true">PDF</span>
        <span class="name">{{ receipt.name }}</span>
      </a>
      <span class="quiet small">{{ formatSize(receipt.size, t.locale) }}</span>
      <button
        v-if="removable"
        type="button"
        class="btn small"
        :aria-label="t.entry.removeReceipt(receipt.name)"
        @click="emit('remove', receipt)"
      >
        {{ t.takeAway }}
      </button>
    </li>
  </ul>
</template>

<style scoped>
ul {
  display: grid;
  gap: 8px;
}

li {
  display: flex;
  align-items: center;
  gap: 12px;
}

a {
  display: flex;
  flex: 1;
  align-items: center;
  gap: 12px;
  min-width: 0;
  text-decoration: none;
}

img,
.kind {
  flex: none;
  width: 56px;
  height: 56px;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--sunken);
  object-fit: cover;
}

.kind {
  display: grid;
  place-content: center;
  color: var(--ink-2);
  font-size: 13px;
  font-weight: 650;
}

.name {
  text-decoration: underline;
  text-underline-offset: 2px;
  overflow-wrap: anywhere;
}

li > :not(a) {
  flex: none;
}
</style>
