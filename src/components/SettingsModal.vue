<script setup lang="ts">
import type { FormError, FormSubmitEvent } from "@nuxt/ui";
import { computed, reactive, ref, watch } from "vue";
import { commands } from "../bindings";
import { useSettings } from "../composables/useSettings";
import {
  buildModel,
  defaultProvider,
  detectProvider,
  getProvider,
  modelName,
  providers,
} from "../lib/providers";
import { errorText } from "../transport";

const { settingsOpen, refresh } = useSettings();
const toast = useToast();

const state = reactive({
  providerId: defaultProvider.id,
  name: "",
  baseUrl: "",
  apiKey: "",
});
const hasKey = ref(false);
const saving = ref(false);
const loading = ref(false);
const showKey = ref(false);
const showAdvanced = ref(false);
const search = ref("");

const providerItems = providers.map((p) => ({ label: p.label, value: p.id }));
const provider = computed(
  () => getProvider(state.providerId) ?? defaultProvider,
);
const fullModel = computed(() => buildModel(provider.value, state.name));
const modelItems = computed(() => {
  const items = [...provider.value.models];
  const current = state.name.trim();
  if (current && !items.includes(current)) items.unshift(current);
  return items;
});
const baseUrlHelp = computed(() =>
  provider.value.defaultBaseUrl
    ? `Default: ${provider.value.defaultBaseUrl}`
    : "Proxy or OpenAI-compatible server.",
);

function validate(s: typeof state): FormError[] {
  const errors: FormError[] = [];
  if (!s.name.trim()) {
    errors.push({ name: "name", message: "Enter a model name" });
  } else if (!buildModel(provider.value, s.name)) {
    errors.push({ name: "name", message: "Enter a model name" });
  }
  const url = s.baseUrl.trim();
  if (url && !/^https?:\/\/\S+$/i.test(url)) {
    errors.push({
      name: "baseUrl",
      message: "Use a full http:// or https:// URL",
    });
  }
  if (provider.value.custom && !url) {
    errors.push({
      name: "baseUrl",
      message: "Custom providers need a base URL",
    });
  }
  if (provider.value.needsKey && !hasKey.value && !s.apiKey.trim()) {
    errors.push({
      name: "apiKey",
      message: `${provider.value.label} needs an API key`,
    });
  }
  return errors;
}

watch(
  () => state.providerId,
  (id) => {
    const p = getProvider(id);
    if (!p) return;
    if (p.defaultBaseUrl && !state.baseUrl) state.baseUrl = p.defaultBaseUrl;
    if (p.custom || p.defaultBaseUrl) showAdvanced.value = true;
  },
);

watch(search, (v) => {
  if (v) state.name = v;
});

watch(
  settingsOpen,
  async (isOpen) => {
    if (!isOpen) return;
    loading.value = true;
    state.apiKey = "";
    showKey.value = false;
    const result = await commands.getAiSettings();
    if (result.status === "ok" && result.data) {
      const { model, baseUrl, hasApiKey } = result.data;
      const detected = detectProvider(model, baseUrl) ?? getProvider("custom");
      state.providerId = (detected ?? defaultProvider).id;
      state.name = detected ? modelName(detected, model) : model;
      state.baseUrl = baseUrl ?? "";
      hasKey.value = hasApiKey;
      showAdvanced.value = !!state.baseUrl;
    } else {
      hasKey.value = false;
    }
    search.value = "";
    loading.value = false;
  },
  { immediate: true },
);

async function save(event: FormSubmitEvent<typeof state>) {
  saving.value = true;
  const result = await commands.saveAiSettings({
    model: fullModel.value,
    baseUrl: event.data.baseUrl.trim() || null,
    apiKey: event.data.apiKey.trim() || null,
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
  await refresh();
  toast.add({ title: "Settings saved", color: "success" });
  settingsOpen.value = false;
}
</script>

<template>
  <UModal
    v-model:open="settingsOpen"
    title="Settings"
    description="Appearance and AI provider."
  >
    <template #body>
      <UForm
        id="settings-form"
        :state="state"
        :validate="validate"
        class="flex flex-col gap-5"
        @submit="save"
      >
        <UFormField label="Appearance" name="colorMode">
          <UColorModeSelect class="w-full" />
        </UFormField>

        <USeparator />

        <UFormField label="Provider" name="providerId">
          <URadioGroup
            v-model="state.providerId"
            :items="providerItems"
            variant="card"
            orientation="horizontal"
            size="xs"
            legend="AI provider"
            :ui="{ fieldset: 'gap-1.5' }"
          />
        </UFormField>

        <UFormField
          label="Model"
          name="name"
          :help="
            fullModel ? `Sent as ${fullModel}` : `e.g. ${provider.hint}`
          "
        >
          <UInputMenu
            v-model="state.name"
            v-model:search-term="search"
            :items="modelItems"
            create-item="always"
            :placeholder="provider.hint"
            :loading="loading"
            class="w-full"
            @create="(item: string) => (state.name = item.trim())"
          />
        </UFormField>

        <UFormField
          label="API key"
          name="apiKey"
          :help="
            hasKey
              ? 'A key is saved. Leave empty to keep it.'
              : 'Stored in the app database on this device, not in the OS keychain.'
          "
        >
          <UInput
            v-model="state.apiKey"
            :type="showKey ? 'text' : 'password'"
            class="w-full"
            autocomplete="off"
            :placeholder="hasKey ? '••••••••••••' : provider.needsKey ? '' : 'Optional'"
            :ui="{ trailing: 'pe-1' }"
          >
            <template #trailing>
              <UButton
                color="neutral"
                variant="link"
                size="sm"
                :icon="showKey ? 'i-lucide-eye-off' : 'i-lucide-eye'"
                :aria-label="showKey ? 'Hide key' : 'Show key'"
                :aria-pressed="showKey"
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
              label="Base URL"
              name="baseUrl"
              :help="baseUrlHelp"
              class="pt-2"
            >
              <UInput
                v-model="state.baseUrl"
                class="w-full"
                :placeholder="provider.defaultBaseUrl ?? 'http://localhost:1234/v1'"
              />
            </UFormField>
          </template>
        </UCollapsible>
      </UForm>
    </template>
    <template #footer>
      <div class="flex w-full justify-end gap-2">
        <UButton
          color="neutral"
          variant="ghost"
          label="Cancel"
          @click="settingsOpen = false"
        />
        <UButton
          type="submit"
          form="settings-form"
          label="Save"
          :loading="saving"
        />
      </div>
    </template>
  </UModal>
</template>
