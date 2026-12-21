<script setup lang="ts">
import { t } from '../text'
</script>

<!-- A page of its own, of a few lines, as before one is signed in. -->
<template>
  <main class="center">
    <div class="sheet stack">
      <p class="brand"><img src="/favicon.svg" alt="" width="28" height="28" />{{ t.app }}</p>
      <slot />
    </div>
  </main>
</template>

<style scoped>
.center {
  display: grid;
  place-items: center;
  min-height: 100dvh;
  padding: 16px;
}

.sheet {
  width: min(440px, 100%);
  padding: 32px;
  gap: 16px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  font-weight: 700;
}

@media (max-width: 640px) {
  .sheet {
    padding: 24px;
  }
}
</style>
