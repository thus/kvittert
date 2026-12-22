<script setup lang="ts">
import { computed, useId, watchEffect } from 'vue'

import { api, type Organization } from '../api'
import { loadBooks, moneyIn, usePath, type Entry } from '../books'
import EntryRows from '../components/EntryRows.vue'
import LoadFailed from '../components/LoadFailed.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { t } from '../text'
import { useLoad } from '../useLoad'

/** What is in each account, and what was recorded last. */
const { organization } = defineProps<{ organization: Organization }>()
const id = useId()
const path = usePath()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const {
  data: entries,
  error: entriesError,
  reload,
} = useLoad(
  () => null,
  () => api.get<Entry[]>(`${path}/entries`),
)
const failed = computed(() => booksError.value ?? entriesError.value)
followFocus(() => books.value !== undefined && entries.value !== undefined)
watchEffect(() => {
  document.title = `${t.overview} - ${t.app}`
})

/** One that is closed only while there is money in it. */
const accounts = computed(() =>
  (books.value?.accounts ?? []).filter(
    ({ kind, closed, balance }) => (!closed && kind !== 'owed') || balance !== 0,
  ),
)
const total = computed(() => accounts.value.reduce((sum, { balance }) => sum + balance, 0))
const ready = computed(
  () => !!books.value && moneyIn(books.value).length > 0 && books.value.categories.length > 0,
)
</script>

<template>
  <LoadFailed
    v-if="(!books || !entries) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && entries" id="main" class="page medium stack" tabindex="-1">
    <div class="head">
      <h1>{{ organization.name }}</h1>
      <div v-if="organization.treasurer && ready" class="row">
        <RouterLink to="/entries/new" class="btn">{{ t.newEntry }}</RouterLink>
        <RouterLink to="/entries/new?kind=outlay" class="btn primary">{{ t.newOutlay }}</RouterLink>
      </div>
    </div>
    <p v-if="!ready" class="notice">
      <template v-if="organization.treasurer">
        {{ t.start }} <RouterLink to="/settings">{{ t.toSettings }}</RouterLink>
      </template>
      <template v-else>{{ organization.administrator ? t.noTreasurer : t.list.nothing }}</template>
    </p>
    <section
      v-if="books.unpaid > 0 || books.unrecorded > 0"
      class="stack tight"
      :aria-labelledby="`${id}-to-do`"
    >
      <h2 :id="`${id}-to-do`">{{ t.toDo.title }}</h2>
      <ul class="list">
        <li v-if="books.unpaid > 0" class="linked to-do">
          <RouterLink to="/outlays" class="whole-link">{{
            t.toDo.unpaid(books.unpaid)
          }}</RouterLink>
        </li>
        <li v-if="books.unrecorded > 0" class="linked to-do">
          <RouterLink to="/bank" class="whole-link">{{
            t.toDo.unrecorded(books.unrecorded)
          }}</RouterLink>
        </li>
      </ul>
    </section>
    <section v-if="accounts.length > 0" class="stack tight" :aria-labelledby="`${id}-balances`">
      <h2 :id="`${id}-balances`">{{ t.balances }}</h2>
      <dl class="list">
        <div v-for="account in accounts" :key="account.id">
          <dt>{{ account.name }}</dt>
          <dd class="amount">{{ formatAmount(account.balance) }} {{ t.kr }}</dd>
        </div>
        <div v-if="accounts.length > 1" class="total">
          <dt>{{ t.inAll }}</dt>
          <dd class="amount">{{ formatAmount(total) }} {{ t.kr }}</dd>
        </div>
      </dl>
    </section>
    <section v-if="entries.length > 0" class="stack tight" :aria-labelledby="`${id}-latest`">
      <h2 :id="`${id}-latest`">{{ t.latest }}</h2>
      <EntryRows :books="books" :entries="entries.slice(0, 5)" />
      <p>
        <RouterLink to="/entries">{{ t.allEntries }}</RouterLink>
      </p>
    </section>
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

.to-do {
  padding: 10px 20px;
}

dl > div {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 20px;
}

dl > div + div {
  border-top: 1px solid var(--line);
}

dt {
  min-width: 0;
  overflow-wrap: anywhere;
}

.total {
  font-weight: 650;
}

@media (max-width: 640px) {
  .to-do,
  dl > div {
    padding: 10px 14px;
  }
}
</style>
