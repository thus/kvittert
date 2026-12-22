<script setup lang="ts">
import { computed, useId } from 'vue'

import { numbered, yearName, yearOf, type Books } from '../books'
import { formatAmount } from '../money'
import { activitiesOf, balanceOf, hasBefore, isOver, resultOf, type Report } from '../reports'
import { t } from '../text'

/** The accounts for the yearly meeting: the result, the balance and the activities. */
const { books, report } = defineProps<{ books: Books; report: Report }>()
const id = useId()
const year = computed(() => yearOf(books, report.from))
const result = computed(() => resultOf(books, report))
const balance = computed(() => balanceOf(books, report))
const activities = computed(() => activitiesOf(books, report))
const over = computed(() => isOver(books, report))
const withBefore = computed(() => hasBefore(books, report))
const KINDS = ['income', 'expense'] as const
</script>

<template>
  <section class="sheet" :aria-labelledby="`${id}-result`">
    <h2 :id="`${id}-result`">{{ t.report.result }}</h2>
    <table class="table">
      <thead>
        <tr>
          <td></td>
          <th scope="col" class="amount">{{ yearName(books, year) }}</th>
          <th v-if="withBefore" scope="col" class="amount">{{ yearName(books, year - 1) }}</th>
        </tr>
      </thead>
      <tbody v-for="kind in KINDS" :key="kind">
        <tr class="group">
          <th scope="rowgroup" :colspan="withBefore ? 3 : 2">{{ t.report[kind] }}</th>
        </tr>
        <tr v-for="row in result[kind].rows" :key="row.category.id">
          <th scope="row">{{ numbered(row.category) }}</th>
          <td class="amount">{{ formatAmount(row.amount) }}</td>
          <td v-if="withBefore" class="amount">{{ formatAmount(row.before) }}</td>
        </tr>
        <tr class="total">
          <th scope="row">{{ kind === 'income' ? t.report.sumIncome : t.report.sumExpense }}</th>
          <td class="amount">{{ formatAmount(result[kind].amount) }}</td>
          <td v-if="withBefore" class="amount">{{ formatAmount(result[kind].before) }}</td>
        </tr>
      </tbody>
      <tfoot>
        <tr class="total final">
          <th scope="row">{{ t.report.profit }}</th>
          <td class="amount">{{ formatAmount(result.amount) }}</td>
          <td v-if="withBefore" class="amount">{{ formatAmount(result.before) }}</td>
        </tr>
      </tfoot>
    </table>
  </section>

  <section class="sheet" :aria-labelledby="`${id}-balance`">
    <h2 :id="`${id}-balance`">{{ t.report.balance }}</h2>
    <table class="table">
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
      <table class="table activities">
        <thead>
          <tr>
            <td></td>
            <th scope="col" class="amount">{{ t.report.income }}</th>
            <th scope="col" class="amount">{{ t.report.expense }}</th>
            <th scope="col" class="amount">{{ t.list.result }}</th>
          </tr>
        </thead>
        <tbody v-for="activity in activities" :key="activity.id">
          <tr class="total">
            <th scope="row">{{ activity.name || t.activity.without }}</th>
            <td class="amount">{{ formatAmount(activity.income) }}</td>
            <td class="amount">{{ formatAmount(activity.expenses) }}</td>
            <td class="amount">{{ formatAmount(activity.income + activity.expenses) }}</td>
          </tr>
          <tr v-for="{ category, amount } in activity.rows" :key="category.id" class="part">
            <th scope="row">{{ numbered(category) }}</th>
            <td class="amount">{{ category.kind === 'income' ? formatAmount(amount) : '' }}</td>
            <td class="amount">{{ category.kind === 'expense' ? formatAmount(amount) : '' }}</td>
            <td></td>
          </tr>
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

@media (max-width: 640px) {
  .sheet {
    padding: 16px 14px;
  }

  .table :is(th, td) {
    padding-inline: 6px;
  }

  .activities :is(th, td) {
    padding-inline: 4px;
    font-size: 13px;
  }

  .activities th[scope='row'] {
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
