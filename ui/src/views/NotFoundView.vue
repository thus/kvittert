<script setup lang="ts">
import { watchEffect } from 'vue'

import { useOrganization } from '../session'
import { t } from '../text'

const organization = useOrganization()

watchEffect(() => {
  document.title = `${t.notFound.title} - ${t.app}`
})
</script>

<template>
  <main id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ t.notFound.title }}</h1>
    <p>{{ t.notFound.text }}</p>
    <p>
      <RouterLink v-if="organization" to="/">{{ t.notFound.link }}</RouterLink>
      <!-- To the only one there is, if so, for which the page is loaded anew. -->
      <a v-else href="/">{{ t.notFound.link }}</a>
    </p>
  </main>
</template>
