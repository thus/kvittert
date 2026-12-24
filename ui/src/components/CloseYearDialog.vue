<script setup lang="ts">
import { computed, useId } from 'vue'

import { api } from '../api'
import { idOf, usePath, yearName, type Books } from '../books'
import { formatAmount } from '../money'
import { errorText, formatDay, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction, useLoad } from '../useLoad'
import { checksOf, type Remains } from '../closing'

/** Closes a year, once one has seen what remains to be done in it. */
const { books, year, lastDay } = defineProps<{ books: Books; year: number; lastDay: string }>()
const emit = defineEmits<{ close: []; changed: [] }>()

const id = useId()
const path = `${usePath()}/years/${String(year)}/closing`
const name = yearName(books, year)
const {
  data: remains,
  error: failed,
  reload,
} = useLoad(
  () => null,
  () => api.get<Remains>(path),
)
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  // It may be closed, though the answer never came.
  if (error.value) emit('changed')
  emit('close')
})
const checks = computed(() => (remains.value ? checksOf(books, year, lastDay, remains.value) : []))
const stopped = computed(() => checks.value.some(({ stops }) => stops))
const wrong = computed(() => error.value ?? failed.value)

/** Those of many are not all shown. */
const SHOWN = 10

async function save() {
  if (!remains.value || stopped.value) return
  if (await run(() => api.post(path))) {
    emit('changed')
    close()
  } else await reload()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ t.closing.title(name) }}</h2>
      <p>{{ t.closing.text }}</p>
      <p v-if="wrong" class="notice bad" role="alert">{{ errorText(wrong) }}</p>
      <section v-if="remains" class="stack tight" :aria-labelledby="`${id}-checks`">
        <h3 :id="`${id}-checks`">{{ t.closing.asOf(formatDay(lastDay)) }}</h3>
        <ul class="list">
          <li v-for="check in checks" :key="check.key">
            <span class="what">
              <RouterLink v-if="check.to" :to="check.to">{{ check.what }}</RouterLink>
              <template v-else>{{ check.what }}</template>
            </span>
            <span v-if="check.amount !== undefined" class="amount"
              >{{ formatAmount(check.amount) }} {{ t.kr }}</span
            >
            <span v-if="check.stops" class="tag due">{{ t.closing.first }}</span>
            <span v-if="check.unseen?.length" class="small quiet why">
              {{ t.balance.unseen }}
              <template v-for="(entry, at) in check.unseen.slice(0, SHOWN)" :key="entry.id"
                >{{ at > 0 ? ', ' : ''
                }}<RouterLink :to="`/entries/${entry.id}`">{{
                  idOf(books, entry)
                }}</RouterLink></template
              ><template v-if="check.unseen.length > SHOWN">
                {{ t.banking.more(check.unseen.length - SHOWN) }}</template
              >
            </span>
            <span v-if="check.hint" class="small quiet why">{{ check.hint }}</span>
          </li>
          <li v-if="checks.length === 0">{{ t.closing.nothing }}</li>
        </ul>
        <p v-if="stopped">{{ t.closing.stopped }}</p>
      </section>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy || !remains || stopped">
          {{ t.closing.close }}
        </button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(560px, calc(100vw - 32px));
}

form.stack {
  gap: 20px;
  padding: 24px;
  overflow: auto;
}

li {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 12px;
  padding: 10px 16px;
}

.why {
  flex: 0 0 100%;
}

.what {
  flex: 1 0 0;
  overflow-wrap: anywhere;
}
</style>
