<script setup lang="ts">
import type { Notice } from '../session'
import NoticeFrame from './NoticeFrame.vue'

defineProps<{ notice: Notice }>()
</script>

<template>
  <NoticeFrame>
    <h1>{{ notice.title }}</h1>
    <p v-if="notice.text">{{ notice.text }}</p>
    <div>
      <a class="btn primary" :href="notice.link.href">{{ notice.link.text }}</a>
    </div>
  </NoticeFrame>
</template>
