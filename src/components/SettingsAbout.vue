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
      <AppLogo size="lg" />
      <p class="mt-3 text-xs text-muted">Pippo · Version {{ version }}</p>
      <p class="mt-3 text-sm text-muted">
        A local workspace for reading, writing and chat.
      </p>
      <a
        class="mt-2 inline-block text-sm text-primary underline"
        href="https://github.com/FadTheChad/Pippo"
        >Project repository</a
      >
    </div>
    <details>
      <summary class="mb-3 text-sm font-medium text-highlighted">
        Device diagnostics
      </summary>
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
    </details>
  </div>
</template>
