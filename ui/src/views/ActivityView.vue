<script setup lang="ts">
import { computed, ref, useId, watchEffect } from 'vue'
import { useRouter } from 'vue-router'

import { api } from '../api'
import { loadBooks, numbered, usePath, type Entry, years } from '../books'
import BudgetCells from '../components/BudgetCells.vue'
import EntryRows from '../components/EntryRows.vue'
import ItemDialog from '../components/ItemDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import YearField from '../components/YearField.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { noteDeleted } from '../recorded'
import { activitiesOf, type Report } from '../reports'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { loadOfYear, useYear } from '../useYear'
import NotFoundView from './NotFoundView.vue'

/** An activity: what it brought in and cost in a year, and the entries of it. */
const { id: activityId } = defineProps<{ id: string }>()
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const router = useRouter()
const id = useId()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const year = useYear(books)
const {
  data: loaded,
  begun,
  error: loadError,
  reload,
} = loadOfYear(year, async (of) => {
  const [report, entries] = await Promise.all([
    api.get<Report>(`${path}/reports/${String(of)}`),
    api.get<Entry[]>(`${path}/entries?year=${String(of)}`),
  ])
  return { report, entries }
})
const failed = computed(() => booksError.value ?? loadError.value)
followFocus(() => books.value !== undefined && begun.value)
const activity = computed(() => books.value?.activities.find((each) => each.id === activityId))
const editing = ref(false)
watchEffect(() => {
  if (activity.value) document.title = `${activity.value.name} - ${t.app}`
})

const sums = computed(() =>
  books.value && loaded.value
    ? activitiesOf(books.value, loaded.value.report).find((each) => each.id === activityId)
    : undefined,
)
/** Whether anything was planned for it. */
const planned = computed(() => (sums.value?.budget ?? null) !== null)
/** To the others, as this one is deleted. */
async function leave(name: string) {
  noteDeleted(name)
  await router.replace(`/activities?year=${String(year.value)}`)
}
const ofIt = (entry: Entry) => entry.lines.filter((line) => line.activity === activityId)
const entries = computed(() =>
  (loaded.value?.entries ?? []).filter((each) => ofIt(each).length > 0),
)
const part = (entry: Entry) => ofIt(entry).reduce((sum, { amount }) => sum + amount, 0)
</script>

<template>
  <LoadFailed
    v-if="(!books || !begun) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <NotFoundView v-else-if="books && !activity" />
  <main v-else-if="books && begun && activity" id="main" class="page medium stack" tabindex="-1">
    <div class="head">
      <div>
        <p class="quiet">
          <RouterLink :to="`/activities?year=${year}`">{{ t.activities }}</RouterLink>
          <template v-if="activity.day"> · {{ formatDay(activity.day) }}</template>
          <span v-if="activity.closed" class="tag closed">{{ t.setting.isClosed }}</span>
        </p>
        <h1>{{ activity.name }}</h1>
      </div>
      <div v-if="treasurer" class="row">
        <button
          type="button"
          class="btn"
          :aria-label="t.activity.change(activity.name)"
          @click="editing = true"
        >
          {{ t.change }}
        </button>
        <template v-if="!activity.closed">
          <RouterLink :to="`/entries/new?kind=income&activity=${activity.id}`" class="btn">{{
            t.newEntry
          }}</RouterLink>
          <RouterLink
            :to="`/entries/new?kind=outlay&activity=${activity.id}`"
            class="btn primary"
            >{{ t.newOutlay }}</RouterLink
          >
        </template>
      </div>
    </div>
    <p v-if="failed" class="notice bad" role="alert">{{ errorText(failed) }}</p>
    <YearField v-model="year" :books="books" :years="years(books)" />
    <template v-if="loaded">
      <section v-if="sums" class="sheet sums" :aria-labelledby="`${id}-sums`">
        <h2 :id="`${id}-sums`" class="sr-only">{{ t.activity.byCategory }}</h2>
        <table class="table" :class="{ planned }">
          <thead v-if="planned">
            <tr>
              <td></td>
              <th scope="col" class="amount">{{ t.budget.actual }}</th>
              <th scope="col" class="amount">{{ t.budget.name }}</th>
              <th scope="col" class="amount">{{ t.budget.apart }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="{ category, amount, budget } in sums.rows" :key="category.id">
              <th scope="row">{{ numbered(category) }}</th>
              <td class="amount">{{ formatAmount(amount) }}</td>
              <BudgetCells v-if="planned" :amount="amount" :budget="budget" />
            </tr>
          </tbody>
          <tfoot>
            <tr class="total">
              <th scope="row">{{ t.list.result }}</th>
              <td class="amount">{{ formatAmount(sums.income + sums.expenses) }}</td>
              <BudgetCells
                v-if="planned"
                :amount="sums.income + sums.expenses"
                :budget="sums.budget"
              />
            </tr>
          </tfoot>
        </table>
      </section>
      <p v-if="planned" class="small quiet">{{ t.budget.minus }}</p>
      <p v-if="entries.length === 0" class="empty">{{ t.activity.noEntries }}</p>
      <section v-else class="stack tight" :aria-labelledby="`${id}-entries`">
        <h2 :id="`${id}-entries`">{{ t.entries }}</h2>
        <EntryRows :books="books" :entries="entries" :part="part" />
      </section>
    </template>
    <ItemDialog
      v-if="editing"
      :what="{ of: 'activities', item: activity }"
      @saved="reloadBooks"
      @deleted="leave"
      @close="editing = false"
    />
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

.closed {
  margin-left: 8px;
}

.sums {
  padding: 4px 8px;
}

tbody:first-child tr:first-child :is(th, td) {
  border-top: 0;
}

@media (max-width: 640px) {
  .planned :is(th, td) {
    padding-inline: 5px;
    font-size: 13px;
  }
}
</style>
