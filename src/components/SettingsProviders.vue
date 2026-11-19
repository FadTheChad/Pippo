<script setup lang="ts">
import type { FormError } from "@nuxt/ui";
import { computed, reactive, ref, watch } from "vue";
import type {
  ProviderDto_Serialize as ProviderDto,
  ProviderKind,
} from "../bindings";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import { isValidBaseUrl, kindInfo, providerKinds } from "../lib/providers";
import DeleteConfirmModal from "./DeleteConfirmModal.vue";

const { providers, loaded, loadError, load, save, remove } = useProviders();
const { lists, listModels } = useModels();
const { settingsOpen } = useSettings();

/** The connection being edited, "new" for the create form, null for the list. */
const editing = ref<ProviderDto | "new" | null>(null);
const saving = ref(false);
const showKey = ref(false);
const removeKey = ref(false);
const showAdvanced = ref(false);
const deleteTarget = ref<ProviderDto | null>(null);
const deleteOpen = ref(false);

const state = reactive({
  kind: "openai" as ProviderKind,
  name: kindInfo("openai").label,
  apiKey: "",
  baseUrl: "",
});

const kindItems = providerKinds.map((k) => ({ label: k.label, value: k.kind }));
const existing = computed(() =>
  editing.value && editing.value !== "new" ? editing.value : null,
);
const info = computed(() => kindInfo(state.kind));
const keptKey = computed(() => !!existing.value?.hasApiKey && !removeKey.value);
// First run goes straight to the form.
const showForm = computed(
  () =>
    editing.value !== null ||
    (loaded.value && !loadError.value && !providers.value.length),
);

function startCreate() {
  editing.value = "new";
  reset("openai", "", "");
}

function startEdit(p: ProviderDto) {
  editing.value = p;
  reset(p.kind, p.name, p.baseUrl ?? "");
}

function reset(kind: ProviderKind, name: string, baseUrl: string) {
  state.kind = kind;
  state.name = name || kindInfo(kind).label;
  state.apiKey = "";
  state.baseUrl = baseUrl;
  showKey.value = false;
  removeKey.value = false;
  showAdvanced.value = !!baseUrl || !!kindInfo(kind).needsBaseUrl;
}

function selectKind(kind: ProviderKind) {
  // Keep a custom name; follow the kind while it is still the default label.
  if (state.name.trim() === info.value.label) state.name = kindInfo(kind).label;
  state.kind = kind;
  if (kindInfo(kind).needsBaseUrl) showAdvanced.value = true;
}

function close() {
  editing.value = null;
  reset("openai", "", "");
}

watch(settingsOpen, (open) => {
  if (!open) close();
});

function validate(s: typeof state): FormError[] {
  const errors: FormError[] = [];
  const name = s.name.trim();
  if (!name) errors.push({ name: "name", message: "Enter a name" });
  else if (name.length > 60) {
    errors.push({ name: "name", message: "Use at most 60 characters" });
  }
  const url = s.baseUrl.trim();
  if (url && !isValidBaseUrl(url)) {
    errors.push({ name: "baseUrl", message: "Use a full http(s) URL" });
  } else if (!url && info.value.needsBaseUrl) {
    showAdvanced.value = true;
    errors.push({ name: "baseUrl", message: "Enter the server URL" });
  }
  if (info.value.needsKey && !keptKey.value && !s.apiKey.trim()) {
    errors.push({ name: "apiKey", message: "Enter an API key" });
  }
  return errors;
}

async function submit() {
  if (saving.value) return;
  saving.value = true;
  const key = state.apiKey.trim();
  try {
    const saved = await save({
      id: existing.value?.id ?? null,
      kind: state.kind,
      name: state.name.trim(),
      baseUrl: state.baseUrl.trim() || null,
      // null keeps the stored key, "" removes it.
      apiKey: key || (keptKey.value ? null : ""),
    });
    if (!saved) return;
    close();
    // Surfaces in the row, so users see whether the connection works.
    void listModels(saved.id);
  } finally {
    saving.value = false;
  }
}

function askDelete(p: ProviderDto) {
  deleteTarget.value = p;
  deleteOpen.value = true;
}

async function confirmDelete() {
  const p = deleteTarget.value;
  deleteOpen.value = false;
  if (p) await remove(p.id);
}

function status(p: ProviderDto) {
  const list = lists[p.id];
  if (!list) return null;
  if (list.loading) return { text: "Checking…", error: false };
  if (list.error) return { text: list.error, error: true };
  const n = list.models.length;
  return { text: `${n} ${n === 1 ? "model" : "models"}`, error: false };
}

function keyText(p: ProviderDto) {
  if (p.hasApiKey) return "Key saved";
  return kindInfo(p.kind).needsKey ? "No key" : null;
}
</script>

<template>
  <div>
    <UAlert
      v-if="loadError"
      title="Could not load providers"
      color="error"
      variant="subtle"
      class="mb-6"
      :actions="[{ label: 'Try again', onClick: load }]"
    />

    <UForm
      v-if="showForm"
      id="provider-form"
      :state="state"
      :validate="validate"
      :disabled="saving"
      class="flex flex-col gap-5"
      @submit="submit"
    >
      <div class="flex items-center gap-2">
        <UButton
          v-if="providers.length"
          icon="i-lucide-arrow-left"
          color="neutral"
          variant="ghost"
          size="sm"
          aria-label="Back to providers"
          @click="close"
        />
        <h2 class="text-sm font-medium text-highlighted">
          {{ existing ? existing.name : "New provider" }}
          <span v-if="existing" class="ms-1.5 font-normal text-dimmed">
            {{ info.label }}
          </span>
        </h2>
      </div>

      <UFormField v-if="!existing" label="Kind" name="kind">
        <URadioGroup
          :model-value="state.kind"
          :items="kindItems"
          variant="card"
          orientation="horizontal"
          size="xs"
          :ui="{ fieldset: 'flex-wrap gap-1.5' }"
          @update:model-value="selectKind"
        />
      </UFormField>

      <UFormField label="Name" name="name">
        <UInput v-model="state.name" class="w-full" :maxlength="60" />
      </UFormField>

      <UFormField
        label="API key"
        name="apiKey"
        :help="keptKey ? 'Leave empty to keep the saved key.' : undefined"
      >
        <UInput
          v-model="state.apiKey"
          :type="showKey ? 'text' : 'password'"
          class="w-full"
          autocomplete="off"
          :placeholder="keptKey ? '••••••••••••' : info.needsKey ? '' : 'Optional'"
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
        <template v-if="existing?.hasApiKey && !info.needsKey" #hint>
          <UButton
            color="neutral"
            variant="link"
            size="xs"
            class="p-0"
            :label="removeKey ? 'Keep saved key' : 'Remove saved key'"
            @click="removeKey = !removeKey"
          />
        </template>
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
            :required="info.needsBaseUrl"
            :help="info.defaultBaseUrl ? `Default: ${info.defaultBaseUrl}` : undefined"
            class="pt-2"
          >
            <UInput
              v-model="state.baseUrl"
              class="w-full"
              :placeholder="info.defaultBaseUrl ?? 'http://localhost:1234/v1'"
            />
          </UFormField>
        </template>
      </UCollapsible>

      <div class="flex justify-end gap-2 border-t border-default pt-5">
        <UButton
          color="neutral"
          variant="ghost"
          label="Cancel"
          @click="providers.length ? close() : (settingsOpen = false)"
        />
        <UButton
          type="submit"
          :label="existing ? 'Save' : 'Add provider'"
          :loading="saving"
        />
      </div>
    </UForm>

    <div v-else-if="loaded" class="flex flex-col gap-4">
      <div class="flex items-center justify-between gap-4">
        <h2 class="text-sm font-medium text-highlighted">Providers</h2>
        <UButton
          icon="i-lucide-plus"
          label="Add"
          color="neutral"
          variant="outline"
          size="sm"
          @click="startCreate"
        />
      </div>
      <ul class="divide-y divide-default border-y border-default">
        <li
          v-for="p in providers"
          :key="p.id"
          class="flex items-center gap-3 py-3"
        >
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm text-highlighted">{{ p.name }}</p>
            <p class="flex min-w-0 gap-1.5 text-xs text-muted">
              <span class="shrink-0">{{ kindInfo(p.kind).label }}</span>
              <template v-if="keyText(p)">
                <span aria-hidden="true">·</span>
                <span
                  class="shrink-0"
                  :class="p.hasApiKey ? '' : 'text-warning'"
                  >{{
                    keyText(p)
                  }}</span
                >
              </template>
              <template v-if="status(p)">
                <span aria-hidden="true">·</span>
                <span
                  class="truncate"
                  :class="status(p)?.error ? 'text-error' : ''"
                  :title="status(p)?.text"
                  role="status"
                  >{{
                    status(p)?.text
                  }}</span
                >
              </template>
            </p>
          </div>
          <UButton
            icon="i-lucide-pencil"
            color="neutral"
            variant="ghost"
            size="sm"
            :aria-label="`Edit ${p.name}`"
            @click="startEdit(p)"
          />
          <UButton
            icon="i-lucide-trash-2"
            color="neutral"
            variant="ghost"
            size="sm"
            :aria-label="`Delete ${p.name}`"
            @click="askDelete(p)"
          />
        </li>
      </ul>
    </div>

    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete provider?"
      :description="`“${deleteTarget?.name ?? ''}” and its saved key will be removed.`"
      @confirm="confirmDelete"
    />
  </div>
</template>
