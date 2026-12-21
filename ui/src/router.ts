import {
  createRouter,
  createWebHistory,
  isNavigationFailure,
  NavigationFailureType,
} from 'vue-router'

import { noteMove } from './focus'
import { asking, mayDiscard } from './unsaved'
import EntriesView from './views/EntriesView.vue'
import EntryFormView from './views/EntryFormView.vue'
import EntryView from './views/EntryView.vue'
import EventsView from './views/EventsView.vue'
import NotFoundView from './views/NotFoundView.vue'
import OverviewView from './views/OverviewView.vue'
import PeopleView from './views/PeopleView.vue'
import SettingsView from './views/SettingsView.vue'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', component: OverviewView },
    { path: '/entries', component: EntriesView },
    { path: '/entries/new', component: EntryFormView },
    { path: '/entries/:id', component: EntryView, props: true },
    { path: '/entries/:wrongId/correct', component: EntryFormView, props: true },
    { path: '/events', component: EventsView },
    { path: '/settings', component: SettingsView },
    { path: '/people', component: PeopleView },
    { path: '/:path(.*)*', component: NotFoundView },
  ],
})

/** How many times one has begun to go somewhere. */
let moves = 0
router.beforeEach(async (to, from) => {
  const move = ++moves
  if (to.path === from.path) {
    // Back where one is asked.
    asking.value?.(false)
    return true
  }
  // Where one goes meanwhile is asked about instead. The router then drops this by itself.
  return (await mayDiscard()) || move !== moves
})

/** Where in the history what is shown is. */
let shownAt: unknown
const position = () => (history.state as { position?: unknown } | null)?.position
/** As one stays, after having gone back several times: the router undoes only the last. */
function returnToShown() {
  const at = position()
  if (typeof at === 'number' && typeof shownAt === 'number' && at !== shownAt) {
    history.go(shownAt - at)
  }
}
router.afterEach((_to, _from, failure) => {
  if (!failure) shownAt = position()
  else if (isNavigationFailure(failure, NavigationFailureType.aborted) && position() !== shownAt) {
    window.addEventListener('popstate', returnToShown, { once: true })
  }
})

router.afterEach((to, from) => {
  if (from.matched.length > 0 && from.path !== to.path) noteMove()
})
