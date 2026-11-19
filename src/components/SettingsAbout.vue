<script setup lang="ts">
import { version } from "../../package.json";
import AppLogo from "./AppLogo.vue";

const agent = navigator.userAgent;
const platform = /Windows/.test(agent)
  ? "Windows"
  : /Mac/.test(agent)
    ? "macOS"
    : /Linux/.test(agent)
      ? "Linux"
      : "Unknown";
const details = [
  { label: "Operating system", value: platform },
  {
    label: "Logical processors",
    value: navigator.hardwareConcurrency
      ? String(navigator.hardwareConcurrency)
      : "Unavailable",
  },
  {
    label: "Display",
    value: `${screen.width} × ${screen.height} logical pixels`,
  },
  { label: "Language", value: navigator.language },
  {
    label: "Time zone",
    value: Intl.DateTimeFormat().resolvedOptions().timeZone || "Unavailable",
  },
];
</script>

<template>
  <div class="space-y-8">
    <div class="py-6">
      <div class="flex items-center gap-3">
        <AppLogo />
        <div>
          <h2 class="text-3xl font-semibold tracking-tight text-highlighted">
            Pippo
          </h2>
          <p class="text-xs text-muted">Version {{ version }}</p>
        </div>
      </div>
      <p class="mt-3 flex items-center gap-2 text-sm text-highlighted">
        <UIcon name="i-lucide-heart" class="size-4 text-primary" />
        Made with love by F.
      </p>
    </div>
    <section>
      <h3 class="mb-3 text-sm font-medium text-highlighted">Device</h3>
      <dl class="divide-y divide-default border-y border-default">
        <div
          v-for="detail in details"
          :key="detail.label"
          class="flex flex-wrap justify-between gap-2 py-3 text-sm"
        >
          <dt class="text-muted">{{ detail.label }}</dt>
          <dd class="text-highlighted">{{ detail.value }}</dd>
        </div>
      </dl>
    </section>
  </div>
</template>
