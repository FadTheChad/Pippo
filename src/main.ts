import ui from "@nuxt/ui/vue-plugin";
import { createApp } from "vue";
import { createRouter, createWebHashHistory } from "vue-router";
import { routes } from "vue-router/auto-routes";

import App from "./App.vue";
import "./assets/main.css";
import { installExternalLinkHandler } from "./lib/markdown";

const app = createApp(App);

const router = createRouter({
  routes: routes,
  history: createWebHashHistory(),
});

app.use(router);
app.use(ui);

app.mount("#app");
installExternalLinkHandler();
