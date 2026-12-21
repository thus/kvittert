<script setup lang="ts">
import { ApiError } from '../api'
import { errorText, t } from '../text'
import NotFoundView from '../views/NotFoundView.vue'

/** In place of a page that could not be loaded. */
defineProps<{ error: unknown }>()
const emit = defineEmits<{ retry: [] }>()
</script>

<template>
  <NotFoundView v-if="error instanceof ApiError && error.status === 404" />
  <main v-else id="main" class="page narrow stack" tabindex="-1">
    <p class="notice bad" role="alert">{{ errorText(error) }}</p>
    <div>
      <button type="button" class="btn" @click="emit('retry')">{{ t.noServer.retry }}</button>
    </div>
  </main>
</template>
