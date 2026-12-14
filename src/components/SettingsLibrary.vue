<script setup lang="ts">
import { libraryDefault, noteDefault } from "../composables/useStudyState";
</script>
<template>
  <div class="grid gap-6">
    <UFormField
      label="Library access for new chats"
      description="Selected passages are sent to the model you choose."
      ><USelect
        v-model="libraryDefault"
        :items="[{label:'Off',value:'off'},{label:'All books',value:'all'}]"
      /></UFormField
    ><UFormField label="Initial note selection"
      ><USelect
        v-model="noteDefault"
        :items="[{label:'Current section',value:'section'},{label:'Whole book',value:'book'}]"
      /></UFormField
    >
  </div>
</template>
