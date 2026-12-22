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
          <th scope="col">{{ t.list.id }}</th>
          <th scope="col">{{ t.list.day }}</th>
          <th scope="col">{{ t.list.text }}</th>
          <th scope="col">{{ t.report.account }}</th>
          <th scope="col">{{ t.list.activity }}</th>
          <th scope="col" class="amount">{{ t.entry.debit }}</th>
          <th scope="col" class="amount">{{ t.entry.credit }}</th>
        </tr>
      </thead>
      <tbody v-for="entry in ordered" :key="entry.id">
        <tr v-for="(posting, at) in entry.postings" :key="at" :class="{ rest: at > 0 }">
          <td class="whole">
            <RouterLink v-if="at === 0" :to="`/entries/${entry.id}`">{{
              idOf(books, entry)
            }}</RouterLink>
          </td>
          <td class="whole">{{ at === 0 ? formatDay(entry.day) : '' }}</td>
          <td class="text">
            <template v-if="at === 0">
              {{ entry.description }}
              <span v-if="entry.party" class="quiet">· {{ entry.party }}</span>
            </template>
          </td>
          <td>{{ postedTo(books, posting) }}</td>
          <td>{{ nameIn(books.activities, posting.activity) }}</td>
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

@media print {
  .sheet {
    border: 0;
    padding: 0;
  }
}
</style>
