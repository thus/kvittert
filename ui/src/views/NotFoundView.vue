<script setup lang="ts">
import { watchEffect } from 'vue'

import { t } from '../text'

watchEffect(() => {
  document.title = `${t.notFound.title} - ${t.app}`
})
</script>

<template>
  <main id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ t.notFound.title }}</h1>
    <p>{{ t.notFound.text }}</p>
    <p>
      <RouterLink to="/">{{ t.notFound.link }}</RouterLink>
    </p>
  </main>
</template>
