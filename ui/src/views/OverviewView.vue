<script setup lang="ts">
import { useOrganization } from '../session'
import BalancesView from './BalancesView.vue'
import SetUpView from './SetUpView.vue'

/** The front page; or, for who has yet to make the organization, where they do. */
const organization = useOrganization()
</script>

<template>
  <BalancesView v-if="organization" :organization="organization" />
  <SetUpView v-else />
</template>
