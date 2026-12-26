<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import type {
  ProviderDto_Serialize as ProviderDto,
  ProviderKind,
} from "../bindings";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useSettings } from "../composables/useSettings";
import {
  changeKind,
  focusInvalidProvider,
  kindInfo,
  providerKinds,
  validateProvider,
} from "../lib/providers";
import { errorText } from "../transport";
import DeleteConfirmModal from "./DeleteConfirmModal.vue";

const { providers, loaded, loading, loadError, load, save, remove } =
  useProviders();
const { lists, listModels } = useModels();
const { settingsOpen, settingsSection } = useSettings();

/** The connection being edited, "new" for the create form, null for the list. */
const editing = ref<ProviderDto | "new" | null>(null);
const saving = ref(false);
const showKey = ref(false);
const removeKey = ref(false);
const showAdvanced = ref(false);
const deleteTarget = ref<ProviderDto | null>(null);
const deleteOpen = ref(false);
const removing = ref("");
const saveError = ref("");
const deleteError = ref("");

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
  showAdvanced.value = !!baseUrl;
  saveError.value = "";
}

function selectKind(kind: ProviderKind) {
  changeKind(state, kind);
  showKey.value = false;
  showAdvanced.value = false;
  saveError.value = "";
}

function close() {
  editing.value = null;
  reset("openai", "", "");
}

watch(settingsOpen, (open) => {
  if (!open) close();
});

// Settings mounts every section. Only contact providers when their list is visible.
watch(
  [settingsOpen, settingsSection, providers, showForm],
  () => {
    if (
      !settingsOpen.value ||
      settingsSection.value !== "providers" ||
      showForm.value
    )
      return;
    for (const p of providers.value) {
      if (!lists[p.id]) void listModels(p.id);
    }
  },
  { immediate: true },
);

function validate(s: typeof state) {
  const errors = validateProvider(s, { keepingKey: keptKey.value });
  if (errors.some((error) => error.name === "baseUrl"))
    showAdvanced.value = true;
  return errors;
}

async function submit() {
  if (saving.value) return;
  saving.value = true;
  saveError.value = "";
  const key = state.apiKey.trim();
  try {
    const saved = await save({
      id: existing.value?.id ?? null,
      kind: state.kind,
      name: state.name.trim(),
      baseUrl: state.baseUrl.trim() || null,
      // null keeps the stored key, "" removes it.
      apiKey: key || (removeKey.value ? "" : null),
    });
    close();
    void listModels(saved.id);
  } catch (e) {
    saveError.value = `Could not save the provider. ${errorText(e)}`;
  } finally {
    saving.value = false;
  }
}

function askDelete(p: ProviderDto) {
  deleteError.value = "";
  deleteTarget.value = p;
  deleteOpen.value = true;
}

async function confirmDelete() {
  const p = deleteTarget.value;
  deleteOpen.value = false;
  if (!p || removing.value) return;
  removing.value = p.id;
  try {
    await remove(p.id);
  } catch (e) {
    deleteError.value = `Could not delete ${p.name}. ${errorText(e)}`;
  } finally {
    removing.value = "";
  }
}

const catalog = (id: string) => lists[id];
function retryable(id: string) {
  const list = catalog(id);
  return list && !list.loading && (list.error || !list.models.length);
}
function status(p: ProviderDto) {
  const list = catalog(p.id);
  if (!list || list.loading) return "Checking models…";
  const n = list.models.length;
  if (!n)
    return list.error && !list.loaded
      ? "Connection failed"
      : "No models returned";
  return `${n} ${n === 1 ? "model" : "models"}`;
}

function keyText(p: ProviderDto) {
  if (p.hasApiKey === null) return "Keychain unavailable";
  if (p.hasApiKey) return "Key saved";
  return kindInfo(p.kind).needsKey ? "No key" : null;
}
</script>

<template>
  <div>
    <p
      v-if="loading || (!loaded && !loadError)"
      role="status"
      class="mb-4 text-sm text-muted"
    >
      {{ loaded ? 'Refreshing providers…' : 'Loading providers…' }}
    </p>
    <UAlert
      v-if="loadError"
      :title="loaded ? 'Could not refresh providers' : 'Could not load providers'"
      :description="loadError"
      :color="loaded ? 'warning' : 'error'"
      variant="subtle"
      class="mb-4 wrap-anywhere"
      :actions="[{ label: 'Retry', color: 'neutral', variant: 'outline', onClick: load }]"
    />

    <UAlert
      v-if="!showForm && providers.some(p=>p.hasApiKey===null)"
      class="mb-4"
      color="warning"
      variant="subtle"
      title="Unlock your keychain to check saved keys"
      :actions="[{label:'Check again',color:'neutral',variant:'outline',loading,onClick:load}]"
    />
    <UForm
      v-if="showForm"
      id="provider-form"
      :state="state"
      :validate="validate"
      :disabled="saving"
      class="flex flex-col gap-4 [@media(max-height:600px)]:gap-2"
      @error="focusInvalidProvider('provider-form')"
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
        <h2 class="min-w-0 text-sm font-medium wrap-anywhere text-highlighted">
          {{ existing ? existing.name : "New provider" }}
          <span v-if="existing" class="ms-1.5 font-normal text-dimmed">
            {{ info.label }}
          </span>
        </h2>
      </div>

      <UFormField v-if="!existing" label="Provider" name="kind">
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

      <UFormField label="Name" name="name" required>
        <UInput v-model="state.name" class="w-full" :maxlength="60" />
      </UFormField>

      <UFormField
        v-if="info.needsBaseUrl"
        label="Base URL"
        name="baseUrl"
        required
      >
        <UInput
          v-model="state.baseUrl"
          class="w-full"
          placeholder="http://localhost:1234/v1"
        />
      </UFormField>

      <UFormField
        label="API key"
        name="apiKey"
        :required="info.needsKey && !keptKey"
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

      <UCollapsible v-if="!info.needsBaseUrl" v-model:open="showAdvanced">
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

      <p v-if="saveError" role="alert" class="text-sm wrap-anywhere text-error">
        {{ saveError }}
      </p>
      <div
        class="flex justify-end gap-2 border-t border-default pt-5 [@media(max-height:600px)]:pt-2"
      >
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

    <div v-else-if="providers.length" class="flex flex-col gap-4">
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
      <p
        v-if="deleteError"
        role="alert"
        class="text-sm wrap-anywhere text-error"
      >
        {{ deleteError }}
      </p>
      <ul class="divide-y divide-default border-y border-default">
        <li v-for="p in providers" :key="p.id" class="py-3">
          <div class="flex items-center gap-1">
            <div class="min-w-0 flex-1">
              <p class="truncate text-sm text-highlighted" :title="p.name">
                {{ p.name }}
              </p>
              <p class="flex flex-wrap gap-x-1.5 text-xs text-muted">
                <span>{{ kindInfo(p.kind).label }}</span>
                <template v-if="keyText(p)">
                  <span aria-hidden="true">·</span>
                  <span :class="p.hasApiKey ? '' : 'text-warning'">{{
                    keyText(p)
                  }}</span>
                </template>
                <span aria-hidden="true">·</span>
                <span role="status">{{ status(p) }}</span>
              </p>
            </div>
            <UButton
              icon="i-lucide-refresh-cw"
              color="neutral"
              variant="ghost"
              size="sm"
              class="compact-action"
              :label="retryable(p.id) ? 'Retry' : undefined"
              :aria-label="`Refresh models for ${p.name}`"
              :loading="catalog(p.id)?.loading"
              :disabled="removing === p.id"
              @click="listModels(p.id, true)"
            />
            <UButton
              icon="i-lucide-pencil"
              color="neutral"
              variant="ghost"
              size="sm"
              class="compact-action"
              :aria-label="`Edit ${p.name}`"
              :disabled="removing === p.id"
              @click="startEdit(p)"
            />
            <UButton
              icon="i-lucide-trash-2"
              color="neutral"
              variant="ghost"
              size="sm"
              class="compact-action"
              :aria-label="`Delete ${p.name}`"
              :loading="removing === p.id"
              :disabled="!!removing"
              @click="askDelete(p)"
            />
          </div>
          <p
            v-if="catalog(p.id)?.error"
            role="alert"
            class="mt-2 text-sm wrap-anywhere"
            :class="catalog(p.id)?.loaded ? 'text-warning' : 'text-error'"
          >
            <template v-if="catalog(p.id)?.loaded"
              >Refresh failed. Showing previous results.
            </template>
            {{ catalog(p.id)?.error }}
          </p>
        </li>
      </ul>
    </div>

    <DeleteConfirmModal
      v-model:open="deleteOpen"
      title="Delete provider?"
      confirm-label="Delete provider"
      :description="`“${deleteTarget?.name ?? ''}” and its saved key will be removed. This can’t be undone.`"
      @confirm="confirmDelete"
    />
  </div>
</template>
