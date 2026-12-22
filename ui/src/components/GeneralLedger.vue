<script setup lang="ts">
import { computed, useId } from 'vue'

import { idOf, numbered, type Books, type Entry } from '../books'
import { formatAmount } from '../money'
import { ledgersOf, type Report } from '../reports'
import { formatDay, t } from '../text'

/** What is posted on each account and category, with what it then came to. */
const { books, report, entries } = defineProps<{
  books: Books
  report: Report
  entries: Entry[]
}>()
const id = useId()
const ledgers = computed(() => ledgersOf(books, report, entries))
</script>

<template>
  <section
    v-for="ledger in ledgers"
    :key="ledger.of.id"
    class="sheet"
    :aria-labelledby="`${id}-${ledger.of.id}`"
  >
    <h2 :id="`${id}-${ledger.of.id}`">{{ numbered(ledger.of) }}</h2>
    <div class="scrolled" tabindex="0" role="group" :aria-label="numbered(ledger.of)">
      <table class="table small many">
        <colgroup>
          <col style="width: 9%" />
          <col style="width: 13%" />
          <col style="width: 26%" />
          <col style="width: 16%" />
          <col style="width: 12%" />
          <col style="width: 12%" />
          <col style="width: 12%" />
        </colgroup>
        <thead>
          <tr>
            <th scope="col">{{ t.list.id }}</th>
            <th scope="col">{{ t.list.day }}</th>
            <th scope="col">{{ t.list.text }}</th>
            <th scope="col">{{ t.list.activity }}</th>
            <th scope="col" class="amount">{{ t.entry.debit }}</th>
            <th scope="col" class="amount">{{ t.entry.credit }}</th>
            <th scope="col" class="amount">{{ t.report.balanceAfter }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="ledger.opening !== 0">
            <td></td>
            <td class="whole">{{ formatDay(report.from) }}</td>
            <td colspan="4">{{ t.report.opening }}</td>
            <td class="amount">{{ formatAmount(ledger.opening) }}</td>
          </tr>
          <tr v-for="({ entry, activity, amount, balance }, at) in ledger.rows" :key="at">
            <td class="whole">
              <RouterLink :to="`/entries/${entry.id}`">{{ idOf(books, entry) }}</RouterLink>
            </td>
            <td class="whole">{{ formatDay(entry.day) }}</td>
            <td>{{ entry.description }}</td>
            <td>{{ activity }}</td>
            <td class="amount">{{ amount > 0 ? formatAmount(amount) : '' }}</td>
            <td class="amount">{{ amount < 0 ? formatAmount(-amount) : '' }}</td>
            <td class="amount">{{ formatAmount(balance) }}</td>
          </tr>
        </tbody>
        <tfoot>
          <tr class="total">
            <th scope="row" colspan="6">{{ t.report.closing }}</th>
            <td class="amount">{{ formatAmount(ledger.closing) }}</td>
          </tr>
        </tfoot>
      </table>
    </div>
  </section>
</template>

<style scoped>
.whole {
  white-space: nowrap;
}

table {
  table-layout: fixed;
}

td {
  overflow-wrap: anywhere;
}

.table :is(th, td):first-child {
  padding-left: 0;
}

.table :is(th, td):last-child {
  padding-right: 0;
}

@media print {
  .sheet {
    border: 0;
    padding: 0;
  }
}
</style>
