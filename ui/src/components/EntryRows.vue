<script setup lang="ts">
import { accountsOf, idOf, nameIn, stateOf, type Books, type Entry } from '../books'
import { formatAmount } from '../money'
import { formatDay, t } from '../text'

/** Entries, each a link to its page. `part` is what of one is told of, if not all of it. */
const { books, part = (entry: Entry) => entry.total } = defineProps<{
  books: Books
  entries: Entry[]
  part?: (entry: Entry) => number
}>()

const each = (names: string[]) => [...new Set(names.filter(Boolean))].join(', ')
const categories = ({ lines }: Entry) =>
  each(lines.map(({ category }) => nameIn(books.categories, category)))
const activities = ({ lines }: Entry) =>
  each(lines.map(({ activity }) => nameIn(books.activities, activity)))
/** What the columns there is no room for on phones would say. */
const short = (entry: Entry) =>
  [idOf(books, entry), formatDay(entry.day), activities(entry) || categories(entry)]
    .filter(Boolean)
    .join(' · ')
</script>

<template>
  <div class="sheet">
    <table class="table">
      <thead>
        <tr>
          <th scope="col" class="wide">{{ t.list.id }}</th>
          <th scope="col" class="wide">{{ t.list.day }}</th>
          <th scope="col">{{ t.list.text }}</th>
          <th scope="col" class="wide">{{ t.list.account }}</th>
          <th scope="col" class="wide">{{ t.list.activity }}</th>
          <th scope="col" class="amount">{{ t.list.amount }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="entry in entries" :key="entry.id" class="linked">
          <td class="wide whole">{{ idOf(books, entry) }}</td>
          <td class="wide whole">{{ formatDay(entry.day) }}</td>
          <th scope="row">
            <RouterLink :to="`/entries/${entry.id}`" class="whole-link">{{
              entry.description
            }}</RouterLink>
            <span
              v-if="stateOf(entry)"
              class="tag"
              :class="{ due: stateOf(entry) === t.entry.isUnpaid }"
              >{{ stateOf(entry) }}</span
            >
            <span class="small quiet more only-narrow">{{ short(entry) }}</span>
            <span class="small quiet more wide-block">{{
              each([entry.party ?? '', categories(entry)])
            }}</span>
          </th>
          <td class="wide">{{ accountsOf(books, entry) }}</td>
          <td class="wide">{{ activities(entry) }}</td>
          <td class="amount">
            {{ formatAmount(part(entry)) }}
            <span v-if="Math.abs(part(entry)) !== Math.abs(entry.total)" class="small quiet more">
              {{ t.list.of(formatAmount(entry.total)) }}
            </span>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.sheet {
  padding: 0;
}

.whole {
  white-space: nowrap;
}

.table :is(th, td):first-child {
  padding-left: 20px;
}

.table :is(th, td):last-child {
  padding-right: 20px;
}

.tag {
  margin-left: 8px;
}

.more {
  display: block;
}

.only-narrow {
  display: none;
}

@media (max-width: 800px) {
  .wide,
  .wide-block {
    display: none;
  }

  .only-narrow {
    display: block;
  }

  .table :is(th, td) {
    padding-left: 14px;
  }

  .table :is(th, td):last-child {
    padding-right: 14px;
  }
}
</style>
