<script setup lang="ts">
import { ref, useId, watchEffect } from 'vue'

import { eventsByYear, loadBooks, yearName } from '../books'
import ItemDialog, { type Item } from '../components/ItemDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { useOrganization } from '../session'
import { formatDay, t } from '../text'

/** Events, with what each has brought in and cost, whichever year that was in. */
const treasurer = useOrganization()?.treasurer === true
const id = useId()
const { data: books, error, reload } = loadBooks()
followFocus(() => books.value !== undefined)
const editing = ref<Item>()
watchEffect(() => {
  document.title = `${t.events} - ${t.app}`
})
</script>

<template>
  <LoadFailed v-if="!books && error" :error="error" @retry="reload" />
  <main v-else-if="books" id="main" class="page narrow" tabindex="-1">
    <div class="head">
      <h1>{{ t.events }}</h1>
      <button
        v-if="treasurer"
        type="button"
        class="btn primary"
        @click="editing = { of: 'events' }"
      >
        {{ t.event.new }}
      </button>
    </div>
    <p v-if="books.events.length === 0" class="empty">{{ t.event.none }}</p>
    <div class="stack">
      <section
        v-for="{ year, events } in eventsByYear(books)"
        :key="year"
        class="stack tight"
        :aria-labelledby="`${id}-${year}`"
      >
        <h2 :id="`${id}-${year}`">{{ yearName(books, year) }}</h2>
        <ul class="list">
          <li v-for="event in events" :key="event.id" class="linked">
            <div class="what">
              <p>
                <RouterLink :to="`/entries?year=all&event=${event.id}`" class="whole-link">{{
                  event.name
                }}</RouterLink>
              </p>
              <p class="small quiet">{{ formatDay(event.day) }}</p>
            </div>
            <dl class="small">
              <div>
                <dt>{{ t.list.income }}</dt>
                <dd class="amount">{{ formatAmount(event.income) }}</dd>
              </div>
              <div>
                <dt>{{ t.list.expenses }}</dt>
                <dd class="amount">{{ formatAmount(-event.expenses) }}</dd>
              </div>
              <div class="result">
                <dt>{{ t.list.result }}</dt>
                <dd class="amount">{{ formatAmount(event.income - event.expenses) }}</dd>
              </div>
            </dl>
            <button
              v-if="treasurer"
              type="button"
              class="btn small"
              :aria-label="t.event.change(event.name)"
              @click="editing = { of: 'events', item: event }"
            >
              {{ t.change }}
            </button>
          </li>
        </ul>
      </section>
    </div>
    <ItemDialog v-if="editing" :what="editing" @saved="reload" @close="editing = undefined" />
  </main>
</template>

<style scoped>
li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 20px;
  padding: 12px 20px;
}

.what {
  flex: 1 1 10rem;
  min-width: 0;
}

dl {
  display: grid;
  grid-template-columns: repeat(3, 90px);
  gap: 12px;
}

dt {
  color: var(--ink-2);
  text-align: right;
}

.result dd {
  font-weight: 650;
}

@media (max-width: 640px) {
  li {
    padding: 12px 14px;
  }

  .what {
    order: -2;
    flex-basis: calc(100% - 100px);
  }

  li .btn {
    order: -1;
  }

  dl {
    flex-basis: 100%;
    grid-template-columns: repeat(3, 1fr);
  }

  dt,
  dd {
    text-align: left;
  }
}
</style>
