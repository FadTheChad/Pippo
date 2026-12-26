<script setup lang="ts">
import { computed, reactive, ref, useTemplateRef, watch } from "vue";
import type {
  ProviderDto_Serialize as ProviderDto,
  ProviderKind,
} from "../bindings";
import { useChatModel } from "../composables/useChatModel";
import { useConnectWizard } from "../composables/useConnectWizard";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useDialogFocus } from "../composables/useShell";
import {
  changeKind,
  focusInvalidProvider,
  kindInfo,
  providerKinds,
  validateProvider,
} from "../lib/providers";
import { errorText } from "../transport";

const { open, conversationId, returnTarget } = useConnectWizard();
const restoreOrigin = useDialogFocus(() => open.value, returnTarget);
const { save } = useProviders();
const { lists, listModels } = useModels();
const { pick, pickError } = useChatModel(conversationId);

const steps = [
  { value: "kind", slot: "kind", title: "Provider" },
  { value: "details", slot: "details", title: "Details" },
  { value: "model", slot: "model", title: "Model" },
] satisfies {
  value: "kind" | "details" | "model";
  slot: string;
  title: string;
}[];
const step = ref<(typeof steps)[number]["value"]>("kind");
const kinds = providerKinds.map((k) => ({
  value: k.kind,
  label: k.label,
  description: k.needsKey
    ? "API key"
    : k.needsBaseUrl
      ? "Custom endpoint"
      : "Local",
}));
const initialDetails = () => ({
  kind: "openai" as ProviderKind,
  name: kindInfo("openai").label,
  baseUrl: "",
  apiKey: "",
});
const state = reactive(initialDetails());
const info = computed(() => kindInfo(state.kind));
const advanced = ref(false);
const removeKey = ref(false);
const busy = ref(false);
const error = ref("");
const saved = ref<ProviderDto | null>(null);
const keptKey = computed(() => !!saved.value?.hasApiKey && !removeKey.value);
const list = computed(() => (saved.value ? lists[saved.value.id] : undefined));
const manual = ref("");
const choice = computed(() => manual.value.trim());
const manualMode = ref(false);
const search = ref("");
const showManual = computed(
  () => manualMode.value || !list.value?.models.length,
);
const body = useTemplateRef<HTMLElement>("body");
const groups = computed(() => [
  {
    id: "models",
    items:
      list.value?.models.map(({ id, name }) => ({
        label: name || id,
        suffix: name && name !== id ? id : undefined,
        onSelect: (e: Event) => {
          e.preventDefault();
          void choose(id);
        },
      })) ?? [],
  },
]);

function focusStep() {
  if (!open.value) return;
  const selector =
    step.value === "kind"
      ? '[role="radio"][aria-checked="true"]'
      : 'input:not([type="hidden"]):not(:disabled)';
  body.value?.querySelector<HTMLElement>(selector)?.focus();
}

watch([step, showManual], focusStep, { flush: "post" });

function selectKind(kind: ProviderKind) {
  if (kind === state.kind) return;
  changeKind(state, kind);
  error.value = "";
  advanced.value = false;
}

function validate(details: typeof state) {
  const errors = validateProvider(details, { keepingKey: keptKey.value });
  if (errors.some((e) => e.name === "baseUrl")) advanced.value = true;
  return errors;
}

async function connect() {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    // Corrections update the same connection. A blank key keeps the stored one.
    saved.value = await save({
      id: saved.value?.id ?? null,
      kind: state.kind,
      name: state.name.trim(),
      baseUrl: state.baseUrl.trim() || null,
      apiKey: state.apiKey.trim() || (removeKey.value ? "" : null),
    });
    state.apiKey = "";
    removeKey.value = false;
    step.value = "model";
    retry();
  } catch (e) {
    error.value = `Could not save the provider. ${errorText(e)}`;
  } finally {
    busy.value = false;
  }
}

function retry() {
  if (!saved.value) return;
  error.value = "";
  manualMode.value = !!choice.value;
  void listModels(saved.value.id, true);
}

async function choose(model: string) {
  if (!model || !saved.value || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    if (await pick({ providerId: saved.value.id, model })) open.value = false;
    else
      error.value =
        pickError.value || "Could not choose this model. Try again.";
  } finally {
    busy.value = false;
  }
}

function onManualEnter(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  event.preventDefault();
  void choose(choice.value);
}

function afterLeave() {
  if (open.value) return;
  Object.assign(state, initialDetails());
  step.value = "kind";
  error.value = "";
  saved.value = null;
  removeKey.value = false;
  manual.value = "";
  manualMode.value = false;
  search.value = "";
  advanced.value = false;
  conversationId.value = undefined;
}
</script>

<template>
  <UModal
    v-model:open="open"
    title="Connect a provider"
    :dismissible="!busy"
    :close="!busy"
    :content="{
      onOpenAutoFocus: (e) => { e.preventDefault(); focusStep() },
      onCloseAutoFocus: restoreOrigin,
      onEscapeKeyDown: (e) => {
        if (e.isComposing || e.keyCode === 229) e.preventDefault();
        else if (step === 'model' && !showManual && search) {
          e.preventDefault();
          search = '';
        }
      },
    }"
    :ui="{
      content: 'max-w-xl sm:max-h-[calc(100dvh-2rem)]',
      header: 'min-h-0 shrink-0 py-3',
      body: 'min-h-0 py-4 sm:py-4',
      footer: 'shrink-0 justify-end py-3',
    }"
    @after:leave="afterLeave"
  >
    <template #body>
      <div ref="body">
        <UStepper
          v-model="step"
          :items="steps"
          size="xs"
          disabled
          :ui="{
            root: 'gap-3',
            item: 'flex items-center justify-center gap-1.5',
            container: 'static',
            wrapper: 'mt-0',
            separator: 'start-[calc(50%+3.25rem)] end-[calc(-50%+3.25rem)] top-1/2 h-px',
            title: 'group-data-[state=active]:text-highlighted text-muted',
          }"
        >
          <template #kind>
            <URadioGroup
              :model-value="state.kind"
              :items="kinds"
              aria-label="Provider"
              variant="card"
              :ui="{
                fieldset: 'grid gap-2 sm:grid-cols-2',
                item: 'items-center px-3 py-2.5 sm:last:col-span-2',
                wrapper: 'flex min-w-0 flex-wrap items-center justify-between gap-x-2',
                description: 'text-xs',
              }"
              class="pippo-rise"
              @update:model-value="selectKind"
            />
          </template>
          <template #details>
            <UForm
              id="connect-provider-details"
              :state="state"
              :validate="validate"
              :disabled="busy"
              class="pippo-rise flex flex-col gap-3"
              @error="focusInvalidProvider('connect-provider-details')"
              @submit="connect"
            >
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
                v-if="info.needsKey || state.kind === 'openaiCompatible'"
                label="API key"
                name="apiKey"
                :required="info.needsKey && !keptKey"
                :help="keptKey ? 'Leave empty to keep the saved key.' : undefined"
              >
                <UInput
                  v-model="state.apiKey"
                  type="password"
                  autocomplete="off"
                  class="w-full"
                  :placeholder="keptKey ? '••••••••••••' : info.needsKey ? undefined : 'Optional'"
                />
                <template v-if="saved?.hasApiKey && !info.needsKey" #hint>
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
              <UCollapsible v-if="!info.needsBaseUrl" v-model:open="advanced">
                <UButton
                  color="neutral"
                  variant="link"
                  size="sm"
                  class="group px-0"
                  label="Advanced"
                  trailing-icon="i-lucide-chevron-down"
                  :ui="{ trailingIcon: 'group-data-[state=open]:rotate-180' }"
                />
                <template #content>
                  <UFormField label="Base URL" name="baseUrl" class="pt-2">
                    <UInput
                      v-model="state.baseUrl"
                      class="w-full"
                      :placeholder="info.defaultBaseUrl"
                    />
                  </UFormField>
                </template>
              </UCollapsible>
            </UForm>
          </template>
          <template #model>
            <div class="pippo-rise flex flex-col gap-3">
              <template v-if="showManual">
                <p
                  v-if="list?.loading"
                  role="status"
                  class="text-sm text-muted"
                >
                  Loading models…
                </p>
                <div v-else-if="!list?.models.length" class="space-y-2">
                  <div v-if="list?.error" role="alert" class="text-sm">
                    <p class="font-medium text-error">Could not load models</p>
                    <p
                      class="mt-1 max-h-16 overflow-y-auto wrap-anywhere text-muted"
                    >
                      {{ list.error }}
                    </p>
                    <p class="mt-1">Check the provider address or API key.</p>
                  </div>
                  <p v-else class="text-sm text-muted">
                    The provider returned no models.
                  </p>
                  <div class="flex gap-2">
                    <UButton
                      color="neutral"
                      variant="outline"
                      size="sm"
                      label="Retry"
                      :disabled="busy"
                      @click="retry"
                    />
                    <UButton
                      color="neutral"
                      variant="ghost"
                      size="sm"
                      label="Edit connection"
                      :disabled="busy"
                      @click="error = ''; step = 'details'"
                    />
                  </div>
                </div>
                <UFormField label="Enter a model ID manually">
                  <UInput
                    v-model="manual"
                    :placeholder="info.exampleId ? `Example: ${info.exampleId}` : 'Model ID'"
                    class="w-full"
                    :readonly="busy"
                    @update:model-value="manualMode = true"
                    @keydown.enter="onManualEnter"
                  />
                </UFormField>
              </template>
              <UCommandPalette
                v-else-if="list"
                v-model:search-term="search"
                :groups="groups"
                :loading="busy"
                placeholder="Search models…"
                size="sm"
                :fuse="{ resultLimit: list.models.length }"
                :virtualize="list.models.length > 50 ? { estimateSize: 32, overscan: 12 } : false"
                class="max-h-[min(20rem,calc(100dvh-15rem))]"
                :ui="{ input: 'shrink-0 [&>input]:h-9 [&>input]:pe-9', content: 'min-h-0', viewport: 'min-h-0 overscroll-contain', item: 'min-h-8 data-highlighted:before:bg-selected' }"
              >
                <template v-if="search" #close>
                  <UButton
                    color="neutral"
                    variant="ghost"
                    size="xs"
                    icon="i-lucide-x"
                    aria-label="Clear search"
                    class="compact-action"
                    @click="search = ''; focusStep()"
                  />
                </template>
              </UCommandPalette>
            </div>
          </template>
        </UStepper>
      </div>
    </template>
    <template #footer>
      <div class="flex w-full flex-col gap-2">
        <p
          v-if="error"
          role="alert"
          class="max-h-16 overflow-y-auto text-sm wrap-anywhere text-error"
        >
          {{ error }}
        </p>
        <div class="flex flex-wrap items-center justify-end gap-2">
          <template v-if="step === 'kind'">
            <UButton
              color="neutral"
              variant="ghost"
              label="Cancel"
              @click="open = false"
            />
            <UButton label="Continue" @click="step = 'details'" />
          </template>
          <template v-else-if="step === 'details'">
            <UButton
              color="neutral"
              variant="ghost"
              label="Back"
              class="me-auto"
              :disabled="busy"
              @click="error = ''; step = saved ? 'model' : 'kind'"
            />
            <UButton
              type="submit"
              form="connect-provider-details"
              :label="saved ? 'Save and retry' : 'Connect'"
              :loading="busy"
            />
          </template>
          <template v-else>
            <UButton
              v-if="list?.models.length"
              color="neutral"
              variant="ghost"
              class="me-auto"
              :label="showManual ? 'Browse models' : 'Enter ID manually'"
              :disabled="busy"
              @click="error = ''; manualMode = !manualMode"
            />
            <UButton
              color="neutral"
              variant="ghost"
              label="Skip"
              :disabled="busy"
              @click="open = false"
            />
            <UButton
              v-if="showManual"
              label="Use model"
              :disabled="!choice"
              :loading="busy"
              @click="choose(choice)"
            />
          </template>
        </div>
      </div>
    </template>
  </UModal>
</template>
