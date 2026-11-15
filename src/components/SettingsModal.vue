<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { commands } from "../bindings";
import { errorText } from "../transport";

const open = defineModel<boolean>("open", { default: false });
const toast = useToast();

const model = ref("");
const baseUrl = ref("");
const apiKey = ref("");
const hasKey = ref(false);
const saving = ref(false);
const showKey = ref(false);
const showAdvanced = ref(false);

const providers = [
  { label: "OpenAI", prefix: "openai/", hint: "gpt-5.5" },
  { label: "Anthropic", prefix: "anthropic/", hint: "claude-sonnet-5-5" },
  { label: "Google Gemini", prefix: "gemini/", hint: "gemini-2.5-pro" },
  { label: "OpenRouter", prefix: "openrouter/", hint: "vendor/model" },
  { label: "Ollama", prefix: "ollama/", hint: "llama3" },
  { label: "DeepSeek", prefix: "deepseek/", hint: "deepseek-chat" },
  { label: "Custom", prefix: "openai/", hint: "model", custom: true },
];

const custom = ref(false);
const currentPrefix = computed(() => {
  if (custom.value) return "custom";
  return providers.find((p) => !p.custom && model.value.startsWith(p.prefix))
    ?.prefix;
});

function pick(p: (typeof providers)[number]) {
  custom.value = !!p.custom;
  const slash = model.value.indexOf("/");
  const rest = slash >= 0 ? model.value.slice(slash + 1) : model.value;
  model.value = p.prefix + rest;
  if (p.custom) showAdvanced.value = true;
}

function isActive(p: (typeof providers)[number]) {
  return p.custom ? custom.value : currentPrefix.value === p.prefix;
}

const modelValid = computed(() => {
  const m = model.value.trim();
  const i = m.indexOf("/");
  return i > 0 && i < m.length - 1;
});

watch(open, async (isOpen) => {
  if (!isOpen) return;
  const result = await commands.getAiSettings();
  if (result.status === "ok" && result.data) {
    model.value = result.data.model;
    baseUrl.value = result.data.baseUrl ?? "";
    hasKey.value = result.data.hasApiKey;
    showAdvanced.value = !!baseUrl.value;
    custom.value = !!baseUrl.value && model.value.startsWith("openai/");
  }
  apiKey.value = "";
  showKey.value = false;
});

async function save() {
  saving.value = true;
  const result = await commands.saveAiSettings({
    model: model.value.trim(),
    baseUrl: baseUrl.value.trim() || null,
    apiKey: apiKey.value || null,
  });
  saving.value = false;
  if (result.status === "error") {
    toast.add({
      title: "Could not save",
      description: errorText(result.error),
      color: "error",
    });
    return;
  }
  toast.add({ title: "Settings saved", color: "success" });
  open.value = false;
}
</script>

<template>
  <UModal
    v-model:open="open"
    title="AI provider"
    description="Choose a provider and model."
  >
    <template #body>
      <div class="flex flex-col gap-4">
        <div class="flex flex-wrap gap-1.5">
          <UButton
            v-for="p in providers"
            :key="p.label"
            size="xs"
            :color="isActive(p) ? 'primary' : 'neutral'"
            :variant="isActive(p) ? 'soft' : 'outline'"
            :label="p.label"
            @click="pick(p)"
          />
        </div>
        <UFormField
          label="Model"
          :error="
            model && !modelValid ? 'Use the form vendor/model' : undefined
          "
          help="Format: vendor/model, e.g. anthropic/claude-sonnet-5-5"
        >
          <UInput v-model="model" class="w-full" placeholder="vendor/model" />
        </UFormField>
        <UFormField
          label="API key"
          :help="
            hasKey
              ? 'A key is stored. Leave empty to keep it.'
              : 'Stored locally on this device only.'
          "
        >
          <UInput
            v-model="apiKey"
            :type="showKey ? 'text' : 'password'"
            class="w-full"
            autocomplete="off"
            :ui="{ trailing: 'pe-1' }"
          >
            <template #trailing>
              <UButton
                color="neutral"
                variant="link"
                size="sm"
                :icon="showKey ? 'i-lucide-eye-off' : 'i-lucide-eye'"
                :aria-label="showKey ? 'Hide key' : 'Show key'"
                @click="showKey = !showKey"
              />
            </template>
          </UInput>
        </UFormField>
        <UCollapsible v-model:open="showAdvanced">
          <UButton
            color="neutral"
            variant="link"
            size="xs"
            class="px-0"
            label="Advanced"
            trailing-icon="i-lucide-chevron-down"
          />
          <template #content>
            <UFormField
              label="Base URL (optional)"
              help="Proxy or OpenAI-compatible server."
              class="pt-2"
            >
              <UInput
                v-model="baseUrl"
                class="w-full"
                placeholder="http://localhost:1234/v1"
              />
            </UFormField>
          </template>
        </UCollapsible>
      </div>
    </template>
    <template #footer>
      <UButton :loading="saving" :disabled="!modelValid" @click="save"
        >Save</UButton
      >
    </template>
  </UModal>
</template>
