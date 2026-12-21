<script setup lang="ts">
import { computed, ref } from 'vue'

import { changeLanguage, signOut, useMe, useOrganization } from './session'
import { errorText, language, languageNames, t } from './text'

const me = useMe()
const organization = useOrganization()
const failure = ref<() => string>()
const otherLanguage = computed(() => (language.value === 'en' ? 'nb' : 'en'))

async function leave() {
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
      <RouterLink to="/" class="brand">
        <img src="/favicon.svg" alt="" width="28" height="28" />{{ t.app }}
      </RouterLink>
      <span class="name">{{ me.name }}</span>
      <nav v-if="organization?.administrator" :aria-label="t.menu">
        <RouterLink to="/people" class="link">{{ t.people }}</RouterLink>
      </nav>
      <button type="button" class="link" :lang="otherLanguage" @click="switchLanguage">
        {{ languageNames[otherLanguage] }}
      </button>
      <button type="button" class="link" @click="leave">{{ t.signOut }}</button>
    </div>
  </header>
  <p v-if="failure" class="notice bad" role="alert">{{ failure() }}</p>
  <RouterView />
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
  display: contents;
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
