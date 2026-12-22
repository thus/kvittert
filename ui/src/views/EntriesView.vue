<script setup lang="ts">
import { computed, useId, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { api } from '../api'
import { idOf, loadBooks, nameIn, usePath, yearName, yearOf, years, type Entry } from '../books'
import EntryRows from '../components/EntryRows.vue'
import LoadFailed from '../components/LoadFailed.vue'
import { followFocus } from '../focus'
import { formatAmount, parseAmount } from '../money'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { useLoad } from '../useLoad'

/** All entries of a year. What is chosen is in the address, to come back to and to send. */
const route = useRoute()
const router = useRouter()
const id = useId()
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const ALL = 'all'

const query = (name: string) => {
  const value = route.query[name]
  return typeof value === 'string' ? value : ''
}
/** What is chosen of `name`, kept in the address. */
const chosen = (name: string) =>
  computed({
    get: () => query(name),
    set: (value: string) => {
      void router.replace({ query: { ...route.query, [name]: value || undefined } })
    },
  })
const account = chosen('account')
const category = chosen('category')
const activity = chosen('activity')
const search = chosen('q')

const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const now = computed(() => (books.value ? String(yearOf(books.value, books.value.today)) : ''))
const year = computed({
  get: () => query('year') || String(books.value ? (years(books.value)[0] ?? now.value) : ''),
  set: (value) => {
    void router.replace({ query: { ...route.query, year: value } })
  },
})
const {
  data: loaded,
  error: entriesError,
  reload,
} = useLoad(
  () => year.value,
  async () => {
    const of = year.value
    if (of === '') return undefined
    const query = of === ALL ? '' : `?year=${encodeURIComponent(of)}`
    return { of, entries: await api.get<Entry[]>(`${path}/entries${query}`) }
  },
)
/** Of the year chosen, rather than of the last one until they are there. */
const entries = computed(() => (loaded.value?.of === year.value ? loaded.value.entries : undefined))
const failed = computed(() => booksError.value ?? entriesError.value)
followFocus(() => loaded.value !== undefined)
watchEffect(() => {
  document.title = `${t.entries} - ${t.app}`
})

const filtered = computed(
  () => !!(account.value || category.value || activity.value || search.value.trim()),
)
/** The lines of an entry that are of what is chosen. */
const matching = (entry: Entry) =>
  entry.lines.filter(
    (line) =>
      (!category.value || line.category === category.value) &&
      (!activity.value || line.activity === activity.value),
  )
/** Whether only some lines of entries are asked for. */
const ofLines = computed(() => !!(category.value || activity.value))
const plain = (text: string) => text.toLocaleLowerCase(t.locale).replace(/\s+/g, ' ').trim()
/** All that an entry can be found by. */
function wordsOf(entry: Entry): string {
  if (!books.value) return ''
  const amounts = [entry.total, ...entry.lines.map(({ amount }) => amount)].flatMap((amount) => {
    const text = formatAmount(Math.abs(amount))
    return [text, text.replace(/\s/g, '')]
  })
  const names = entry.lines.flatMap((line) => [
    nameIn(books.value?.categories ?? [], line.category),
    nameIn(books.value?.activities ?? [], line.activity),
  ])
  return plain(
    [idOf(books.value, entry), entry.description, entry.party ?? '', ...names, ...amounts].join(
      '\n',
    ),
  )
}
/** Whether it is of `amount`, in all or in part, however that is written. */
const has = (entry: Entry, amount: number) =>
  [entry.total, ...entry.lines.map((line) => line.amount)].some((each) => Math.abs(each) === amount)
const shown = computed(() => {
  const words = plain(search.value)
  const amount = parseAmount(search.value)
  return (entries.value ?? []).filter(
    (entry) =>
      (!account.value ||
        entry.payFrom === account.value ||
        entry.postings.some((each) => each.account === account.value)) &&
      (ofLines.value ? matching(entry).length > 0 : true) &&
      (wordsOf(entry).includes(words) || (amount !== undefined && has(entry, amount))),
  )
})
const part = (entry: Entry) =>
  ofLines.value ? matching(entry).reduce((sum, { amount }) => sum + amount, 0) : entry.total
const sums = computed(() => {
  const kinds = new Map(books.value?.categories.map(({ id, kind }) => [id, kind]))
  let [income, expenses] = [0, 0]
  for (const line of shown.value.flatMap(matching)) {
    if (kinds.get(line.category) === 'income') income += line.amount
    else expenses += line.amount
  }
  return { income, expenses }
})

function clear() {
  void router.replace({ query: query('year') ? { year: query('year') } : {} })
}
</script>

<template>
  <LoadFailed
    v-if="(!books || !loaded) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && loaded" id="main" class="page medium stack" tabindex="-1">
    <div class="head">
      <h1>{{ t.entries }}</h1>
      <RouterLink v-if="treasurer" to="/entries/new" class="btn primary">{{
        t.newEntry
      }}</RouterLink>
    </div>
    <p v-if="failed" class="notice bad" role="alert">{{ errorText(failed) }}</p>
    <div class="filters" role="search">
      <div class="field wide">
        <label :for="`${id}-search`">{{ t.list.search }}</label>
        <input
          :id="`${id}-search`"
          v-model="search"
          type="search"
          autocomplete="off"
          :placeholder="t.list.searchHint"
        />
      </div>
      <div class="field">
        <label :for="`${id}-year`">{{ t.list.year }}</label>
        <select :id="`${id}-year`" v-model="year">
          <option v-for="each in years(books)" :key="each" :value="String(each)">
            {{ yearName(books, each) }}
          </option>
          <option :value="ALL">{{ t.list.allYears }}</option>
        </select>
      </div>
      <div class="field">
        <label :for="`${id}-account`">{{ t.list.account }}</label>
        <select :id="`${id}-account`" v-model="account">
          <option value="">{{ t.list.all }}</option>
          <option v-for="each in books.accounts" :key="each.id" :value="each.id">
            {{ each.name }}
          </option>
        </select>
      </div>
      <div class="field">
        <label :for="`${id}-category`">{{ t.list.category }}</label>
        <select :id="`${id}-category`" v-model="category">
          <option value="">{{ t.list.all }}</option>
          <optgroup
            v-for="kind in ['income', 'expense'] as const"
            :key="kind"
            :label="t.setting[kind]"
          >
            <option
              v-for="each in books.categories.filter((one) => one.kind === kind)"
              :key="each.id"
              :value="each.id"
            >
              {{ each.name }}
            </option>
          </optgroup>
        </select>
      </div>
      <div class="field">
        <label :for="`${id}-activity`">{{ t.list.activity }}</label>
        <select :id="`${id}-activity`" v-model="activity">
          <option value="">{{ t.list.all }}</option>
          <option v-for="each in books.activities" :key="each.id" :value="each.id">
            {{ each.name }}{{ each.day ? ` (${formatDay(each.day)})` : '' }}
          </option>
        </select>
      </div>
    </div>
    <div v-if="entries" class="sums">
      <p class="quiet" role="status">{{ t.list.count(shown.length) }}</p>
      <dl>
        <div>
          <dt>{{ t.list.income }}</dt>
          <dd class="amount">{{ formatAmount(sums.income) }}</dd>
        </div>
        <div>
          <dt>{{ t.list.expenses }}</dt>
          <dd class="amount">{{ formatAmount(sums.expenses) }}</dd>
        </div>
        <div>
          <dt>{{ t.list.result }}</dt>
          <dd class="amount result">{{ formatAmount(sums.income + sums.expenses) }}</dd>
        </div>
      </dl>
    </div>
    <EntryRows v-if="entries && shown.length > 0" :books="books" :entries="shown" :part="part" />
    <p v-else-if="entries && filtered" class="empty">
      {{ t.list.none }}
      <button type="button" class="link" @click="clear">{{ t.list.clear }}</button>
    </p>
    <p v-else-if="entries" class="empty">{{ t.list.nothing }}</p>
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

.stack {
  gap: 20px;
}

.filters {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
}

.wide {
  grid-column: 1 / -1;
}

.sums,
dl {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 20px;
}

.sums {
  justify-content: space-between;
}

dl > div {
  display: flex;
  gap: 6px;
}

dt {
  color: var(--ink-2);
}

.result {
  font-weight: 650;
}

@media (max-width: 640px) {
  .filters {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
