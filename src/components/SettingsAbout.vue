<script setup lang="ts">
import { getTauriVersion } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import {
  useDevicePixelRatio,
  usePreferredReducedMotion,
  useTimeoutFn,
  useWindowSize,
} from "@vueuse/core";
import { computed, onMounted, ref } from "vue";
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
const desktop = isTauri();
const tauriVersion = ref("");
const { pixelRatio } = useDevicePixelRatio();
const { width, height } = useWindowSize();
const reducedMotion = usePreferredReducedMotion();
onMounted(async () => {
  if (desktop) {
    try {
      tauriVersion.value = await getTauriVersion();
    } catch {
      tauriVersion.value = "Version unavailable";
    }
  }
});

// UA strings can include custom product names and paths. Only report known
// engine tokens, not the raw string or an inferred system package version.
const engine = agent.match(/(?:Edg|Chrome|Firefox|AppleWebKit)\/[\d.]+/g);
const engineVersion = engine?.at(-1)?.replace("/", " ") ?? "Unavailable";
const webview = {
  Windows: "WebView2",
  macOS: "WKWebView",
  Linux: "WebKitGTK",
  Unknown: "Unknown",
}[platform];
const report = computed(() => [
  {
    label: "Environment",
    value: desktop ? `Tauri ${tauriVersion.value}`.trim() : "Browser",
  },
  { label: "Build", value: import.meta.env.DEV ? "Development" : "Production" },
  { label: "Operating system", value: platform },
  ...(desktop ? [{ label: "Webview", value: webview }] : []),
  { label: "Reported engine", value: engineVersion },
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
  {
    label: "Window",
    value: `${width.value} × ${height.value} at ${pixelRatio.value}×`,
  },
  {
    label: "Reduced motion",
    value: reducedMotion.value === "reduce" ? "On" : "Off",
  },
]);
const localDetails = [
  { label: "Language", value: navigator.language },
  {
    label: "Time zone",
    value: Intl.DateTimeFormat().resolvedOptions().timeZone || "Unavailable",
  },
];

const copied = ref(false);
const copyFailed = ref(false);
const { start: resetCopy } = useTimeoutFn(
  () => {
    copied.value = false;
  },
  1800,
  { immediate: false },
);

async function copyReport() {
  const lines = report.value.map(({ label, value }) => `${label}: ${value}`);
  try {
    await navigator.clipboard.writeText(
      `Pippo ${version}\n${lines.join("\n")}`,
    );
    copied.value = true;
    copyFailed.value = false;
    resetCopy();
  } catch {
    copied.value = false;
    copyFailed.value = true;
  }
}
</script>

<template>
  <div class="mx-auto max-w-lg">
    <div class="flex flex-col items-center pb-6 pt-2 md:pb-8 md:pt-6">
      <AppLogo size="lg" />
      <h2
        class="mt-3 flex items-baseline gap-2 select-text text-xl font-semibold text-highlighted"
      >
        Pippo
        <span class="text-sm font-normal tabular-nums text-muted"
          >v{{ version }}</span
        >
      </h2>
      <p class="mt-1 text-sm text-muted">
        Made with
        <span class="text-primary" aria-label="love" role="img">♥</span>
        by F.
      </p>
      <UButton
        class="mt-4"
        color="neutral"
        variant="outline"
        size="sm"
        to="https://github.com/FadTheChad/Pippo"
        external
        label="View on GitHub"
        trailing-icon="i-lucide-arrow-up-right"
      />
    </div>
    <UCollapsible class="border-t border-default pt-2">
      <UButton
        class="group w-full justify-between"
        color="neutral"
        variant="ghost"
        label="Device diagnostics"
        trailing-icon="i-lucide-chevron-down"
        :ui="{trailingIcon:'size-4 text-muted group-aria-expanded:rotate-180'}"
      />
      <template #content>
        <div class="px-2.5 pt-2">
          <dl class="select-text space-y-2 text-sm">
            <div
              v-for="detail in [...report, ...localDetails]"
              :key="detail.label"
              class="flex flex-wrap justify-between gap-x-4 gap-y-1"
            >
              <dt class="text-muted">{{ detail.label }}</dt>
              <dd class="tabular-nums text-highlighted wrap-anywhere">
                {{ detail.value }}
              </dd>
            </div>
          </dl>
          <div class="mt-4 flex flex-wrap items-center gap-3">
            <UButton
              color="neutral"
              variant="outline"
              size="sm"
              :icon="copied ? 'i-lucide-check' : 'i-lucide-copy'"
              :label="copied ? 'Diagnostics copied' : 'Copy diagnostics'"
              @click="copyReport"
            />
            <span class="text-xs text-muted"
              >Excludes language and time zone.</span
            >
          </div>
          <p v-if="copyFailed" role="alert" class="mt-2 text-sm text-error">
            Could not copy diagnostics. Select the details above and copy them
            manually.
          </p>
        </div>
      </template>
    </UCollapsible>
  </div>
</template>
