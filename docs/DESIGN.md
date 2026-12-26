# Pippo design system

Pippo is a quiet place to think with an AI. The interface should feel like a clean page, not a control panel.

Code owners: tokens, themes and motion utilities live in `src/assets/main.css`; the theme list in `src/composables/useAppearance.ts`; tab rules in `src/lib/tabs.ts` and `src/composables/useTabs.ts`; the mark in `public/pippo.svg`.

## Principles

- Less is more, and comforting. Every label must help a decision.
- No explanatory subtitles, no suggestion chips, no promo copy, no cards inside cards.
- Character comes from composition, typography and colour, not from extra copy or decorative icons.
- Flat surfaces and hairline borders. The prompt is the only floating surface.
- Motion is calm and short. It confirms what happened; it never entertains.
- Prefer Nuxt UI components and tokens over custom equivalents. Check props and slots in the Nuxt UI docs before changing UI.

## Layout

Three regions, nothing else:

1. **Title bar** (`--titlebar-height`, 2.5rem). Window drag region, tabs, the "+" button. macOS keeps native traffic lights; Windows and Linux are undecorated and draw their own controls.
2. **Sidebar**, collapsible. Background `--surface-sidebar`. Holds the wordmark, workspace search, library and chat list. Keep “Search chats” visible under the Chats heading when expanded. It searches titles and messages in place; Escape clears the query. Streaming chats show the pulsing dot.
3. **Content panel**. Background `--surface-canvas` (`bg-default`). Shows the active tab's page: chat, library or book reader. Switching tabs cross-fades the page.

There is no dashboard. Nothing sits between launching the app and typing.

## Home: the empty chat

`/` resolves to an empty chat draft (`/new/:draftId`). The draft has no database row until the first message.

The empty chat shows only:

- the Pippo mark, breathing slowly (`pippo-breathe`);
- a time-of-day greeting in the display face;
- the prompt, centred.

- If no AI provider is configured, one quiet "Connect a provider" link opens the wizard. If a provider is saved without a model, offer "Choose a model" instead. Give writing priority over the greeting when vertical space is tight.

On first send the prompt glides to the bottom of the panel (~450ms) and the draft tab becomes the chat in place. The tab does not close and reopen.

## Commands and wizards

- Slash commands are discovered only by typing `/` as the whole draft. There are no chips, hints or a launcher button. The menu is a compact list anchored above the prompt: icon, verb label, a short muted description. Focus stays in the prompt; arrows move, Enter runs, Escape closes.
- Hide a command where it does not apply rather than showing it disabled. Escape leaves the text intact and treats it as a normal message until edited.
- A wizard is one `UModal` with a `UStepper`: one decision per step, verb buttons in the footer ("Continue", "Connect", "Use model"), Back only while it is safe. Step content enters with `pippo-rise`; the old step leaves at once.

## Workspace status and permissions

Keep the bottom strip quiet: current work on the left, message count and reported token usage on the right. Do not repeat the prompt’s model, folder or effort settings. Thinking opens next to Send. Hovering a level previews its shape without changing the chat. Click a level, use the arrow keys, or scroll over the large glyph to select it. Auto uses the model’s default; Off explicitly requests no reasoning. The glyph settles after each change and stays still at rest.

Folder access and library access are separate decisions. Show each file diff inline during the reply, with Apply and Decline actions only in review mode. The project picker controls permissions. Show Auto-apply or Review edits beside writable folders. Never describe a proposal as an applied edit.

## Tool activity

Use one compact disclosure per action. Verb, relative path and change counts share a baseline. A reviewed change and its saved snapshot use the same numbered viewer; the pending version alone has decision buttons. Keep old and new coordinates separate, include the nearest three unchanged lines, and show additions and removals with signs as well as color. Use the Markdown syntax palette. Never treat file contents as rendered markup. A record without a payload is a quiet, non-interactive activity row, not an empty expander.

Before shipping UI changes, inspect the built surface at 720×480 and desktop width in light and dark. Check keyboard operation, visible focus, unapplied and applied states, empty data, unusually long labels and overflow. For tool changes, open a reloaded chat as well as a pending review; verify literal HTML, gutter alignment after insertions, keyboard disclosure, and both decisions. Scroll long code within the viewer, never the chat horizontally. Fix visual defects before handoff.

## Notes view

- The source and note share a single workspace. Keep one pane by default. Offer a resizable split from 780px of workspace width, with the chapter list in an overlay when two panes need room. Never shrink the editor to make space for navigation.
- Manual writing needs no provider. Use the formatting toolbar only for documents the editor can preserve; Markdown stays available. Keep generation controls out of ordinary editing. Preserve the reader while opening a note in the same book.
- Right-click and overflow menus share actions. Do not replace native text selection menus. Keep keyboard alternatives for essential actions.
- Export preview changes should transition visible pages, not animate individual glyphs. Keep the last valid layout while repaginating and suppress effects for reduced motion.

- The note header (title, status line, actions, progress) stays fixed; only the body scrolls. One bar counts completed sections; a single section is indeterminate. Continue notes resumes at the last completed part. Keep in-progress edits when changing tabs or notes.
- While generating, the status line reads "Thinking · n of m" or "Writing notes · n of m". Reasoning is a collapsed "Thinking…" row above the body that disappears when text starts. It is never saved.
- A failed note shows one inline error with the stored reason; a toast appears only for notes you are not looking at.
- Keep the current selection and instructions on failure. A chapter includes its subsections; show the included children and mark partial selections distinctly. Keep a previous unfinished part until its replacement is checkpointed. If a final save cannot be verified, keep the output available for copying and retry.
- Math in notes and chat renders with KaTeX and inherits the text colour; long display formulas scroll sideways.

## Tabs

The reading pane owns its available width. Below 620px the chapter rail becomes an overlay. Opening a note or a book citation preserves the source page and zoom. Ask about a section or a note opens a new chat scoped to its book. The composer shows the attached source and its library scope separately. Global search includes chats, book titles, notes and actions.

There is no pinned home tab. Tab kinds: `draft`, `chat`, `library`, `book`.

Behaviour:

- "+" opens a new chat tab (Ctrl/Cmd+T). The library opens from the sidebar or Ctrl/Cmd+Shift+N.
- Closing the last tab leaves a fresh empty chat. Closing a lone empty draft does nothing.
- Keep a draft with unsent text, sources, a folder or thinking settings open when navigating elsewhere. Empty drafts can be reused.
- Tabs reorder by drag. Closing a chat tab never stops its stream; deleting the chat does.

Look:

- Soft pills in the title bar. No dividers, no rings.
- Resting tab: transparent, muted text.
- Hover: a gentle tint.
- Active tab: a persistent selected fill, stronger title and soft shadow. Use a quieter fill for hover.
- Close button: visible on hover and on the active tab.
- Library and book tabs show a small book icon. A streaming chat shows a pulsing accent dot (`pippo-pulse`).
- Tabs grow in when opened, shrink out when closed and slide when reordered.

## Brand mark

A rounded lowercase "p" drawn as a single stroke. Its bowl is a speech bubble. It sits on an accent-coloured rounded tile.

- `public/pippo.svg` is the single source: the favicon, in the Paper palette, with the "p" cut out of the tile.
- `src/components/AppLogo.vue` uses that file as a CSS mask filled with `bg-primary`, so in-app the tile follows the theme accent and the "p" shows the surface behind it. Change the shape only in the SVG.
- Use the mark alone. Do not add a wordmark next to it, except the sidebar wordmark set in the display face.

## Typography

| Role | Family | Use |
| --- | --- | --- |
| UI | Inter Variable | Everything by default |
| Display | Jost Variable (geometric, Futura-like), light weight | The empty-chat greeting and the sidebar wordmark only |
| Code | JetBrains Mono | Code blocks, inline code, tool output |

- Fonts come from `@fontsource-variable/*` and are declared in `@theme` as `--font-sans`, `--font-display` and `--font-mono`.
- The display face is rare on purpose. Do not use it for headings, buttons or labels.
- Sentence case everywhere. No all-caps labels.
- Use 16px semibold section headings, 14px navigation, 12–13px secondary details and 15–16px reading text. Distinguish the current row by weight as well as fill. Keep compact icon targets at least 28px across.

## Shape

- Nuxt UI radius base is 5px (`--ui-radius`): sm 5px, md 7.5px, lg 10px, xl 15px.
- Hairline borders (`--ui-border`, `--ui-border-muted`). Surfaces are flat.
- Shadows are soft and reserved for the active tab, the prompt and overlays.
- The chat and note composers share a `rounded-2xl` frame with a faint dark shadow, never a glow. Only chat uses acrylic over scrolling content. Keep the tighter radius scale for controls inside the frame and elsewhere.
- One focus style, defined in `main.css`: a 2px inset ring in the primary colour. Text fields draw their own ring.

## Colour and theming

Themes are Paper (default), Ocean, Forest, Retro and Carbon. Each is a complete light and dark palette.

Palettes are defined only in `src/assets/main.css` through five surface tokens:

| Token | Role | Maps to |
| --- | --- | --- |
| `--surface-canvas` | Chat and content background | `--ui-bg`, `--ui-text-inverted`, borders |
| `--surface-sidebar` | Sidebar, code block background | `--ui-bg-muted`, `--shiki-background` |
| `--surface-raised` | Raised and hovered fills | `--ui-bg-elevated`, `--ui-bg-accented` |
| `--surface-ink` | Text | `--ui-text*`, `--ui-bg-inverted`, muted and dimmed mixes |
| `--surface-accent` | The one accent | `--ui-primary`, selection, code keywords |

Borders and text levels are derived from the palette. Use `text-highlighted` for headings and active labels, `text-default` for reading, `text-toned` for supporting text, `text-muted` for secondary information and `text-dimmed` for tertiary metadata. Use `text-primary` for accent labels, `text-inverted` on solid fills. Keep `text-warning`, `text-error`, `text-success` and `text-info` for status, not decoration. Check these on plain and tinted surfaces in both modes.

### Interaction tokens

- Use weight and spacing before colour: 20–24px medium or semibold document titles, 16px semibold section headings, 14px semibold subheadings, 14px regular navigation and 15–16px reading text. Metadata and technical annotations use 12–13px regular or medium type. Reserve light display type (30–36px) for greetings.
- Mark the current row with `bg-selected text-highlighted` and a heavier label. For other rows use `hover:bg-hover` (includes a pressed state). Keyboard focus gets a 2px inset outline, contrasting with solid fills. Selection persists when focus moves.
- Keep a single line for navigation labels (`truncate-label` on the shrinking span, `min-w-0` on the row). Preserve the full label for inspection. Let prose and errors wrap; scroll wide tables, code and equations locally.
- Use `compact-action` for small icon buttons (28px minimum, 36px with a coarse pointer). Use 32px for ordinary actions, 34–36px for navigation rows and 36–40px for form fields and toolbars. Separate groups by 16–20px and larger sections by 24–32px.
- In anchored panels, limit the list to the space available on the chosen side of the trigger. Keep search and recovery actions reachable; only the results should scroll. Put failures with their recovery action in the affected view, not just in a toast.

Rules:

- Components consume semantic tokens only: `bg-default`, `bg-muted`, `bg-elevated`, `text-default`, `text-muted`, `text-dimmed`, `text-primary`, `border-default`, `ring-default`. Never literal colours, never palette values copied into TypeScript or startup code.
- Startup restores only the `data-theme` and light/dark selectors. CSS owns every colour.
- Large backgrounds are low in saturation. Surface contrast is gentle. One restrained accent.

### Adding a theme

1. In `src/assets/main.css`, add `:root[data-theme="name"], [data-theme="name"]` (light) and `:root.dark[data-theme="name"], .dark [data-theme="name"]` (dark) blocks that set all five `--surface-*` tokens. Both modes are required.
2. If the theme should shift the Tailwind `warm` and `ochre` scales, remap them in a `:root[data-theme="name"]` block like Ocean and Forest do.
3. Add `{ value, label, description }` to `themes` in `src/composables/useAppearance.ts`. The description is a short phrase naming the two colours, for example "Sea mist & weathered blue".
4. Edit no other file for colour.
5. Check, in light and dark: the chat canvas, sidebar, prompt (acrylic over the canvas and its fade), overlays (menus, modals, toasts), code blocks (syntax colours stay legible on `--surface-sidebar`), active and hovered tabs, text selection and the focus ring.

## Motion

Calm and short. Shared easing: `--ease-soft: cubic-bezier(0.22, 1, 0.36, 1)`.

| What | Duration | Notes |
| --- | --- | --- |
| Hover tints, colour changes, fades | 120-200ms | `--ease-soft` |
| Tab grow in / shrink out | ~250ms | Width and opacity |
| Tab reorder | ~250ms | Slide by drag |
| Page cross-fade between tabs | ~180ms | Opacity only, keyed by tab |
| Prompt dock glide (empty chat to chat) | 420ms | Centre to bottom, independent of navigation |
| `pippo-rise` | short | Fade in with a 3px rise; for content that appears |
| `pippo-pulse` | looping | Streaming dot on tabs and sidebar rows |
| `pippo-breathe` | slow loop | Subtle scale and opacity on the empty-state mark |

All animation and transitions are disabled under `prefers-reduced-motion: reduce`. New motion must be added to that block.

## Copy and voice

- Plain, warm, brief. Say what the control does or what happened.
- Buttons are verbs: "Connect a provider", "New chat". No exclamation marks.
- The greeting follows the time of day and is the only friendly sentence on the screen.
- Empty states say nothing they do not need to. If the prompt is obvious, add no instruction.
- Errors state what failed and what to do next, without apology or jargon.
- Keep failures beside the affected work with a way to recover. Use transient feedback for successful actions and background notifications, never as the only way to recover unsaved text.
- Visual choices (themes, modes) get a real preview and a short phrase, not a paragraph.

## Don't

- Don't add a dashboard, stat tiles or a pinned home tab.
- Don't add suggestion chips, example prompts, "Welcome to Pippo" headings or feature promotion.
- Don't add subtitles under controls whose purpose is obvious.
- Don't nest cards, or add rings and dividers between tabs.
- Don't write literal colours in components, previews, syntax highlighting or startup code.
- Don't use the display face outside the greeting and the sidebar wordmark.
- Don't add a second accent, heavy shadows or radii outside the Nuxt UI scale.
- Don't animate longer than the table allows, or without a reduced-motion fallback.
