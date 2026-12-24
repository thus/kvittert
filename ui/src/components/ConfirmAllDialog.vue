<script setup lang="ts">
import { ref, useId } from 'vue'

import { nameIn, type Books } from '../books'
import type { BankLine } from '../matching'
import { formatAmount } from '../money'
import { formatDay, t } from '../text'
import { useDialog } from '../useDialog'

/** What is suggested for several transactions, to look over before all of it is confirmed. */
const { books, rows } = defineProps<{ books: Books; rows: { line: BankLine; what: string }[] }>()
const emit = defineEmits<{ close: []; confirm: [] }>()
const id = useId()
/** Confirmed once it is closed, for what comes of it to be told on the page. */
let sure = false
const { hold, closed, close } = useDialog(ref(false), () => {
  if (sure) emit('confirm')
  emit('close')
})
function confirm() {
  sure = true
  close()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" @submit.prevent="confirm">
      <h2 :id="`${id}-heading`">{{ t.banking.confirmAllTitle(rows.length) }}</h2>
      <p>{{ t.banking.confirmAllText }}</p>
      <ul class="list" tabindex="0" :aria-labelledby="`${id}-heading`">
        <li v-for="{ line, what } in rows" :key="line.id">
          <div class="what">
            <p class="text">{{ line.description }}</p>
            <p class="small quiet">
              {{ formatDay(line.day) }} · {{ nameIn(books.accounts, line.account) }}
            </p>
            <p class="small found">{{ what }}</p>
          </div>
          <span class="amount">{{ formatAmount(line.amount) }}</span>
        </li>
      </ul>
      <div class="actions">
        <button type="button" class="btn" @click="close">{{ t.cancel }}</button>
        <button type="submit" class="btn primary">{{ t.banking.confirmAll(rows.length) }}</button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.stack {
  gap: 20px;
  min-height: 0;
  padding: 24px;
  overflow: auto;
}

li {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 14px;
}

.what {
  min-width: 0;
  overflow-wrap: anywhere;
}

.text {
  font-weight: 600;
}

.found {
  color: var(--ok);
}
</style>
