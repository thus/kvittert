<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, useId, useTemplateRef, watch, watchEffect } from 'vue'
import { useRouter } from 'vue-router'

import { api, ApiError } from '../api'
import { loadBooks, nameIn, numbered, usePath, yearName, type Direction } from '../books'
import {
  budgetYears,
  cameOf,
  carryOver,
  groupsOf,
  leftOf,
  newRow,
  plannedIn,
  readGroups,
  type Group,
  type Planned,
} from '../budget'
import LoadFailed from '../components/LoadFailed.vue'
import SelectOrNew from '../components/SelectOrNew.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import type { Report } from '../reports'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { answered, useUnsaved } from '../unsaved'
import { useAction } from '../useLoad'
import { loadOfYear, useYear } from '../useYear'
import NotFoundView from './NotFoundView.vue'

/** Plans a year: an amount of each category one chooses, for an activity or for none. */
const treasurer = useOrganization()?.treasurer === true
const router = useRouter()
const path = usePath()
const id = useId()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const year = useYear(books, budgetYears)
const {
  data: loaded,
  begun,
  error: loadError,
  reload,
} = loadOfYear(year, async (of) => {
  const [now, last] = await Promise.all([
    api.get<Report>(`${path}/reports/${String(of)}`),
    api.get<Report>(`${path}/reports/${String(of - 1)}`),
  ])
  return { now, last }
})
const failed = computed(() => booksError.value ?? loadError.value)
followFocus(() => (books.value !== undefined && begun.value) || !treasurer)
/** What it began with, and of which year, which stays while one writes. */
const start = shallowRef<{ year: number; now: Report; last: Report }>()
const planning = computed(() => start.value?.year ?? year.value)
const closed = computed(
  () => books.value?.closings.some((each) => each.year === planning.value) === true,
)
const title = computed(() =>
  books.value ? t.budget.title(yearName(books.value, planning.value)) : t.budget.name,
)
watchEffect(() => {
  if (treasurer) document.title = `${title.value} - ${t.app}`
})

const groups = ref<Group[]>()
/** What there was as one began, to tell whether anything is written, and changed by others. */
let was: Planned[] = []
let began = ''
const written = (of: Group[]) =>
  JSON.stringify(
    of.map(({ activity, rows }) => [
      activity,
      rows.flatMap(({ category, amount }) => (category || amount ? [[category, amount]] : [])),
    ]),
  )
watch(
  [books, loaded],
  () => {
    if (!books.value || !loaded.value || groups.value) return
    start.value = { year: year.value, ...loaded.value }
    was = plannedIn(loaded.value.now)
    groups.value = groupsOf(books.value, was)
    began = written(groups.value)
  },
  { immediate: true },
)
const read = computed(() => readGroups(groups.value ?? []))
const isBlank = computed(() =>
  (groups.value ?? []).every(({ rows }) => rows.every((row) => !row.category && !row.amount)),
)

/** What the year before can tell: its budget, and what came of it. */
const before = computed(() => {
  const [now, last] = [books.value, start.value?.last]
  if (!now || !last) return { name: '', planned: [], came: [] }
  return {
    name: yearName(now, planning.value - 1),
    planned: plannedIn(last),
    came: cameOf(now, last),
  }
})
const cameBefore = (activity: string, category: string) =>
  before.value.came.find((each) => (each.activity ?? '') === activity && each.category === category)
    ?.amount
/** With its day, as others may have the same name. */
const named = ({ name, day }: { name: string; day: string | null }) =>
  day ? `${name} (${formatDay(day)})` : name
/** What was not taken from the year before. */
const leftOut = ref<string[]>([])
async function begin(lines: Planned[]) {
  if (!books.value) return
  const carried = carryOver(books.value, lines, planning.value)
  groups.value = groupsOf(books.value, carried.lines)
  leftOut.value = carried.without.map(named)
  await nextTick()
  form.value?.querySelector<HTMLElement>('select')?.focus()
}

const KINDS: readonly Direction[] = ['income', 'expense']
/** Those one can choose: what is no longer in use only where it is chosen. */
const categoriesFor = (kind: Direction, chosen: string) =>
  (books.value?.categories ?? []).filter(
    (each) => each.kind === kind && (!each.closed || each.id === chosen),
  )
const otherActivities = computed(() =>
  (books.value?.activities ?? []).filter(
    ({ id: of, closed }) => !closed && !groups.value?.some(({ activity }) => activity === of),
  ),
)
const nameOf = ({ activity }: Group) => {
  const found = books.value?.activities.find((each) => each.id === activity)
  return found ? named(found) : t.activity.without
}
const left = (lines: Planned[]) => formatAmount(books.value ? leftOf(books.value, lines) : 0)

const form = useTemplateRef<HTMLFormElement>('form')
async function addRow(group: Group) {
  const row = newRow()
  group.rows.push(row)
  await nextTick()
  document.getElementById(`${id}-category-${String(row.key)}`)?.focus()
}
const chosen = ref('')
async function addActivity() {
  const activity = chosen.value
  chosen.value = ''
  if (!activity || !groups.value) return
  const row = newRow()
  // Above what is for none.
  groups.value.splice(-1, 0, { activity, rows: [row] })
  await nextTick()
  document.getElementById(`${id}-category-${String(row.key)}`)?.focus()
}
async function removeRow(group: Group, key: number) {
  group.rows = group.rows.filter((row) => row.key !== key)
  const gone = group.rows.length === 0 && group.activity !== ''
  if (gone) groups.value = groups.value?.filter((each) => each !== group)
  await nextTick()
  document.getElementById(gone ? `${id}-activity` : `${id}-add-${group.activity}`)?.focus()
}

const tried = ref(false)
const faultOf = (key: number) => (tried.value ? read.value.faults.get(key) : undefined)
const { busy, error, run } = useAction()
const changedMeanwhile = computed(
  () => error.value instanceof ApiError && error.value.code === 'budget_changed',
)
let discarded = false
async function save() {
  if (busy.value) return
  discarded = false
  const outcome = { complete: false }
  const ok = await run(async () => {
    await answered()
    tried.value = true
    if (discarded || !groups.value || read.value.faults.size > 0) return
    const sent = written(groups.value)
    const { lines } = read.value
    await api.put(`${path}/years/${String(planning.value)}/budget`, { lines, was })
    // What was written meanwhile is not in it, and is asked about.
    began = sent
    was = lines
    outcome.complete = true
  })
  if (outcome.complete) {
    await answered()
    await router.replace(`/reports/budget?year=${String(planning.value)}`)
    return
  }
  await nextTick()
  const invalid = form.value?.querySelector<HTMLElement>('[aria-invalid="true"]')
  if (invalid) invalid.focus()
  else if (!ok) form.value?.querySelector('[role="alert"]')?.scrollIntoView({ block: 'center' })
}
useUnsaved({
  changed: () => groups.value !== undefined && written(groups.value) !== began,
  discard: () => {
    if (groups.value) began = written(groups.value)
    discarded = true
  },
  saving: busy,
})
</script>

<template>
  <NotFoundView v-if="!treasurer || closed" />
  <LoadFailed
    v-else-if="(!books || !groups) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && groups" id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ title }}</h1>
    <p class="hint">{{ t.budget.howTo }}</p>
    <p v-if="books.categories.length === 0" class="notice">
      {{ t.budget.noCategories }} <RouterLink to="/settings">{{ t.toSettings }}</RouterLink>
    </p>
    <form ref="form" class="stack" novalidate @submit.prevent="save">
      <p v-if="error" class="notice bad" role="alert">
        {{ errorText(error) }}
        <a
          v-if="changedMeanwhile"
          :href="router.resolve(`/reports/budget?year=${planning}`).href"
          target="_blank"
          >{{ t.budget.seeNow }}</a
        >
      </p>
      <div v-if="isBlank && before.planned.length + before.came.length > 0" class="row">
        <button
          v-if="before.planned.length > 0"
          type="button"
          class="btn"
          @click="begin(before.planned)"
        >
          {{ t.budget.fromBudget(before.name) }}
        </button>
        <button v-if="before.came.length > 0" type="button" class="btn" @click="begin(before.came)">
          {{ t.budget.fromAccounts(before.name) }}
        </button>
      </div>

      <p v-if="leftOut.length > 0" class="notice" role="status">
        {{ t.budget.leftOut(leftOut.join(', ')) }}
      </p>

      <fieldset v-for="group in groups" :key="group.activity" class="sheet">
        <legend class="sr-only">{{ nameOf(group) }}</legend>
        <div class="group">
          <h2>{{ nameOf(group) }}</h2>
          <span v-if="group.rows.length > 0" class="amount quiet"
            >{{ left(readGroups([group]).lines) }} {{ t.kr }}</span
          >
        </div>
        <div v-for="row in group.rows" :key="row.key" class="line">
          <div class="field">
            <label :for="`${id}-category-${row.key}`" class="heading">{{ t.list.category }}</label>
            <SelectOrNew
              :id="`${id}-category-${row.key}`"
              v-model="row.category"
              :kinds="KINDS.map((kind) => ({ of: 'categories', kind }))"
              :aria-invalid="['category', 'twice'].includes(faultOf(row.key) ?? '')"
              :aria-describedby="faultOf(row.key) ? `${id}-${row.key}-error` : undefined"
            >
              <option value="" disabled>{{ t.entry.choose }}</option>
              <optgroup v-for="kind in KINDS" :key="kind" :label="t.report[kind]">
                <option
                  v-for="category in categoriesFor(kind, row.category)"
                  :key="category.id"
                  :value="category.id"
                >
                  {{ numbered(category) }}
                </option>
              </optgroup>
            </SelectOrNew>
          </div>
          <div class="field">
            <label :for="`${id}-amount-${row.key}`" class="heading">{{ t.list.amount }}</label>
            <input
              :id="`${id}-amount-${row.key}`"
              v-model="row.amount"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="amount"
              :aria-invalid="faultOf(row.key) === 'amount'"
              :aria-describedby="
                faultOf(row.key)
                  ? `${id}-${row.key}-error`
                  : cameBefore(group.activity, row.category)
                    ? `${id}-${row.key}-before`
                    : undefined
              "
            />
          </div>
          <button
            type="button"
            class="btn"
            :aria-label="t.budget.remove(nameIn(books.categories, row.category))"
            @click="removeRow(group, row.key)"
          >
            {{ t.takeAway }}
          </button>
          <p v-if="faultOf(row.key)" :id="`${id}-${row.key}-error`" class="field-error small">
            {{ t.budget.wrong[faultOf(row.key) ?? 'amount'] }}
          </p>
          <p
            v-else-if="cameBefore(group.activity, row.category)"
            :id="`${id}-${row.key}-before`"
            class="hint before"
          >
            {{
              t.budget.before(
                before.name,
                formatAmount(cameBefore(group.activity, row.category) ?? 0),
              )
            }}
          </p>
        </div>
        <button
          :id="`${id}-add-${group.activity}`"
          type="button"
          class="btn small"
          @click="addRow(group)"
        >
          {{ t.budget.addCategory }}
        </button>
      </fieldset>

      <div class="field activity">
        <label :for="`${id}-activity`">{{ t.budget.addActivity }}</label>
        <div class="row">
          <SelectOrNew
            :id="`${id}-activity`"
            v-model="chosen"
            :kinds="[{ of: 'activities' }]"
            @made="addActivity"
          >
            <option value="">{{ t.entry.choose }}</option>
            <option v-for="activity in otherActivities" :key="activity.id" :value="activity.id">
              {{ named(activity) }}
            </option>
          </SelectOrNew>
          <button type="button" class="btn" :disabled="!chosen" @click="addActivity">
            {{ t.budget.add }}
          </button>
        </div>
      </div>

      <p class="left">
        <strong>{{ t.budget.left }}</strong>
        <strong class="amount">{{ left(read.lines) }} {{ t.kr }}</strong>
      </p>
      <p v-if="isBlank && was.length > 0" class="hint">{{ t.budget.goes }}</p>
      <div class="row">
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.save }}</button>
        <RouterLink :to="`/reports/budget?year=${planning}`" class="btn">{{ t.cancel }}</RouterLink>
      </div>
    </form>
  </main>
</template>

<style scoped>
.group,
.left {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 16px;
}

.group {
  margin-bottom: 12px;
}

h2 {
  overflow-wrap: anywhere;
}

.line {
  display: grid;
  grid-template-columns: minmax(0, 3fr) minmax(0, 2fr) auto;
  align-items: end;
  gap: 4px 12px;
  margin-bottom: 16px;
}

/* Told once above each column, where they are columns. */
@media (min-width: 641px) {
  .line ~ .line {
    margin-top: -4px;
  }

  .line ~ .line .heading {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
}

.line > p {
  grid-column: 1 / -1;
}

.before {
  text-align: right;
}

.left {
  padding-top: 16px;
  border-top: 2px solid var(--ink);
}

.activity :deep(select) {
  flex: 1;
  width: auto;
  min-width: 0;
}

@media (max-width: 640px) {
  .sheet {
    padding: 16px 14px;
  }

  .line {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .line > .field:first-child {
    grid-column: 1 / -1;
  }

  .before {
    text-align: left;
  }
}
</style>
