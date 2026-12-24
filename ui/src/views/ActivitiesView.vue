<script setup lang="ts">
import { computed, ref, useId, watch, watchEffect } from 'vue'

import { api } from '../api'
import { loadBooks, usePath, yearOf, type Activity, years } from '../books'
import ResultFigures from '../components/ResultFigures.vue'
import ItemDialog, { type Item } from '../components/ItemDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import YearField from '../components/YearField.vue'
import { followFocus } from '../focus'
import { takeDeleted } from '../recorded'
import { activitiesOf, type Report } from '../reports'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { loadOfYear, useYear } from '../useYear'

/** What each activity has brought in and cost in a year. */
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const id = useId()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const year = useYear(books)
const {
  data: report,
  begun,
  error: reportError,
  reload,
} = loadOfYear(year, (of) => api.get<Report>(`${path}/reports/${String(of)}`))
const failed = computed(() => booksError.value ?? reportError.value)
followFocus(() => books.value !== undefined && begun.value)
const editing = ref<Item>()
const deleted = ref(takeDeleted())
watch(editing, () => {
  deleted.value = undefined
})
watchEffect(() => {
  document.title = `${t.activities} - ${t.app}`
})

const sums = computed(() =>
  // Those only planned for have nothing to tell here.
  (books.value && report.value ? activitiesOf(books.value, report.value) : []).filter(({ rows }) =>
    rows.some(({ amount }) => amount !== 0),
  ),
)
const sumOf = (id: string) => sums.value.find((each) => each.id === id)
/** Those with something that year, those of a day in it, and those that go on. */
const shown = computed(() => {
  const now = books.value
  if (!now) return []
  const isOf = ({ id, day, closed }: Activity) =>
    sumOf(id) !== undefined || (day ? yearOf(now, day) === year.value : !closed)
  return now.activities.filter(isOf)
})
const without = computed(() => sumOf(''))
</script>

<template>
  <LoadFailed
    v-if="(!books || !begun) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && begun" id="main" class="page medium stack" tabindex="-1">
    <div class="head">
      <h1>{{ t.activities }}</h1>
      <button
        v-if="treasurer"
        type="button"
        class="btn primary"
        @click="editing = { of: 'activities' }"
      >
        {{ t.activity.new }}
      </button>
    </div>
    <p v-if="failed" class="notice bad" role="alert">{{ errorText(failed) }}</p>
    <p v-if="deleted" class="notice" role="status">{{ t.setting.deleted(deleted) }}</p>
    <p v-if="books.activities.length === 0" class="empty">{{ t.activity.none }}</p>
    <template v-else>
      <YearField v-model="year" :books="books" :years="years(books)" />
      <template v-if="report">
        <p v-if="shown.length === 0" class="empty">{{ t.activity.noneThisYear }}</p>
        <ul v-else class="list" :aria-label="t.activities">
          <li v-for="activity in shown" :key="activity.id" class="linked">
            <div class="what">
              <p>
                <RouterLink :to="`/activities/${activity.id}?year=${year}`" class="whole-link">{{
                  activity.name
                }}</RouterLink>
                <span v-if="activity.closed" class="tag">{{ t.setting.isClosed }}</span>
              </p>
              <p v-if="activity.day" class="small quiet">{{ formatDay(activity.day) }}</p>
            </div>
            <ResultFigures
              class="figures"
              :income="sumOf(activity.id)?.income ?? 0"
              :expenses="sumOf(activity.id)?.expenses ?? 0"
            />
          </li>
        </ul>
        <section v-if="without" class="stack tight" :aria-labelledby="`${id}-without`">
          <h2 :id="`${id}-without`">{{ t.activity.without }}</h2>
          <div class="sheet">
            <ResultFigures :income="without.income" :expenses="without.expenses" />
          </div>
        </section>
      </template>
    </template>
    <ItemDialog v-if="editing" :what="editing" @saved="reloadBooks" @close="editing = undefined" />
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 20px;
  padding: 12px 20px;
}

.what {
  flex: 1 1 12rem;
  min-width: 0;
}

.tag {
  margin-left: 8px;
}

.sheet {
  display: flex;
  justify-content: flex-end;
  padding: 12px 20px;
}

@media (max-width: 640px) {
  li,
  .sheet {
    padding: 12px 14px;
  }

  .sheet {
    display: block;
  }

  .figures {
    flex-basis: 100%;
  }
}
</style>
