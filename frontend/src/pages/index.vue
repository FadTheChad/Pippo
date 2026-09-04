<script setup lang="ts">
import { computed } from 'vue'
import { useColorMode } from '@vueuse/core'

const colorMode = useColorMode({
  disableTransition: false,
})

const isDark = computed({
  get() {
    return colorMode.value === 'dark'
  },
  set(value: boolean) {
    colorMode.value = value ? 'dark' : 'light'
  },
})
</script>

<template>
  <UButton to="/chat">Click</UButton>
</template>
