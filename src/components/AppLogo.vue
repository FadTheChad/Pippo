<script setup lang="ts">
withDefaults(defineProps<{ size?: "sm" | "md" | "lg" }>(), { size: "md" });

const sizes = { sm: "size-5", md: "size-7", lg: "size-12" };
</script>

<!--
  The mark lives once, in public/pippo.svg (also the favicon). Used as a mask,
  its shape takes the theme accent here and the "p" shows the surface behind.
-->
<template>
  <span
    class="logo shrink-0 bg-primary"
    :class="sizes[size]"
    aria-hidden="true"
  />
</template>

<style scoped>
.logo {
  display: block;
  mask: url("/pippo.svg") center / contain no-repeat;
  -webkit-mask: url("/pippo.svg") center / contain no-repeat;
}
</style>
