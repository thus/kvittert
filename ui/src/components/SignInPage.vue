<script setup lang="ts">
import { providerName, signInWith, type SignInOption } from '../session'
import { t } from '../text'
import NoticeFrame from './NoticeFrame.vue'

/** A button for each provider, where more than one is configured. */
defineProps<{ options: SignInOption[]; returnTo: string; switchAccount: boolean }>()
</script>

<template>
  <NoticeFrame>
    <h1>{{ t.signIn.title }}</h1>
    <p>{{ t.signIn.text }}</p>
    <ul class="options">
      <li v-for="option in options" :key="option.id">
        <a class="btn" :href="signInWith(option.id, returnTo, switchAccount)">
          {{ t.signIn.with(providerName(option.id, option)) }}
        </a>
      </li>
    </ul>
  </NoticeFrame>
</template>

<style scoped>
.options {
  display: grid;
  gap: 10px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.options .btn {
  width: 100%;
  min-height: 44px;
  white-space: normal;
  text-align: center;
}
</style>
