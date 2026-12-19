<script setup lang="ts">
import { getTauriVersion } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import {
  useDevicePixelRatio,
  usePreferredReducedMotion,
  useWindowSize,
} from "@vueuse/core";
import { computed, onMounted, ref } from "vue";
import { version } from "../../package.json";
import { notify, notifyError } from "../lib/notify";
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

async function copyReport() {
  const lines = report.value.map(({ label, value }) => `${label}: ${value}`);
  try {
    await navigator.clipboard.writeText(
      `Pippo ${version}\n${lines.join("\n")}`,
    );
    notify({ title: "Diagnostics copied" });
  } catch (error) {
    notifyError("Could not copy diagnostics", error);
  }
}
</script>

<template>
  <div class="space-y-8">
    <div class="py-6">
      <AppLogo size="lg" />
      <p class="mt-3 text-xs text-muted">Pippo · Version {{ version }}</p>
      <p class="mt-3 text-sm text-muted">
        Made with
        <span class="text-primary" aria-label="love" role="img">♥</span>
        by F.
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
          v-for="detail in [...report, ...localDetails]"
          :key="detail.label"
          class="flex flex-wrap justify-between gap-2 py-3 text-sm"
        >
          <dt class="text-muted">{{ detail.label }}</dt>
          <dd class="text-highlighted">{{ detail.value }}</dd>
        </div>
      </dl>
      <UButton
        class="mt-3"
        color="neutral"
        variant="outline"
        size="sm"
        icon="i-lucide-copy"
        label="Copy diagnostics"
        title="Excludes language and time zone"
        @click="copyReport"
      />
    </details>
  </div>
</template>
