import { computed, type Ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { years, yearOf, type Books } from './books'
import { useLoad } from './useLoad'

/** The year chosen of `those`, kept in the address: the current one to begin with. */
export function useYear(books: Readonly<Ref<Books | undefined>>, those = years) {
  const route = useRoute()
  const router = useRouter()
  return computed({
    get: () => {
      if (!books.value) return 0
      const asked = Number(route.query.year)
      return those(books.value).includes(asked)
        ? asked
        : (years(books.value)[0] ?? yearOf(books.value, books.value.today))
    },
    set: (year: number) => {
      void router.replace({ query: { ...route.query, year: String(year) } })
    },
  })
}

/**
 * Loads what a page has of `year`. It is there only while it is of the year chosen, for one never
 * to be shown as another; `begun` is whether any has come, and stays.
 */
export function loadOfYear<T>(year: Readonly<Ref<number>>, load: (year: number) => Promise<T>) {
  const { data, error, reload } = useLoad(
    () => year.value,
    async () => {
      const of = year.value
      return of ? { of, loaded: await load(of) } : undefined
    },
  )
  return {
    data: computed(() => (data.value?.of === year.value ? data.value.loaded : undefined)),
    begun: computed(() => data.value !== undefined),
    error,
    reload,
  }
}
