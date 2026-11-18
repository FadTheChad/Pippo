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
const savedProviderId = ref<string | null>(null);
const canReuseSavedKey = computed(
  () => hasKey.value && state.providerId === savedProviderId.value,
);
const saving = ref(false);
const loading = ref(false);
const loadError = ref("");
const loadAttempt = ref(0);
const showKey = ref(false);
const showAdvanced = ref(false);

const providerItems = providers.map((p) => ({ label: p.label, value: p.id }));
const provider = computed(
  () => getProvider(state.providerId) ?? defaultProvider,
);
const fullModel = computed(() => buildModel(provider.value, state.name));
const baseUrlHelp = computed(() =>
  provider.value.defaultBaseUrl
    ? `Default: ${provider.value.defaultBaseUrl}`
    : "Proxy or OpenAI-compatible server.",
);

function validate(s: typeof state): FormError[] {
  const errors: FormError[] = [];
  if (!s.name.trim()) {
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
  if (provider.value.needsKey && !canReuseSavedKey.value && !s.apiKey.trim()) {
    errors.push({
      name: "apiKey",
      message: `${provider.value.label} needs an API key`,
    });
  }
  return errors;
}

function selectProvider(id: string) {
  const p = getProvider(id);
  if (!p || id === state.providerId) return;
  state.providerId = id;
  state.name = "";
  state.apiKey = "";
  state.baseUrl = p.defaultBaseUrl ?? "";
  showAdvanced.value = !!(p.custom || p.defaultBaseUrl);
}

watch(
  [settingsOpen, loadAttempt],
  async ([isOpen], _, onCleanup) => {
    if (!isOpen) return;
    let active = true;
    onCleanup(() => {
      active = false;
    });
    loading.value = true;
    loadError.value = "";
    state.apiKey = "";
    showKey.value = false;
    try {
      const result = await commands.getAiSettings();
      if (result.status === "error") throw result.error;
      if (!active) return;
      const config = result.data;
      const detected = config
        ? (detectProvider(config.model, config.baseUrl) ??
          getProvider("custom") ??
          defaultProvider)
        : defaultProvider;
      state.providerId = detected.id;
      state.name = config ? modelName(detected, config.model) : "";
      state.baseUrl = config?.baseUrl ?? "";
      hasKey.value = config?.hasApiKey ?? false;
      savedProviderId.value = config ? state.providerId : null;
      showAdvanced.value = !!state.baseUrl;
    } catch (error) {
      if (active) loadError.value = errorText(error);
    } finally {
      if (active) loading.value = false;
    }
  },
  { immediate: true },
);

async function save(event: FormSubmitEvent<typeof state>) {
  if (loading.value || loadError.value || saving.value) return;
  saving.value = true;
  try {
    const result = await commands.saveAiSettings({
      model: fullModel.value,
      baseUrl: event.data.baseUrl.trim() || null,
      apiKey: event.data.apiKey.trim() || (canReuseSavedKey.value ? null : ""),
    });
    if (result.status === "error") throw result.error;
    if (await refresh())
      toast.add({ title: "Settings saved", color: "success" });
    settingsOpen.value = false;
  } catch (error) {
    toast.add({
      title: "Could not save",
      description: errorText(error),
      color: "error",
    });
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <UModal
    v-model:open="settingsOpen"
    title="Settings"
    description="Appearance and AI provider."
  >
    <template #body>
      <UAlert
        v-if="loadError"
        title="Could not load settings"
        :description="loadError"
        color="error"
        class="mb-4"
        :actions="[{ label: 'Try again', onClick: () => loadAttempt++ }]"
      />
      <UForm
        id="settings-form"
        :state="state"
        :validate="validate"
        :disabled="loading || saving || !!loadError"
        class="flex flex-col gap-5"
        @submit="save"
      >
        <UFormField label="Appearance" name="colorMode">
          <UColorModeSelect class="w-full" />
        </UFormField>

        <USeparator />

        <UFormField label="AI provider" name="providerId">
          <URadioGroup
            :model-value="state.providerId"
            @update:model-value="selectProvider"
            :items="providerItems"
            variant="card"
            orientation="horizontal"
            size="xs"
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
            mode="autocomplete"
            :items="provider.models"
            :content="{ hideWhenEmpty: true }"
            :trailing-icon="provider.models.length ? undefined : false"
            :placeholder="provider.hint"
            :loading="loading"
            class="w-full"
          />
        </UFormField>

        <UFormField
          label="API key"
          name="apiKey"
          :help="
            canReuseSavedKey
              ? 'A key is saved. Leave empty to keep it.'
              : 'Stored in the app database on this device, not in the OS keychain.'
          "
        >
          <UInput
            v-model="state.apiKey"
            :type="showKey ? 'text' : 'password'"
            class="w-full"
            autocomplete="off"
            :placeholder="canReuseSavedKey ? '••••••••••••' : provider.needsKey ? '' : 'Optional'"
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
          :disabled="loading || !!loadError"
          :loading="saving"
        />
      </div>
    </template>
  </UModal>
</template>
