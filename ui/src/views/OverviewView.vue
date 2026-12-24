<script setup lang="ts">
import { useOrganization } from '../session'
import BalancesView from './BalancesView.vue'

/** The front page of an organization. */
const organization = useOrganization()
</script>

<template>
  <BalancesView v-if="organization" :organization="organization" />
</template>
