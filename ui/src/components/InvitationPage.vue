<script setup lang="ts">
import type { Offer } from '../api'
import { acceptWith, providerName, type SignInOption } from '../session'
import { rolesText, t } from '../text'
import NoticeFrame from './NoticeFrame.vue'

/** What an invitation gives, and the ways to sign in to accept it. */
defineProps<{ offer: Offer; options: SignInOption[]; token: string }>()
</script>

<template>
  <NoticeFrame>
    <h1>{{ t.invitation.title(offer.organization) }}</h1>
    <p>{{ t.invitation.text(offer.invitedBy, offer.organization) }}</p>
    <dl>
      <div>
        <dt class="quiet small">{{ t.invitation.for }}</dt>
        <dd>{{ offer.name }}</dd>
      </div>
      <div>
        <dt class="quiet small">{{ t.invitation.access }}</dt>
        <dd>{{ rolesText(offer) }}</dd>
      </div>
    </dl>
    <p>{{ t.invitation.choose }}</p>
    <ul class="options">
      <li v-for="option in options" :key="option.id">
        <a class="btn" :href="acceptWith(option.id, token)">
          {{ t.signIn.with(providerName(option.id, option)) }}
        </a>
      </li>
    </ul>
  </NoticeFrame>
</template>

<style scoped>
h1,
p {
  overflow-wrap: anywhere;
}

dl {
  display: grid;
  gap: 8px;
  padding: 12px 16px;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--sunken);
}

dd {
  font-weight: 600;
  overflow-wrap: anywhere;
}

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
