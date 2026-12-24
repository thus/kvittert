import {
  createRouter,
  createWebHistory,
  isNavigationFailure,
  NavigationFailureType,
  type Router,
  type RouteRecordRaw,
} from 'vue-router'

import type { Organization } from './api'
import { noteMove } from './focus'
import { ALL } from './session'
import { asking, mayDiscard } from './unsaved'
import ActivitiesView from './views/ActivitiesView.vue'
import ActivityView from './views/ActivityView.vue'
import BankView from './views/BankView.vue'
import BudgetFormView from './views/BudgetFormView.vue'
import BudgetView from './views/BudgetView.vue'
import EntriesView from './views/EntriesView.vue'
import EntryFormView from './views/EntryFormView.vue'
import EntryView from './views/EntryView.vue'
import NotFoundView from './views/NotFoundView.vue'
import OrganizationsView from './views/OrganizationsView.vue'
import OutlaysView from './views/OutlaysView.vue'
import OverviewView from './views/OverviewView.vue'
import PeopleView from './views/PeopleView.vue'
import ReportsView from './views/ReportsView.vue'
import SettingsView from './views/SettingsView.vue'

const pages: RouteRecordRaw[] = [
  { path: '/', component: OverviewView },
  { path: '/entries', component: EntriesView },
  { path: '/entries/new', component: EntryFormView },
  { path: '/entries/:id', component: EntryView, props: true },
  { path: '/entries/:wrongId/correct', component: EntryFormView, props: true },
  { path: '/outlays', component: OutlaysView },
  { path: '/activities', component: ActivitiesView },
  { path: '/activities/:id', component: ActivityView, props: true },
  { path: '/bank', component: BankView },
  { path: '/reports', component: ReportsView },
  { path: '/reports/budget', component: BudgetView },
  { path: '/reports/budget/edit', component: BudgetFormView },
  { path: '/settings', component: SettingsView },
  { path: '/people', component: PeopleView },
]
const elsewhere: RouteRecordRaw[] = [
  { path: '/', component: OrganizationsView },
  { path: ALL, component: OrganizationsView },
]
const none: RouteRecordRaw = { path: '/:path(.*)*', component: NotFoundView }

/** The pages of `organization`, whose addresses begin with its ID, or those outside of any. */
export function makeRouter(organization?: Organization): Router {
  const router = createRouter({
    history: createWebHistory(organization && `/${organization.id}/`),
    routes: [...(organization ? pages : elsewhere), none],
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
    else if (
      isNavigationFailure(failure, NavigationFailureType.aborted) &&
      position() !== shownAt
    ) {
      window.addEventListener('popstate', returnToShown, { once: true })
    }
  })

  router.afterEach((to, from) => {
    if (from.matched.length > 0 && from.path !== to.path) noteMove()
  })

  return router
}
