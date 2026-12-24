<script setup lang="ts">
import { computed, useId } from 'vue'

import { numbered, yearName, yearOf, type Books } from '../books'
import { formatAmount } from '../money'
import { activitiesOf, balanceOf, hasBefore, isOver, resultOf, type Report } from '../reports'
import { t } from '../text'
import BudgetCells from './BudgetCells.vue'
import NameRow from './NameRow.vue'

/** The accounts for the yearly meeting: the result, the balance and the activities. */
const { books, report } = defineProps<{ books: Books; report: Report }>()
const id = useId()
const year = computed(() => yearOf(books, report.from))
const result = computed(() => resultOf(books, report))
const balance = computed(() => balanceOf(books, report))
const activities = computed(() => activitiesOf(books, report))
const over = computed(() => isOver(books, report))
const withBefore = computed(() => hasBefore(books, report))
/** Whether anything was planned, without which nothing is told of it. */
const planned = computed(() => report.budget.length > 0)
const columns = computed(() => 2 + (planned.value ? 2 : 0) + (withBefore.value ? 1 : 0))
/** Whether there are more columns than phones have room for beside the names. */
const wide = computed(() => planned.value && withBefore.value)
const KINDS = ['income', 'expense'] as const
const sumName = (kind: (typeof KINDS)[number]) =>
  kind === 'income' ? t.report.sumIncome : t.report.sumExpense
</script>

<template>
  <section class="sheet" :aria-labelledby="`${id}-result`">
    <h2 :id="`${id}-result`">{{ t.report.result }}</h2>
    <div
      :class="{ scrolled: planned }"
      :tabindex="planned ? 0 : undefined"
      :role="planned ? 'group' : undefined"
      :aria-labelledby="planned ? `${id}-result` : undefined"
    >
      <table class="table" :class="{ compact: planned, wide }">
        <thead>
          <tr>
            <td :class="{ aside: wide }"></td>
            <th scope="col" class="amount">{{ yearName(books, year) }}</th>
            <template v-if="planned">
              <th scope="col" class="amount">{{ t.budget.name }}</th>
              <th scope="col" class="amount">{{ t.budget.apart }}</th>
            </template>
            <th v-if="withBefore" scope="col" class="amount">{{ yearName(books, year - 1) }}</th>
          </tr>
        </thead>
        <tbody v-for="kind in KINDS" :key="kind">
          <tr class="group">
            <th scope="rowgroup" :colspan="columns">{{ t.report[kind] }}</th>
          </tr>
          <template v-for="row in result[kind].rows" :key="row.category.id">
            <NameRow v-if="wide" :name="numbered(row.category)" :columns="columns" />
            <tr :class="{ below: wide }">
              <th scope="row" :class="{ aside: wide }">{{ numbered(row.category) }}</th>
              <td class="amount">{{ formatAmount(row.amount) }}</td>
              <BudgetCells v-if="planned" :amount="row.amount" :budget="row.budget" />
              <td v-if="withBefore" class="amount">{{ formatAmount(row.before) }}</td>
            </tr>
          </template>
          <NameRow v-if="wide" class="total" :name="sumName(kind)" :columns="columns" />
          <tr class="total" :class="{ below: wide }">
            <th scope="row" :class="{ aside: wide }">{{ sumName(kind) }}</th>
            <td class="amount">{{ formatAmount(result[kind].amount) }}</td>
            <BudgetCells
              v-if="planned"
              :amount="result[kind].amount"
              :budget="result[kind].budget"
            />
            <td v-if="withBefore" class="amount">{{ formatAmount(result[kind].before) }}</td>
          </tr>
        </tbody>
        <tfoot>
          <NameRow v-if="wide" class="total final" :name="t.report.profit" :columns="columns" />
          <tr class="total final" :class="{ below: wide }">
            <th scope="row" :class="{ aside: wide }">{{ t.report.profit }}</th>
            <td class="amount">{{ formatAmount(result.amount) }}</td>
            <BudgetCells v-if="planned" :amount="result.amount" :budget="result.budget" />
            <td v-if="withBefore" class="amount">{{ formatAmount(result.before) }}</td>
          </tr>
        </tfoot>
      </table>
    </div>
    <p v-if="planned" class="small quiet">{{ t.budget.minus }}</p>
  </section>

  <section class="sheet" :aria-labelledby="`${id}-balance`">
    <h2 :id="`${id}-balance`">{{ t.report.balance }}</h2>
    <table class="table compact">
      <thead>
        <tr>
          <td></td>
          <th scope="col" class="amount">{{ t.report.start }}</th>
          <th scope="col" class="amount">{{ over ? t.report.end : t.report.now }}</th>
        </tr>
      </thead>
      <tbody>
        <tr class="group">
          <th scope="rowgroup" colspan="3">{{ t.report.assets }}</th>
        </tr>
        <tr v-for="row in balance.assets.rows" :key="row.account.id">
          <th scope="row">{{ numbered(row.account) }}</th>
          <td class="amount">{{ formatAmount(row.opening) }}</td>
          <td class="amount">{{ formatAmount(row.closing) }}</td>
        </tr>
        <tr class="total">
          <th scope="row">{{ t.report.sumAssets }}</th>
          <td class="amount">{{ formatAmount(balance.assets.opening) }}</td>
          <td class="amount">{{ formatAmount(balance.assets.closing) }}</td>
        </tr>
      </tbody>
      <tbody>
        <tr class="group">
          <th scope="rowgroup" colspan="3">{{ t.report.debt }}</th>
        </tr>
        <tr v-for="row in balance.debt.rows" :key="row.account.id">
          <th scope="row">{{ numbered(row.account) }}</th>
          <td class="amount">{{ formatAmount(row.opening) }}</td>
          <td class="amount">{{ formatAmount(row.closing) }}</td>
        </tr>
        <tr class="total">
          <th scope="row">{{ t.report.equity }}</th>
          <td class="amount">{{ formatAmount(balance.equity.opening) }}</td>
          <td class="amount">{{ formatAmount(balance.equity.closing) }}</td>
        </tr>
      </tbody>
      <tfoot>
        <tr class="total final">
          <th scope="row">{{ t.report.sumBoth }}</th>
          <td class="amount">{{ formatAmount(balance.assets.opening) }}</td>
          <td class="amount">{{ formatAmount(balance.assets.closing) }}</td>
        </tr>
      </tfoot>
    </table>
  </section>

  <section v-if="activities.length > 0" class="sheet" :aria-labelledby="`${id}-activities`">
    <h2 :id="`${id}-activities`">{{ t.report.activities }}</h2>
    <div class="scrolled" tabindex="0" role="group" :aria-labelledby="`${id}-activities`">
      <table class="table compact" :class="{ wide: planned }">
        <thead>
          <tr>
            <td :class="{ aside: planned }"></td>
            <th scope="col" class="amount">{{ t.report.income }}</th>
            <th scope="col" class="amount">{{ t.report.expense }}</th>
            <th scope="col" class="amount">{{ t.list.result }}</th>
            <th v-if="planned" scope="col" class="amount">{{ t.budget.name }}</th>
          </tr>
        </thead>
        <tbody v-for="activity in activities" :key="activity.id">
          <NameRow
            v-if="planned"
            class="total"
            :name="activity.name || t.activity.without"
            :columns="5"
          />
          <tr class="total" :class="{ below: planned }">
            <th scope="row" :class="{ aside: planned }">
              {{ activity.name || t.activity.without }}
            </th>
            <td class="amount">{{ formatAmount(activity.income) }}</td>
            <td class="amount">{{ formatAmount(activity.expenses) }}</td>
            <td class="amount">{{ formatAmount(activity.income + activity.expenses) }}</td>
            <td v-if="planned" class="amount">
              {{ activity.budget === null ? '' : formatAmount(activity.budget) }}
            </td>
          </tr>
          <template v-for="{ category, amount, budget } in activity.rows" :key="category.id">
            <NameRow v-if="planned" class="part" :name="numbered(category)" :columns="5" />
            <tr class="part">
              <th scope="row" :class="{ aside: planned }">{{ numbered(category) }}</th>
              <td class="amount">{{ category.kind === 'income' ? formatAmount(amount) : '' }}</td>
              <td class="amount">{{ category.kind === 'expense' ? formatAmount(amount) : '' }}</td>
              <td></td>
              <td v-if="planned" class="amount">
                {{ budget === null ? '' : formatAmount(budget) }}
              </td>
            </tr>
          </template>
        </tbody>
      </table>
    </div>
  </section>

  <section class="signatures">
    <div v-for="who in [t.report.leader, t.report.treasurer, t.report.auditor]" :key="who">
      <p class="small quiet">{{ t.report.sign }}</p>
      <p class="line">{{ who }}</p>
    </div>
  </section>
</template>

<style scoped>
.sheet {
  break-inside: avoid;
}

.table :is(th, td):first-child {
  padding-left: 0;
}

.table :is(th, td):last-child {
  padding-right: 0;
}

.group th {
  padding-top: 16px;
  color: var(--ink-2);
  font-size: 13px;
  font-weight: 550;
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

.signatures {
  display: none;
}

@media screen and (max-width: 640px) {
  .sheet {
    padding: 16px 14px;
  }

  .table :is(th, td) {
    padding-inline: 6px;
  }

  .compact :is(th, td) {
    padding-inline: 4px;
    font-size: 13px;
  }

  /* Below its name. */
  .below :is(th, td) {
    border-top: 0;
    padding-top: 0;
  }

  /* Told on a line of its own (NameRow), and here only to who has it read. */
  .table .aside {
    min-width: 0;
    max-width: 0;
    padding: 0;
    overflow: hidden;
    white-space: nowrap;
  }

  .sheet:has(.wide) {
    padding-inline: 8px;
  }

  .wide :is(th, td) {
    padding-inline: 2px;
    font-size: 12px;
    letter-spacing: -0.03em;
  }

  .wide .amount {
    width: 25%;
  }

  .compact:not(.wide) th[scope='row'] {
    min-width: 90px;
    overflow-wrap: break-word;
  }
}

@media print {
  .sheet {
    border: 0;
    padding: 0;
  }

  .signatures {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 24px;
    padding-top: 16px;
    break-inside: avoid;
  }

  .line {
    margin-top: 48px;
    border-top: 1px solid var(--ink);
    padding-top: 4px;
  }
}
</style>
