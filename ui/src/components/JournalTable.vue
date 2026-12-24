<script setup lang="ts">
import { computed } from 'vue'

import { idOf, nameIn, type Books, type Entry } from '../books'
import { formatAmount } from '../money'
import { postedTo } from '../reports'
import { formatDay, t } from '../text'

/** Every entry in the order it was recorded, as it is posted. */
const { entries } = defineProps<{ books: Books; entries: Entry[] }>()
const ordered = computed(() => [...entries].sort((a, b) => a.number - b.number))
</script>

<template>
  <div class="sheet scrolled" tabindex="0" role="group" :aria-label="t.report.journal">
    <table class="table small many">
      <thead>
        <tr>
          <th scope="col" class="off-phone">{{ t.list.id }}</th>
          <th scope="col" class="off-phone">{{ t.list.day }}</th>
          <th scope="col" class="off-phone">{{ t.list.text }}</th>
          <th scope="col" class="account">{{ t.report.account }}</th>
          <th scope="col" class="off-phone">{{ t.list.activity }}</th>
          <th scope="col" class="amount">{{ t.entry.debit }}</th>
          <th scope="col" class="amount">{{ t.entry.credit }}</th>
        </tr>
      </thead>
      <tbody v-for="entry in ordered" :key="entry.id">
        <tr class="on-phone">
          <th scope="rowgroup" colspan="3" class="entry">
            <RouterLink :to="`/entries/${entry.id}`">{{ idOf(books, entry) }}</RouterLink>
            · {{ formatDay(entry.day) }}
            <span class="what">{{ entry.description }}</span>
            <span v-if="entry.party" class="quiet">{{ entry.party }}</span>
          </th>
        </tr>
        <tr v-for="(posting, at) in entry.postings" :key="at" :class="{ rest: at > 0 }">
          <td class="whole off-phone">
            <RouterLink v-if="at === 0" :to="`/entries/${entry.id}`">{{
              idOf(books, entry)
            }}</RouterLink>
          </td>
          <td class="whole off-phone">{{ at === 0 ? formatDay(entry.day) : '' }}</td>
          <td class="text off-phone">
            <template v-if="at === 0">
              {{ entry.description }}
              <span v-if="entry.party" class="quiet">· {{ entry.party }}</span>
            </template>
          </td>
          <td class="account">
            {{ postedTo(books, posting) }}
            <span v-if="posting.activity" class="quiet of">{{
              nameIn(books.activities, posting.activity)
            }}</span>
          </td>
          <td class="off-phone">{{ nameIn(books.activities, posting.activity) }}</td>
          <td class="amount">{{ posting.amount > 0 ? formatAmount(posting.amount) : '' }}</td>
          <td class="amount">{{ posting.amount < 0 ? formatAmount(-posting.amount) : '' }}</td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.whole {
  white-space: nowrap;
}

.text {
  min-width: 160px;
}

.rest :is(th, td) {
  border-top: 0;
  padding-top: 0;
}

.table :is(th, td):first-child {
  padding-left: 0;
}

.table :is(th, td):last-child {
  padding-right: 0;
}

tbody {
  break-inside: avoid;
}

.of {
  display: none;
}

.entry .what {
  display: block;
  font-weight: 600;
}

@media screen and (max-width: 640px) {
  .sheet {
    padding: 8px 14px;
  }

  .table tbody td {
    border-top: 0;
    padding-block: 2px;
  }

  .table tbody tr:last-child td {
    padding-bottom: 10px;
  }

  .table .account {
    width: 100%;
    padding-left: 0;
    overflow-wrap: anywhere;
  }

  .of {
    display: block;
  }
}

@media print {
  .sheet {
    border: 0;
    padding: 0;
  }
}
</style>
