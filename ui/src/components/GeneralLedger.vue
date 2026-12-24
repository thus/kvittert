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
        <thead>
          <tr>
            <th scope="col" class="id off-phone">{{ t.list.id }}</th>
            <th scope="col" class="day off-phone">{{ t.list.day }}</th>
            <th scope="col" class="text">{{ t.list.text }}</th>
            <th scope="col" class="activity off-phone">{{ t.list.activity }}</th>
            <th scope="col" class="amount off-phone">{{ t.entry.debit }}</th>
            <th scope="col" class="amount off-phone">{{ t.entry.credit }}</th>
            <th scope="col" class="amount on-phone">{{ t.list.amount }}</th>
            <th scope="col" class="amount">{{ t.report.balanceAfter }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="ledger.opening !== 0">
            <td class="off-phone"></td>
            <td class="whole off-phone">{{ formatDay(report.from) }}</td>
            <td>{{ t.report.opening }}</td>
            <td v-for="empty in 3" :key="empty" class="off-phone"></td>
            <td class="on-phone"></td>
            <td class="amount">{{ formatAmount(ledger.opening) }}</td>
          </tr>
          <tr v-for="({ entry, activity, amount, balance }, at) in ledger.rows" :key="at">
            <td class="whole off-phone">
              <RouterLink :to="`/entries/${entry.id}`">{{ idOf(books, entry) }}</RouterLink>
            </td>
            <td class="whole off-phone">{{ formatDay(entry.day) }}</td>
            <td>
              {{ entry.description }}
              <span class="quiet more">
                <RouterLink :to="`/entries/${entry.id}`">{{ idOf(books, entry) }}</RouterLink>
                · <span class="whole">{{ formatDay(entry.day) }}</span>{{
                  activity ? ` · ${activity}` : ''
                }}
              </span>
            </td>
            <td class="off-phone">{{ activity }}</td>
            <td class="amount off-phone">{{ amount > 0 ? formatAmount(amount) : '' }}</td>
            <td class="amount off-phone">{{ amount < 0 ? formatAmount(-amount) : '' }}</td>
            <td class="amount on-phone">{{ formatAmount(amount) }}</td>
            <td class="amount">{{ formatAmount(balance) }}</td>
          </tr>
        </tbody>
        <tfoot>
          <tr class="total">
            <td v-for="empty in 2" :key="empty" class="off-phone"></td>
            <th scope="row">{{ t.report.closing }}</th>
            <td v-for="empty in 3" :key="empty" class="off-phone"></td>
            <td class="on-phone"></td>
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

.id {
  width: 9%;
}

.day {
  width: 13%;
}

.text {
  width: 26%;
}

.activity {
  width: 16%;
}

th.amount {
  width: 12%;
}

.more {
  display: none;
}

@media screen and (max-width: 640px) {
  .sheet {
    padding: 16px 14px;
  }

  /* As wide as the amounts need, and the text the rest. */
  table {
    table-layout: auto;
  }

  .text {
    width: 100%;
  }

  th.amount {
    width: auto;
  }

  .table :is(th, td) {
    padding-inline: 4px;
  }

  .table tr > :nth-child(3) {
    padding-left: 0;
  }

  .more {
    display: block;
  }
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
