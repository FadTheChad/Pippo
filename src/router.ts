import { createRouter, createWebHashHistory } from "vue-router";
import { routes } from "vue-router/auto-routes";

export const router = createRouter({
  routes,
  history: createWebHashHistory(),
});
