<script setup lang="ts">
import { computed, useId, watchEffect } from 'vue'

import { api, type Organization } from '../api'
import { loadBooks, moneyIn, usePath, yearName, yearOf, type Entry } from '../books'
import EntryRows from '../components/EntryRows.vue'
import LoadFailed from '../components/LoadFailed.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { resultOf, type Report } from '../reports'
import { t } from '../text'
import { useLoad } from '../useLoad'
import { loadOfYear } from '../useYear'

/** What is in each account, and what was recorded last. */
const { organization } = defineProps<{ organization: Organization }>()
const id = useId()
const path = usePath()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const {
  data: entries,
  error: entriesError,
  reload,
} = useLoad(
  () => null,
  () => api.get<Entry[]>(`${path}/entries`),
)
const year = computed(() => (books.value ? yearOf(books.value, books.value.today) : 0))
const {
  data: report,
  error: reportError,
  reload: reloadReport,
} = loadOfYear(year, (of) => api.get<Report>(`${path}/reports/${String(of)}`))
const failed = computed(() => booksError.value ?? entriesError.value ?? reportError.value)
followFocus(() => books.value !== undefined && entries.value !== undefined && !!report.value)
watchEffect(() => {
  document.title = `${t.overview} - ${t.app}`
})

/** One that is closed only while there is money in it. */
const accounts = computed(() =>
  (books.value?.accounts ?? []).filter(
    ({ kind, closed, balance }) => (!closed && kind !== 'owed') || balance !== 0,
  ),
)
const total = computed(() => accounts.value.reduce((sum, { balance }) => sum + balance, 0))
const ready = computed(
  () => !!books.value && moneyIn(books.value).length > 0 && books.value.categories.length > 0,
)
/** What there is to do before the accounts are in use, and whether it is done. */
const steps = computed(() => {
  const now = books.value
  if (!now) return []
  const { begin } = t
  return [
    {
      to: '/settings',
      name: begin.accounts,
      hint: begin.accountsHint,
      done: moneyIn(now).length > 0,
    },
    {
      to: '/settings',
      name: begin.categories,
      hint: begin.categoriesHint,
      done: now.categories.length > 0,
    },
    {
      to: '/activities',
      name: begin.activities,
      hint: begin.activitiesHint,
      done: now.activities.length > 0,
    },
    {
      to: '/bank',
      name: begin.bank,
      hint: begin.bankHint,
      // A budget settles them too.
      done: now.used || now.unrecorded > 0 || (now.settled && now.budgets.length === 0),
    },
  ]
})
const begun = computed(() => ready.value && steps.value.at(-1)?.done === true)
/** What the year has come to, once there is something to tell. */
const result = computed(() => {
  const found = books.value && report.value && resultOf(books.value, report.value)
  return found && found.income.rows.length + found.expense.rows.length > 0 ? found : undefined
})
</script>

<template>
  <LoadFailed
    v-if="(!books || !entries || !report) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload(), void reloadReport())"
  />
  <main v-else-if="books && entries && report" id="main" class="page stack" tabindex="-1">
    <div class="head">
      <h1>{{ organization.name }}</h1>
      <div v-if="organization.treasurer && ready" class="row">
        <RouterLink to="/entries/new" class="btn">{{ t.newEntry }}</RouterLink>
        <RouterLink to="/entries/new?kind=outlay" class="btn primary">{{ t.newOutlay }}</RouterLink>
      </div>
    </div>
    <section
      v-if="organization.treasurer && !begun"
      class="stack tight"
      :aria-labelledby="`${id}-begin`"
    >
      <h2 :id="`${id}-begin`">{{ t.begin.title }}</h2>
      <ol class="list">
        <li v-for="(step, at) in steps" :key="step.name" class="linked step">
          <span class="mark" :class="{ done: step.done }" aria-hidden="true">{{
            step.done ? '✓' : at + 1
          }}</span>
          <div>
            <p>
              <RouterLink :to="step.to" class="whole-link">{{ step.name }}</RouterLink>
              <span v-if="step.done" class="sr-only">({{ t.begin.done }})</span>
            </p>
            <p class="small quiet">{{ step.hint }}</p>
          </div>
        </li>
      </ol>
    </section>
    <p v-else-if="!ready" class="notice">
      {{ organization.administrator ? t.noTreasurer : t.list.nothing }}
    </p>
    <section
      v-if="books.unpaid > 0 || books.unrecorded > 0"
      class="stack tight"
      :aria-labelledby="`${id}-to-do`"
    >
      <h2 :id="`${id}-to-do`">{{ t.toDo.title }}</h2>
      <ul class="list">
        <li v-if="books.unpaid > 0" class="linked to-do">
          <RouterLink to="/outlays" class="whole-link">{{
            t.toDo.unpaid(books.unpaid)
          }}</RouterLink>
        </li>
        <li v-if="books.unrecorded > 0" class="linked to-do">
          <RouterLink to="/bank" class="whole-link">{{
            t.toDo.unrecorded(books.unrecorded)
          }}</RouterLink>
        </li>
      </ul>
    </section>
    <section v-if="accounts.length > 0" class="stack tight" :aria-labelledby="`${id}-balances`">
      <h2 :id="`${id}-balances`">{{ t.balances }}</h2>
      <dl class="list">
        <div v-for="account in accounts" :key="account.id">
          <dt>{{ account.name }}</dt>
          <dd class="amount">{{ formatAmount(account.balance) }} {{ t.kr }}</dd>
        </div>
        <div v-if="accounts.length > 1" class="total">
          <dt>{{ t.inAll }}</dt>
          <dd class="amount">{{ formatAmount(total) }} {{ t.kr }}</dd>
        </div>
      </dl>
    </section>
    <section v-if="result" class="stack tight" :aria-labelledby="`${id}-year`">
      <h2 :id="`${id}-year`">{{ t.soFar(yearName(books, year)) }}</h2>
      <div class="sheet year">
        <table class="table">
          <thead v-if="report.budget.length > 0">
            <tr>
              <td></td>
              <th scope="col" class="amount">{{ t.budget.actual }}</th>
              <th scope="col" class="amount">{{ t.budget.name }}</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="{ name, sum } in [
                { name: t.report.income, sum: result.income },
                { name: t.report.expense, sum: result.expense },
                { name: t.list.result, sum: result },
              ]"
              :key="name"
              :class="{ total: sum === result }"
            >
              <th scope="row">{{ name }}</th>
              <td class="amount">{{ formatAmount(sum.amount) }}</td>
              <td v-if="report.budget.length > 0" class="amount">
                {{ sum.budget === null ? '' : formatAmount(sum.budget) }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p>
        <RouterLink to="/reports">{{ t.toReport }}</RouterLink>
      </p>
    </section>
    <section v-if="entries.length > 0" class="stack tight" :aria-labelledby="`${id}-latest`">
      <h2 :id="`${id}-latest`">{{ t.latest }}</h2>
      <EntryRows :books="books" :entries="entries.slice(0, 5)" />
      <p>
        <RouterLink to="/entries">{{ t.allEntries }}</RouterLink>
      </p>
    </section>
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

.to-do {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 20px;
}

/* It leads somewhere. */
.to-do::after {
  content: '';
  flex: none;
  width: 8px;
  height: 8px;
  border: solid var(--ink-2);
  border-width: 2px 2px 0 0;
  transform: rotate(45deg);
}

.step {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 10px 20px;
}

.mark {
  display: grid;
  flex: none;
  place-content: center;
  width: 28px;
  height: 28px;
  border: 1px solid var(--line-strong);
  border-radius: 50%;
  color: var(--ink-2);
  font-size: 13px;
  font-weight: 650;
}

.mark.done {
  border-color: var(--ok-weak);
  background: var(--ok-weak);
  color: var(--ok);
}

.year {
  padding: 0;
}

.year :is(th, td) {
  padding: 10px 20px;
}

.year th {
  overflow-wrap: normal;
}

.year tbody:first-child tr:first-child :is(th, td) {
  border-top: 0;
}

dl > div {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 20px;
}

dl > div + div {
  border-top: 1px solid var(--line);
}

dt {
  min-width: 0;
  overflow-wrap: anywhere;
}

.total {
  font-weight: 650;
}

@media (max-width: 640px) {
  .to-do,
  .step,
  dl > div,
  .year :is(th, td) {
    padding: 10px 14px;
  }

  .year :is(th, td) + :is(th, td) {
    padding-left: 0;
  }
}
</style>
