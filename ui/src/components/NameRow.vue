<script setup lang="ts">
/** The name of a row above its amounts, on phones, where there is no room for it beside them. */
defineProps<{ name: string; columns: number }>()
</script>

<template>
  <!-- The row itself has it too, for who has it read. -->
  <tr class="on-phone name" aria-hidden="true">
    <td :colspan="columns">{{ name }}</td>
  </tr>
</template>

<style scoped>
.table .name td {
  padding-bottom: 0;
}
</style>
