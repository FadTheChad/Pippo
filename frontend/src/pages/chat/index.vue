<script setup lang="ts">
import { computed, onUnmounted, ref } from 'vue'
import { Markdown } from '@comark/vue'
import shiki from '@comark/vue/plugins/shiki'
import { ChatService } from '@bindings/pippo/services'

const input = ref('')

const messages = ref([
  {
    id: '1',
    role: 'user',
    parts: [
      {
        type: 'text',
        text: 'Hey! Can you explain what Nuxt UI is in a few words?',
      },
    ],
  },
  {
    id: '2',
    role: 'assistant',
    parts: [
      {
        type: 'text',
        text: '**Nuxt UI** is a component library for Vue and Nuxt apps. It gives you:\n\n- 125+ accessible components built on Reka UI\n- Styling powered by Tailwind CSS\n- Dark mode, i18n and theming out of the box\n\nYou drop components like `UButton` or `UChatMessages` into your templates and you are good to go.',
      },
    ],
  },
  {
    id: '3',
    role: 'user',
    parts: [{ type: 'text', text: 'Nice. How would a simple button look?' }],
  },
  {
    id: '4',
    role: 'assistant',
    parts: [
      {
        type: 'text',
        text: 'Here you go:\n\n```vue\n<template>\n  <UButton icon="i-lucide-rocket" size="lg">\n    Launch\n  </UButton>\n</template>\n```\n\nThat renders a solid primary button with a rocket icon — no extra CSS needed.',
      },
    ],
  },
  {
    id: '5',
    role: 'user',
    parts: [{ type: 'text', text: 'Love it, thanks!' }],
  },
  {
    id: '6',
    role: 'assistant',
    parts: [
      {
        type: 'text',
        text: 'Anytime! This conversation is just hardcoded mock data — wire it up to a backend later to get real answers.',
      },
    ],
  },
])

const streamingId = ref<string | null>(null)
const status = computed(() => (streamingId.value ? 'streaming' : 'ready'))

let streamTimer: ReturnType<typeof setInterval> | undefined

async function onSubmit() {
  const text = input.value.trim()
  if (!text || streamingId.value) return

  messages.value.push({
    id: crypto.randomUUID(),
    role: 'user',
    parts: [{ type: 'text', text }],
  })
  input.value = ''

  const reply = [
    `You said: "${text}" — here is a **mock streamed** reply:`,
    '',
    '- It arrives chunk by chunk',
    '- `Markdown` re-parses on every chunk',
    '- Code blocks highlight as they complete:',
    '',
    '```ts',
    'const stream = (text: string, n: number) => text.slice(0, n)',
    '```',
    '',
    'Wire this up to a real backend later to replace the mock.',
    ...((await ChatService.GetAll()) ?? []),
  ].join('\n')

  messages.value.push({
    id: crypto.randomUUID(),
    role: 'assistant',
    parts: [{ type: 'text', text: '' }],
  })

  const assistant = messages.value[messages.value.length - 1]!
  streamingId.value = assistant.id

  let index = 0
  streamTimer = setInterval(() => {
    index += 3
    assistant.parts[0]!.text = reply.slice(0, index)
    if (index >= reply.length) {
      clearInterval(streamTimer)
      streamingId.value = null
    }
  }, 24)
}

onUnmounted(() => clearInterval(streamTimer))
</script>

<template>
  <div class="flex flex-col h-screen">
    <header
      class="shrink-0 flex items-center justify-between gap-2 px-4 h-14 border-b border-default"
    >
      <div class="flex items-center gap-2 font-semibold">
        <UIcon name="i-lucide-bot" class="size-5 text-primary" />
        <span>Pippo Chat</span>
      </div>

      <UColorModeButton />
    </header>

    <div class="flex-1 overflow-y-auto">
      <div class="mx-auto flex min-h-full w-full max-w-3xl flex-col gap-4 px-4 py-6">
        <UChatMessages
          :messages="messages"
          :status="status"
          should-auto-scroll
          :ui="{
            viewport: 'top-auto bottom-28',
          }"
        >
          <template #content="{ message }">
            <template v-for="(part, index) in message.parts" :key="`${message.id}-${index}`">
              <Suspense v-if="message.role === 'assistant'">
                <Markdown
                  :value="part.text"
                  :streaming="message.id === streamingId"
                  :plugins="[shiki()]"
                  class="*:first:mt-0 *:last:mb-0"
                  caret
                />
              </Suspense>
              <p v-else class="whitespace-pre-wrap">
                {{ part.text }}
              </p>
            </template>
          </template>
        </UChatMessages>

        <UChatPrompt v-model="input" class="sticky bottom-6" @submit="onSubmit">
          <UChatPromptSubmit />
        </UChatPrompt>
      </div>
    </div>
  </div>
</template>
