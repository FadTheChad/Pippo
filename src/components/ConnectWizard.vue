<script setup lang="ts">
import { computed, reactive, ref, toRef } from "vue";
import type { ProviderKind } from "../bindings";
import { useChatModel } from "../composables/useChatModel";
import { useConnectWizard } from "../composables/useConnectWizard";
import { useModels } from "../composables/useModels";
import { useProviders } from "../composables/useProviders";
import { useTabs } from "../composables/useTabs";
import { kindInfo, providerKinds, validateProvider } from "../lib/providers";
import { errorText } from "../transport";

const { open, conversationId } = useConnectWizard();
const { save } = useProviders();
const { lists, listModels } = useModels();
const { pick } = useChatModel(conversationId);
const { promptFocus } = useTabs();

const steps = [
  { value: "kind", slot: "kind", title: "Kind" },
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
    ? "Needs an API key"
    : k.needsBaseUrl
      ? "Needs a server URL"
      : "Runs locally",
}));
const initialDetails = () => ({
  kind: "openai" as ProviderKind,
  name: kindInfo("openai").label,
  baseUrl: "",
  apiKey: "",
});
const state = reactive(initialDetails());
const baseUrl = toRef(state, "baseUrl");
const info = computed(() => kindInfo(state.kind));
const advanced = ref(false);
const busy = ref(false);
const error = ref("");
const savedId = ref("");
const list = computed(() => lists[savedId.value]);
const manual = ref("");
const highlighted = ref("");
const choice = computed(() =>
  list.value?.error ? manual.value.trim() : highlighted.value,
);
const groups = computed(() => [
  {
    id: "models",
    items:
      list.value?.models.map(({ id, name }) => ({
        id,
        label: name || id,
        suffix: name && name !== id ? id : undefined,
        onSelect: () => choose(id),
      })) ?? [],
  },
]);

function selectKind(kind: ProviderKind) {
  if (kind === state.kind) return;
  if (state.name.trim() === info.value.label) state.name = kindInfo(kind).label;
  state.kind = kind;
  // Never carry credentials or an endpoint across provider kinds.
  state.apiKey = "";
  state.baseUrl = "";
  error.value = "";
  advanced.value = false;
}

function validate(details: typeof state) {
  const errors = validateProvider(details, { keepingKey: false });
  if (errors.some((e) => e.name === "baseUrl")) advanced.value = true;
  return errors;
}

async function connect() {
  if (busy.value || savedId.value) return;
  busy.value = true;
  error.value = "";
  try {
    const saved = await save({
      id: null,
      kind: state.kind,
      name: state.name.trim(),
      baseUrl: state.baseUrl.trim() || null,
      apiKey: state.apiKey.trim(),
    });
    if (!saved) {
      error.value =
        "Could not save the provider. Check the details and try again.";
      return;
    }
    state.apiKey = "";
    savedId.value = saved.id;
    manual.value = info.value.suggestions[0] ?? info.value.placeholder;
    step.value = "model";
    void listModels(saved.id);
  } catch (e) {
    error.value = errorText(e);
  } finally {
    busy.value = false;
  }
}

async function choose(model: string) {
  if (!model || !savedId.value || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    if (await pick({ providerId: savedId.value, model })) open.value = false;
    else error.value = "Could not choose this model. Try again.";
  } catch (e) {
    error.value = errorText(e);
  } finally {
    busy.value = false;
  }
}

function afterLeave() {
  if (open.value) return;
  Object.assign(state, initialDetails());
  step.value = "kind";
  error.value = "";
  savedId.value = "";
  manual.value = "";
  highlighted.value = "";
  advanced.value = false;
  conversationId.value = undefined;
  promptFocus.value++;
}
</script>

<template>
  <UModal
    v-model:open="open"
    title="Connect a provider"
    :dismissible="!busy"
    :close="!busy"
    :content="{ onCloseAutoFocus: (e) => e.preventDefault() }"
    :ui="{ footer: 'justify-between' }"
    @after:leave="afterLeave"
  >
    <template #body>
      <UStepper v-model="step" :items="steps" disabled>
        <template #kind>
          <URadioGroup
            :model-value="state.kind"
            :items="kinds"
            aria-label="Provider kind"
            variant="card"
            :ui="{ fieldset: 'grid gap-2 sm:grid-cols-2' }"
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
            class="pippo-rise flex flex-col gap-4"
            @submit="connect"
          >
            <UFormField label="Name" name="name" required>
              <UInput v-model="state.name" class="w-full" :maxlength="60" />
            </UFormField>
            <UFormField
              v-if="info.needsKey || state.kind === 'openaiCompatible'"
              label="API key"
              name="apiKey"
              :required="info.needsKey"
            >
              <UInput
                v-model="state.apiKey"
                type="password"
                autocomplete="off"
                class="w-full"
                :placeholder="info.needsKey ? undefined : 'Optional'"
              />
            </UFormField>
            <UFormField
              v-if="info.needsBaseUrl"
              label="Base URL"
              name="baseUrl"
              required
            >
              <UInput
                v-model="baseUrl"
                class="w-full"
                placeholder="http://localhost:1234/v1"
              />
            </UFormField>
            <UCollapsible v-else v-model:open="advanced">
              <UButton
                color="neutral"
                variant="link"
                size="xs"
                class="px-0"
                label="Advanced"
                trailing-icon="i-lucide-chevron-down"
              />
              <template #content>
                <UFormField label="Base URL" name="baseUrl" class="pt-2">
                  <UInput
                    v-model="baseUrl"
                    class="w-full"
                    :placeholder="info.defaultBaseUrl"
                  />
                </UFormField>
              </template>
            </UCollapsible>
          </UForm>
        </template>
        <template #model>
          <div class="pippo-rise">
            <p
              v-if="!list || list.loading"
              role="status"
              class="text-sm text-muted"
            >
              Loading models…
            </p>
            <div v-else-if="list.error" class="flex flex-col gap-3">
              <p role="alert" class="text-sm text-error">
                Could not load models: {{ list.error }}
              </p>
              <UFormField label="Model ID">
                <UInput
                  v-model="manual"
                  :placeholder="info.placeholder"
                  class="w-full"
                  @keydown.enter.prevent="choose(choice)"
                />
              </UFormField>
            </div>
            <UCommandPalette
              v-else
              :groups="groups"
              :disabled="busy"
              placeholder="Search models…"
              :fuse="{ resultLimit: list.models.length }"
              :virtualize="list.models.length > 50"
              class="max-h-80"
              @highlight="highlighted = $event?.value.id ?? ''"
            />
          </div>
        </template>
      </UStepper>
      <p v-if="error" role="alert" class="mt-3 text-sm text-error">
        {{ error }}
      </p>
    </template>
    <template #footer>
      <UButton
        color="neutral"
        variant="ghost"
        label="Back"
        :disabled="step !== 'details' || busy"
        @click="step = 'kind'"
      />
      <UButton
        v-if="step === 'kind'"
        label="Continue"
        @click="step = 'details'"
      />
      <UButton
        v-else-if="step === 'details'"
        type="submit"
        form="connect-provider-details"
        label="Connect"
        :loading="busy"
      />
      <div v-else class="flex gap-2">
        <UButton
          color="neutral"
          variant="ghost"
          label="Skip"
          :disabled="busy"
          @click="open = false"
        />
        <UButton
          label="Use model"
          :disabled="!choice || list?.loading"
          :loading="busy"
          @click="choose(choice)"
        />
      </div>
    </template>
  </UModal>
</template>
