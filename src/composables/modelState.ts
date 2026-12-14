import { ref } from "vue";
import type { ModelRef } from "../bindings";
export const defaultModel = ref<ModelRef | null>(null);
export const picking = ref(false);
