import { createRouter, createWebHistory } from 'vue-router'

import { noteMove } from './focus'
import NotFoundView from './views/NotFoundView.vue'
import OverviewView from './views/OverviewView.vue'
import PeopleView from './views/PeopleView.vue'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', component: OverviewView },
    { path: '/people', component: PeopleView },
    { path: '/:path(.*)*', component: NotFoundView },
  ],
})

router.afterEach((to, from) => {
  if (from.matched.length > 0 && from.path !== to.path) noteMove()
})
