<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue'
import { RouterLink, useRoute } from 'vue-router'

import ConfirmDiscard from './components/ConfirmDiscard.vue'
import { ALL, changeLanguage, signOut, useMe, useOrganization } from './session'
import { errorText, language, languageNames, t } from './text'
import { anyUnsaved, asking, mayDiscard } from './unsaved'

const me = useMe()
const organization = useOrganization()
/** Whether there may be others to go to. */
const others = me.operator || me.organizations.length > 1
const failure = ref<() => string>()
const otherLanguage = computed(() => (language.value === 'en' ? 'nb' : 'en'))

const route = useRoute()
const pages = computed(() =>
  organization
    ? [
        { path: '/', name: t.overview, shown: true },
        { path: '/entries', name: t.entries, shown: true },
        { path: '/outlays', name: t.outlays, shown: true },
        { path: '/activities', name: t.activities, shown: true },
        { path: '/bank', name: t.bank, shown: true },
        { path: '/reports', name: t.reports, shown: true },
        { path: '/settings', name: t.settings, shown: organization.treasurer },
        { path: '/people', name: t.people, shown: organization.administrator },
      ].filter(({ shown }) => shown)
    : [],
)
/** Whether `path` is the page shown, or has it below it. */
const current = (path: string) =>
  route.path === path
    ? 'page'
    : path !== '/' && route.path.startsWith(`${path}/`)
      ? 'true'
      : undefined

// As the page is closed or left for another site, the browser asks itself.
const hold = (event: BeforeUnloadEvent) => {
  if (anyUnsaved()) event.preventDefault()
}
window.addEventListener('beforeunload', hold)
onUnmounted(() => {
  window.removeEventListener('beforeunload', hold)
})

async function leave() {
  if (!(await mayDiscard())) return
  failure.value = undefined
  try {
    await signOut()
  } catch (error) {
    console.error(error)
    failure.value = () => t.signOutFailed
  }
}

async function switchLanguage() {
  failure.value = undefined
  try {
    await changeLanguage(otherLanguage.value)
  } catch (error) {
    failure.value = () => errorText(error)
  }
}
</script>

<template>
  <a class="skip" href="#main">{{ t.skip }}</a>
  <header class="bar screen">
    <div class="inner named">
      <component
        :is="organization ? RouterLink : 'a'"
        v-bind="organization ? { to: '/' } : { href: '/' }"
        class="brand"
      >
        <img src="/favicon.svg" alt="" width="28" height="28" />{{ t.app }}
      </component>
      <p v-if="organization" class="whose">
        <span class="title">{{ organization.name }}</span>
        <!-- Not of the router, as the page is loaded anew. -->
        <a v-if="others" :href="ALL">{{ t.organizations.all }}</a>
      </p>
      <span class="name">{{ me.name }}</span>
      <button type="button" class="link" :lang="otherLanguage" @click="switchLanguage">
        {{ languageNames[otherLanguage] }}
      </button>
      <button type="button" class="link" @click="leave">{{ t.signOut }}</button>
    </div>
    <nav v-if="pages.length > 0" :aria-label="t.menu">
      <RouterLink
        v-for="page in pages"
        :key="page.path"
        :to="page.path"
        :aria-current="current(page.path)"
      >
        {{ page.name }}
      </RouterLink>
    </nav>
  </header>
  <p v-if="failure" class="notice bad" role="alert">{{ failure() }}</p>
  <RouterView v-slot="{ Component }">
    <component :is="Component" :key="route.path" />
  </RouterView>
  <ConfirmDiscard v-if="asking" @answer="asking" />
</template>

<style scoped>
.skip {
  position: absolute;
  left: 8px;
  top: -60px;
  z-index: 1;
  padding: 8px 12px;
  background: var(--sheet);
}

.skip:focus {
  top: 8px;
}

.bar {
  background: var(--sheet);
  border-bottom: 1px solid var(--line);
}

.inner {
  display: flex;
  align-items: center;
  gap: 10px;
  max-width: 1400px;
  min-height: 56px;
  margin: 0 auto;
  padding: 8px 24px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 38px;
  color: var(--ink);
  font-weight: 700;
  text-decoration: none;
}

.whose {
  display: flex;
  gap: 10px;
  min-width: 0;
  padding-left: 12px;
  border-left: 1px solid var(--line-strong);
}

.whose .title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.whose a {
  flex: none;
}

a.brand:hover {
  text-decoration: underline;
}

.name {
  flex: 1;
  overflow: hidden;
  text-align: right;
  text-overflow: ellipsis;
  white-space: nowrap;
}

nav {
  display: flex;
  flex-wrap: wrap;
  gap: 0 20px;
  max-width: 1400px;
  margin: 0 auto;
  padding: 0 24px;
}

nav a {
  display: inline-flex;
  align-items: center;
  min-height: 40px;
  /* The page's own is ruled on the edge of the bar. */
  margin-bottom: -1px;
  border-bottom: 3px solid transparent;
  padding-top: 3px;
  color: var(--ink);
  text-decoration: none;
}

nav a:hover {
  text-decoration: underline;
}

nav a[aria-current] {
  border-color: var(--accent);
  font-weight: 600;
}

.inner .link {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 6px;
  min-height: 24px;
}

/* Where it has no room beside the rest: on a line of its own, below, whole. */
@media (max-width: 640px) {
  nav {
    gap: 0 14px;
    padding: 0 16px;
  }

  nav a {
    min-height: 44px;
  }

  .inner {
    flex-wrap: wrap;
    row-gap: 0;
    padding: 4px 16px;
  }

  /* As the first line is placed with nothing below it. */
  .named {
    padding-top: 6px;
  }

  .brand {
    margin-right: auto;
  }

  .whose {
    order: 1;
    flex-basis: 100%;
    padding-left: 0;
    border-left: 0;
  }

  .whose .title {
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .name {
    order: 1;
    flex-basis: 100%;
    padding-bottom: 8px;
    color: var(--ink-2);
    font-size: 14px;
    text-align: left;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .name:empty {
    display: none;
  }

  .inner .link {
    min-height: 44px;
  }
}
</style>
