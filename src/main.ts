import "@comark/plugin-katex/katex.css";
import ui from "@nuxt/ui/vue-plugin";
import { createApp } from "vue";

import App from "./App.vue";
import { installExternalLinkHandler } from "./lib/markdown";
import { router } from "./router";

const app = createApp(App);

app.use(router);
app.use(ui);

void router.isReady().then(() => {
  app.mount("#app");
  installExternalLinkHandler();
});
