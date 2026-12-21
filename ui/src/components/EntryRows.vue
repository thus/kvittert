<script setup lang="ts">
import { aboutLines, idOf, stateOf, type Books, type Entry } from '../books'
import { formatAmount } from '../money'
import { formatDay, t } from '../text'

/** Entries, each a link to its page. `part` is what of one is told of, if not all of it. */
const { part = (entry: Entry) => entry.total } = defineProps<{
  books: Books
  entries: Entry[]
  part?: (entry: Entry) => number
}>()
</script>

<template>
  <ul class="list">
    <li v-for="entry in entries" :key="entry.id" class="linked">
      <div class="what">
        <p>
          <RouterLink :to="`/entries/${entry.id}`" class="whole-link">{{
            entry.description
          }}</RouterLink>
          <span v-if="stateOf(entry)" class="tag">{{ stateOf(entry) }}</span>
        </p>
        <p class="small quiet">
          {{ idOf(books, entry) }} · {{ formatDay(entry.day) }} · {{ aboutLines(books, entry) }}
        </p>
      </div>
      <p class="amount">
        {{ formatAmount(part(entry)) }}
        <span v-if="part(entry) !== entry.total" class="small quiet of">
          {{ t.list.of(formatAmount(entry.total)) }}
        </span>
      </p>
    </li>
  </ul>
</template>

<style scoped>
li {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 10px 20px;
}

.what {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.tag {
  margin-left: 8px;
}

.of {
  display: block;
}

@media (max-width: 640px) {
  li {
    padding: 10px 14px;
  }
}
</style>
