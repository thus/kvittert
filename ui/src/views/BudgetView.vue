<script setup lang="ts">
import { computed, watchEffect } from 'vue'

import { api } from '../api'
import { loadBooks, numbered, usePath, yearName, yearOf } from '../books'
import { budgetYears } from '../budget'
import BudgetCells from '../components/BudgetCells.vue'
import LoadFailed from '../components/LoadFailed.vue'
import YearField from '../components/YearField.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { activitiesOf, resultOf, type Report } from '../reports'
import { useOrganization } from '../session'
import { errorText, t } from '../text'
import { loadOfYear, useYear } from '../useYear'

/** What is planned for a year, and what has come of it once it has begun. */
const organization = useOrganization()
const path = usePath()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const year = useYear(books, budgetYears)
const {
  data: report,
  begun,
  error: loadError,
  reload,
} = loadOfYear(year, (of) => api.get<Report>(`${path}/reports/${String(of)}`))
const failed = computed(() => booksError.value ?? loadError.value)
followFocus(() => books.value !== undefined && begun.value)
const title = computed(() =>
  books.value ? t.budget.title(yearName(books.value, year.value)) : t.budget.name,
)
watchEffect(() => {
  document.title = `${title.value} - ${organization?.name ?? t.app}`
})

const has = computed(() => (report.value?.budget.length ?? 0) > 0)
/** Whether anything can have come of it yet. */
const compared = computed(
  () => books.value !== undefined && year.value <= yearOf(books.value, books.value.today),
)
const activities = computed(() =>
  books.value && report.value ? activitiesOf(books.value, report.value) : [],
)
const result = computed(() =>
  books.value && report.value ? resultOf(books.value, report.value) : undefined,
)
const closed = computed(
  () => books.value?.closings.some((each) => each.year === year.value) === true,
)
const print = () => {
  window.print()
}
</script>

<template>
  <LoadFailed
    v-if="(!books || !begun) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && begun" id="main" class="page medium stack" tabindex="-1">
    <div class="head">
      <div>
        <p class="quiet">
          <RouterLink :to="`/reports?year=${year}`" class="screen">{{ t.reports }}</RouterLink>
          <span class="printed">{{ organization?.name }}</span>
        </p>
        <h1>{{ title }}</h1>
      </div>
      <div class="row screen">
        <button v-if="has" type="button" class="btn" @click="print">{{ t.report.print }}</button>
        <RouterLink
          v-if="organization?.treasurer && report && !closed"
          :to="`/reports/budget/edit?year=${year}`"
          class="btn primary"
          >{{ has ? t.budget.edit : t.budget.make }}</RouterLink
        >
      </div>
    </div>
    <p v-if="failed" class="notice bad" role="alert">{{ errorText(failed) }}</p>
    <YearField v-model="year" :books="books" :years="budgetYears(books)" class="screen" />
    <template v-if="report && result">
      <p v-if="!has" class="empty">{{ t.budget.nothing(yearName(books, year)) }}</p>
      <section v-else class="sheet stack tight" :aria-label="title">
        <div class="scrolled" tabindex="0" role="group" :aria-label="title">
          <table class="table">
            <thead>
              <tr>
                <td></td>
                <th v-if="compared" scope="col" class="amount">{{ t.budget.actual }}</th>
                <th scope="col" class="amount">{{ t.budget.name }}</th>
                <th v-if="compared" scope="col" class="amount">{{ t.budget.apart }}</th>
              </tr>
            </thead>
            <tbody v-for="activity in activities" :key="activity.id">
              <tr class="total">
                <th scope="row">{{ activity.name || t.activity.without }}</th>
                <template v-if="compared">
                  <td class="amount">{{ formatAmount(activity.income + activity.expenses) }}</td>
                  <BudgetCells
                    :amount="activity.income + activity.expenses"
                    :budget="activity.budget"
                  />
                </template>
                <td v-else class="amount">{{ formatAmount(activity.budget ?? 0) }}</td>
              </tr>
              <tr
                v-for="{ category, amount, budget } in activity.rows"
                :key="category.id"
                class="part"
              >
                <th scope="row">{{ numbered(category) }}</th>
                <template v-if="compared">
                  <td class="amount">{{ formatAmount(amount) }}</td>
                  <BudgetCells v-if="activity.budget !== null" :amount="amount" :budget="budget" />
                  <td v-else colspan="2"></td>
                </template>
                <td v-else class="amount">{{ formatAmount(budget ?? 0) }}</td>
              </tr>
            </tbody>
            <tfoot>
              <tr class="total final">
                <th scope="row">{{ t.list.result }}</th>
                <template v-if="compared">
                  <td class="amount">{{ formatAmount(result.amount) }}</td>
                  <BudgetCells :amount="result.amount" :budget="result.budget" />
                </template>
                <td v-else class="amount">{{ formatAmount(result.budget ?? 0) }}</td>
              </tr>
            </tfoot>
          </table>
        </div>
        <p v-if="compared" class="small quiet">{{ t.budget.minus }}</p>
      </section>
      <p v-if="closed && organization?.treasurer" class="hint screen">{{ t.budget.closed }}</p>
    </template>
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

.printed {
  display: none;
}

.table :is(th, td):first-child {
  padding-left: 0;
}

.table :is(th, td):last-child {
  padding-right: 0;
}

.final :is(th, td) {
  border-top: 2px solid var(--ink);
}

.part :is(th, td) {
  border-top: 0;
  padding-block: 2px;
  color: var(--ink-2);
  font-size: 14px;
}

.part:last-child :is(th, td) {
  padding-bottom: 10px;
}

@media (max-width: 640px) {
  .sheet {
    padding: 16px 14px;
  }

  .table :is(th, td) {
    padding-inline: 5px;
    font-size: 13px;
  }

  .table th[scope='row'] {
    min-width: 84px;
    overflow-wrap: break-word;
  }
}

@media print {
  .printed {
    display: inline;
  }

  .sheet {
    border: 0;
    padding: 0;
  }
}
</style>
