# Reader and note performance

Compare the same release build, non-private PDF, zoom, scale, viewport and power profile. Record the OS, webview version (Linux: `pkg-config --modversion webkit2gtk-4.1`), graphics driver, Wayland/X11, hardware acceleration, page count and whether the PDF has scanned images. A Chromium trace is not a substitute for a WebKitGTK trace.

1. Time import separately from opening the managed PDF. Compare first open, return from a note, and return from another tab. Count viewer initializations and record process memory after closing books.
2. Scroll a fixed page range and zoom in and out. Record frame intervals, stalls over 50 ms, peak memory, tile activity and worker startup. Compare BMP, default PNG and WebP one at a time; inspect clarity at high zoom before changing defaults.
3. Open an existing long note, then compare note generation with split view off/on. Separate provider latency from incoming events, visible updates, Markdown parse, syntax and math layout. Use a deterministic stream fixture for comparisons. Verify partial output and final text after stop/error.
4. Type into a long Markdown note and a short rich note. Record input-to-paint and storage write frequency. Switch notes, reload, save and discard to check draft behavior.
5. In a full build, change PDF theme, page numbers and paper size repeatedly. Distinguish repaint from repagination. The last requested layout must win; closing the dialog drops pending work. Compare the same note exported on each platform.

Use a short warm-up, then report median and slow frames separately. Keep private text, paths and credentials out of traces. A single offscreen run cannot establish how a desktop compositor performs.
