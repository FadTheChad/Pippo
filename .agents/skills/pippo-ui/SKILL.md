---
name: pippo-ui
description: Implement or review Vue and Nuxt UI interactions in Pippo.
---

Check the locked Nuxt UI version, its Vue installation guide and relevant component documentation. Use the Vue plugin, not Nuxt-only APIs. Inspect existing patterns and docs/DESIGN.md. Use shared menu items for right-click and keyboard-accessible actions. Verify focus, IME, Escape, reduced motion, 720×480 and wide layouts. For theme changes inspect all five palettes in both modes including the prompt, code, overlays and sidebar.

Treat the rendered checks in docs/DESIGN.md as a release gate. Exercise the actual controls in light and dark, include long content and empty states, and inspect screenshots at both widths for clipping, missing icons, cramped labels and unintended scroll. Compare live and restored tool output. Report the runtime used and any untested interactions. Type checks and mounted tests alone cannot verify the layout.
