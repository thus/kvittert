<script setup lang="ts">
import { computed, ref, useId, watchEffect } from 'vue'

import { api } from '../api'
import { idOf, isUnpaid, loadBooks, nameIn, usePath, yearOf, type Entry, years } from '../books'
import EntryRows from '../components/EntryRows.vue'
import LoadFailed from '../components/LoadFailed.vue'
import PayDialog from '../components/PayDialog.vue'
import YearField from '../components/YearField.vue'
import { focusPage, followFocus } from '../focus'
import { formatAmount } from '../money'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { useLoad } from '../useLoad'
import { useYear } from '../useYear'

/** What people have paid themselves: what is to be paid back, and what is. */
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const id = useId()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const {
  data: outlays,
  error: outlaysError,
  reload,
} = useLoad(
  () => null,
  async () => (await api.get<Entry[]>(`${path}/entries`)).filter(({ kind }) => kind === 'outlay'),
)
const unpaid = computed(() => (outlays.value ?? []).filter(isUnpaid))
const year = useYear(books)
/** By when they were paid, which can be the year after they were bought. */
const paid = computed(() =>
  (outlays.value ?? []).filter(
    ({ paidBy }) => paidBy && books.value && yearOf(books.value, paidBy.day) === year.value,
  ),
)
const failed = computed(() => booksError.value ?? outlaysError.value)
const ready = computed(() => books.value !== undefined && outlays.value !== undefined)
followFocus(() => ready.value)
watchEffect(() => {
  document.title = `${t.outlays} - ${t.app}`
})

const chosen = ref<string[]>([])
const paying = ref<Entry[]>()
const together = computed(() => unpaid.value.filter((entry) => chosen.value.includes(entry.id)))
const total = computed(() => together.value.reduce((sum, each) => sum - each.total, 0))
const told = ref<() => string>()
async function copy(entry: Entry) {
  told.value = undefined
  if (!books.value) return
  try {
    await navigator.clipboard.writeText(idOf(books.value, entry))
    told.value = () => t.entry.copied
  } catch {
    told.value = () => t.entry.notCopied
  }
}
async function reloadAll() {
  await Promise.all([reloadBooks(), reload()])
}
async function done() {
  chosen.value = []
  await reloadAll()
  if (failed.value) return
  told.value = () => t.outlay.recorded
  // The button that was pressed is gone with its row.
  void focusPage()
}
</script>

<template>
  <LoadFailed v-if="!ready && failed" :error="failed" @retry="reloadAll" />
  <main v-else-if="books && ready" id="main" class="page medium stack" tabindex="-1">
    <div class="head">
      <h1>{{ t.outlays }}</h1>
      <RouterLink v-if="treasurer" to="/entries/new?kind=outlay" class="btn primary">{{
        t.newOutlay
      }}</RouterLink>
    </div>
    <p v-if="failed" class="notice bad" role="alert">{{ errorText(failed) }}</p>
    <section class="stack tight" :aria-labelledby="`${id}-unpaid`">
      <h2 :id="`${id}-unpaid`">{{ t.outlay.unpaid }}</h2>
      <p v-if="unpaid.length === 0" class="empty">{{ t.outlay.noneUnpaid }}</p>
      <template v-else>
        <p v-if="treasurer" class="hint">{{ t.outlay.hint }}</p>
        <ul class="list">
          <li v-for="entry in unpaid" :key="entry.id" class="linked">
            <label v-if="treasurer" class="choose">
              <input v-model="chosen" type="checkbox" :value="entry.id" />
              <span class="sr-only">{{ t.outlay.choose(idOf(books, entry)) }}</span>
            </label>
            <div class="what">
              <p>
                <RouterLink :to="`/entries/${entry.id}`" class="whole-link">{{
                  entry.description
                }}</RouterLink>
              </p>
              <p class="small quiet">
                {{ entry.party }} · {{ formatDay(entry.day) }} ·
                {{ t.outlay.from(nameIn(books.accounts, entry.payFrom)) }}
              </p>
            </div>
            <span class="id">
              <span>{{ idOf(books, entry) }}</span>
              <button
                type="button"
                class="btn small"
                :aria-label="`${t.copy} ${idOf(books, entry)}`"
                @click="copy(entry)"
              >
                {{ t.copy }}
              </button>
            </span>
            <span class="amount sum">{{ formatAmount(-entry.total) }}</span>
            <button
              v-if="treasurer"
              type="button"
              class="btn small pay"
              :aria-label="`${t.pay.register} ${idOf(books, entry)}`"
              @click="paying = [entry]"
            >
              {{ t.pay.register }}
            </button>
          </li>
        </ul>
        <div v-if="together.length > 1" class="row">
          <strong role="status">{{ t.outlay.chosen(together.length, formatAmount(total)) }}</strong>
          <button type="button" class="btn primary" @click="paying = together">
            {{ t.pay.register }}
          </button>
        </div>
      </template>
      <p role="status">{{ told?.() }}</p>
    </section>
    <section class="stack tight" :aria-labelledby="`${id}-paid`">
      <div class="head">
        <h2 :id="`${id}-paid`">{{ t.outlay.paid }}</h2>
        <YearField v-model="year" :books="books" :years="years(books)" />
      </div>
      <EntryRows
        v-if="paid.length > 0"
        :books="books"
        :entries="paid"
        :part="(entry) => -entry.total"
      />
      <p v-else class="empty">{{ t.outlay.nonePaid }}</p>
    </section>
    <PayDialog
      v-if="paying"
      :books="books"
      :outlays="paying"
      @paid="done"
      @close="paying = undefined"
    />
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 16px;
  padding: 12px 20px;
}

.choose {
  position: relative;
  z-index: 1;
  display: grid;
  place-content: center;
  width: 32px;
  height: 32px;
  margin: 0 -8px;
  cursor: pointer;
}

.what {
  flex: 1 1 12rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.id {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}

.sum {
  min-width: 90px;
  font-weight: 600;
}

[role='status']:empty {
  display: none;
}

@media (max-width: 800px) {
  li {
    padding: 12px 14px;
  }

  .choose {
    width: 44px;
    height: 44px;
    margin: 0 -14px;
  }

  .what {
    flex-basis: calc(100% - 160px);
  }

  .sum {
    min-width: 0;
  }

  .id {
    order: 1;
  }

  .pay {
    order: 2;
    margin-left: auto;
  }
}
</style>
