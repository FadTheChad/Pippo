<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { commands, type SectionDto } from "../../../bindings";
import { errorText } from "../../../transport";

const props = defineProps<{ section?: SectionDto | null }>();

const text = ref("");
const loaded = ref(false);
const loadError = ref("");
let attempt = 0;

const paragraphs = computed(() =>
  text.value
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.trim())
    .filter(Boolean),
);

const pageRange = computed(() => {
  const section = props.section;
  if (!section || section.startPage == null || section.endPage == null)
    return "";
  return section.startPage === section.endPage
    ? `Page ${section.startPage}`
    : `Pages ${section.startPage}-${section.endPage}`;
});

async function load() {
  const sectionId = props.section?.id;
  const current = ++attempt;
  loadError.value = "";
  if (!sectionId) {
    text.value = "";
    loaded.value = true;
    return;
  }

  loaded.value = false;
  try {
    const result = await commands.getSectionText(sectionId);
    if (result.status === "error") throw result.error;
    if (current !== attempt) return;
    text.value = result.data;
    loaded.value = true;
  } catch (error) {
    if (current === attempt) loadError.value = errorText(error);
  }
}

watch(
  () => props.section?.id,
  () => void load(),
  { immediate: true },
);
</script>

<template>
  <article class="h-full overflow-y-auto px-6 py-8 sm:px-10">
    <div class="mx-auto w-full max-w-2xl">
      <template v-if="section">
        <header class="mb-8 border-b border-default pb-5">
          <h2 class="text-2xl font-light tracking-tight text-highlighted">
            {{ section.title }}
          </h2>
          <p class="mt-1.5 text-xs text-dimmed">{{ pageRange }}</p>
        </header>

        <UAlert
          v-if="loadError"
          title="Could not load this section"
          :description="loadError"
          color="error"
          variant="subtle"
          icon="i-lucide-circle-alert"
          :actions="[{ label: 'Try again', onClick: load }]"
        />
        <div v-else-if="!loaded" class="flex flex-col gap-4" role="status">
          <span class="sr-only">Loading section…</span>
          <USkeleton class="h-4 w-full" />
          <USkeleton class="h-4 w-11/12" />
          <USkeleton class="h-4 w-4/5" />
        </div>
        <div
          v-else
          class="flex flex-col gap-5 text-[15px]/7 whitespace-pre-line text-default select-text"
        >
          <p v-for="(paragraph, index) in paragraphs" :key="index">
            {{ paragraph }}
          </p>
          <p v-if="!paragraphs.length" class="text-sm text-dimmed">
            This section has no text.
          </p>
        </div>
      </template>
      <p v-else class="py-16 text-center text-sm text-dimmed">
        Choose a section to read.
      </p>
    </div>
  </article>
</template>
