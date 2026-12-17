# PocketCAD (a SolidCraft fork): read this first

PocketCAD is SolidCraft with a tablet-first, calmer interface, shipped as an Android app. The Rust
engine, sketches, parametric history, import/export and MCP are SolidCraft's, unchanged: **do not
rewrite the engine, do not build demos, keep LICENSE-*, NOTICE, ATTRIBUTION.md,
THIRD-PARTY-LICENSES.txt and LICENSE-BRAND.** Base: upstream `tangency-labs/solidcraft` commit
`eebb152d0a` (snapshot, no history). The SolidCraft name, logo, app icon and icon SVG masters are
under LICENSE-BRAND: read it before any rebranding of user-visible names or icons.

### Owner's rules (from the product owner)
- Builds run on GitHub Actions (`.github/workflows/pocketcad.yml`), never heavy compiles on the
  owner's PC. Small local checks are fine.
- No paid services without approval; no secret keys in the app; the AI gets no general file
  system or shell access on the device.
- Never report a test as passed unless it ran; never claim agents or tools ran that did not. Say
  separately what was tested on a tablet (or tablet emulator) and what only on a computer.
- No buttons for tools that do not work yet.
- Look: white/grey/graphite with a soft blue accent, subtle glass only on floating toolbars and
  panels (light transparency, gentle blur, clean edges), no glow, no full-screen transparency; the
  model gets most of the screen; text and drawing lines stay crisp.

### What PocketCAD changed (keep this list current)
| Change | Where |
|---|---|
| Android has a straight-stem adaptive P with a monochrome variant. Open with and Share accept a single read-granted model URI into a separate working file. The app defers opening during another edit. Saved files can reopen single-file models. | `android-native/app/src/main/`, `apps/pocketcad-android/src/lib.rs`, `crates/ui-egui/src/lib.rs` |
| The Android Edit model tab follows the active body and its current geometry. Imported solids use existing direct tools. Meshes can be moved, scaled, reduced or converted. No change is applied until confirmed. Restoring a saved design with import history restores the tab. | `crates/ui-egui/src/import_edit.rs`, `crates/ui-egui/src/import_edit/`, `crates/ui-kit/src/import_edit.rs`, `assets/locales/pending/pocketcad-edit-model.json` |
| Android's 3D format chooser includes direct STL, 3MF, OBJ, GLB, STEP, IGES, 3DM, USD, USDA, USDC and USDZ. Exact CAD choices indicate excluded meshes. The file worker exports a snapshot and reuses the verified copy flow. Emulator checks include received models, dimensions, commands and round trips. | `crates/ui-egui/src/{home,toolbar,file_load}.rs`, `android-native/tests/tablet_smoke.py`, `.github/workflows/pocketcad-native.yml` |
| Android Home distinguishes a saved file from an imported copy, marks changes still in the editor and handles Android Back. Copy saved version shows the last write time and a separate notice from a new Save. | `crates/ui-egui/src/{home,lib,save_job,toolbar}.rs`, `crates/ui-kit/src/{start_page,file_view}.rs`, `apps/pocketcad-android/src/lib.rs`, `android-native/app/src/main/` |
| Android selects a single rendering backend before a native window can be acquired. A Vulkan loader with no adapter falls back to GLES without both claiming the same window. | `vendor/egui/crates/egui-wgpu/src/setup.rs`, `apps/pocketcad-android/src/lib.rs` |
| In portrait Android views, Fit adds up to 24 points of horizontal clearance for edge gestures while keeping the framing centre and manual zoom. | `crates/ui-egui/src/viewport_layout.rs` |
| A manual Android Save, Save As or Save All with a previewable tool asks whether to return to editing or save just the confirmed model. Enter goes back to editing. Save All checks other tabs too. A pending request is tied to its design, separate from closing or recovery. | `crates/ui-egui/src/{toolbar,lib,documents}.rs`, `assets/locales/pending/pocketcad-saved-files.json` |
| Android File puts Open and Saved files next to New Design. Copy saved version uses the active project or the current drawing file. Additional creation commands follow Export. Successful design packages offer the same copy destinations. | `crates/ui-egui/src/{toolbar,home,save_job,dialogs_package}.rs`, `crates/ui-kit/src/menu.rs` |
| Android Saved files groups the last backup by full path. Copy previous version restores the original extension under a distinct name, without opening or replacing either file. Verified copies run independently of the list and can continue after the dialog closes. | `android-native/app/src/main/`, `android-native/tests/{DesignFilesTest.java,tablet_smoke.py}` |
| Android passes the measured duration of a completed touch to the app. A late frame may keep a short finger tap that would otherwise time out. Drag distance, cancellation and a long press still win. | `vendor/winit/src/{event,platform_impl/android/mod}.rs`, `apps/pocketcad-android/src/{touch,lib}.rs` |
| Folded Home navigation places Saved files beside Recent. Recent projects offer Copy saved version, and Android's Saved files list can filter by name or extension. The save receipt can open Downloads and shows the actual copy name. | `crates/ui-kit/src/start_page.rs`, `crates/ui-egui/src/home.rs`, `android-native/app/src/main/` |
| The touch Display menu offers a per-view cube toggle and seven named views. Shared popup rows and secondary targets use a 44 pt minimum. | `crates/ui-egui/src/navigation_bar_view.rs`, `crates/ui-kit/src/{menu,menu_popup}.rs`, `assets/locales/pending/pocketcad-cube.json` |
| Touch command search leaves room for the keyboard, offers clear and close, and uses 48 pt rows. Android Back routes to Escape for a foreground menu, command search or modal. | `crates/ui-kit/src/search.rs`, `crates/ui-egui/src/shortcut_box.rs`, `apps/pocketcad-android/src/{lib,touch}.rs` |
| A fitted model follows an Android window resize. Changes to keyboard insets, manual zoom, pan, another tab and separate drawing views do not reset the camera. | `crates/ui-egui/src/{lib,viewport}.rs` |
| Android reports the active graphics backend. The single-sample OpenGL fallback uses a fainter ground grid outside sketches and draws offscreen pictures on the CPU to keep thumbnail workers off the window context. | `apps/pocketcad-android/src/lib.rs`, `crates/ui-egui/src/viewport.rs` |
| The Android app uses its private files directory for anonymous writer scratch files, including Rhino archives. | `apps/pocketcad-android/{Cargo.toml,src/lib.rs}`, `Cargo.lock` |
| When a PocketCAD OBJ export includes a material library, its verified device copy can be an OBJ and MTL in one ZIP or standalone OBJ geometry. | `android-native/app/src/main/`, `android-native/tests/DesignFilesTest.java` |
| The Edit model ribbon measures the selected body along the world axes in the background. Its size uses the project unit and is also available in the body menu on narrow screens. | `crates/ui-egui/src/import_edit.rs`, `crates/ui-kit/src/import_edit.rs` |
| A locked viewport pick cannot silently redirect editing to the previous body. The imported document checks the actual selected mesh, component and locks again when the dialog builds the command. | `crates/ui-egui/src/{dialogs,import_edit,apply_off_thread_tests}.rs` |
| Touch recovery cards keep Restore and Discard separate. A single discard asks about that exact autosave, with Cancel selected. Touch confirmations wrap their titles and stack their actions when needed. | `crates/ui-egui/src/{home,lib,recovery_ui}.rs`, `crates/ui-kit/src/{actions,confirm,file_view}.rs` |
| The native workflow builds a universal APK and an ARM64 download together, verifies the package version, signing certificate and ELF hashes, and exercises the standard tablet preview on disposable Android 10 and 15 emulators. | `.github/workflows/pocketcad-native.yml`, `android-native/app/build.gradle`, `android-native/tests/{check_apks,tablet_smoke}.py` |
| Touch ribbon with a fold control, label toggle, all-tabs menu and adaptive command search. Android fits the editor inside native content bounds. Home balances sample rows, skips empty navigation groups, keeps Back visible on narrow screens and gives recent designs a touch menu and a larger search field. | `apps/pocketcad-android/src/{lib,touch}.rs`, `vendor/winit/src/platform_impl/android/mod.rs`, `android-native/app/src/main/res/values/styles.xml`, `crates/ui-egui/src/{home,toolbar}.rs`, `crates/ui-kit/src/{app_bar,ribbon,start_page,file_view,fields}.rs` |
| Compact tablet view cube. The same 120–132 pt reservation positions the navigator and keeps touches separate from the model. Face names fit the projection and arrows follow camera roll even slightly off axis. A tap has to start and end on the same target. Narrow bars keep Undo ahead of Redo, link the logo to Home and move the label and fold switches into the tabs menu as space runs out. | `crates/ui-kit/src/{view_compass,app_bar,app_bar_layout,ribbon}.rs`, `crates/ui-egui/src/{viewport,viewport_layout,toolbar}.rs` |
| Android reads its Hebrew and Arabic system fonts when present. Recent designs, document tabs and Back keep Latin extensions together and use display ordering for RTL names without changing search or storage. | `crates/ui-egui/src/fonts.rs`, `crates/ui-kit/src/{file_view,app_bar}.rs` |
| Native Android recovery, background imports, editable Save As names, Saved files and user-directed copies. A successful design save or single-file model or drawing export offers a verified download or Android folder selection. Saved files offers the same destinations. | `apps/pocketcad-android/src/lib.rs`, `android-native/app/src/main/`, `crates/ui-egui/src/{lib,file_picker,file_load,home,recovery_ui,save_job,toolbar}.rs`. The native workflow defaults to standard debug, manual tester_tools enables the Pro test switch. |
| Tablet Home with three primary actions, expandable tools, searchable recent gallery, list mode and active-tab resume | `crates/ui-kit/src/{start_page,file_view}.rs`, `crates/ui-egui/src/home.rs` |
| Tablet sketch guidance, eight tool shortcuts, touch replacement, four-way face menu, depth ruler with precision steps and adaptive number pad | `crates/ui-egui/src/{sketch_palette,dialogs_dense,context_menu,touch_keyboard}.rs`, `crates/ui-kit/src/{fields,number_pad,radial}.rs` |
| PocketCAD theme (light, graphite ink, soft blue `#3f6ea6`, panel opacity 88 %, blur 14 px) | `crates/look/themes/pocketcad.json` (built from `cupertino.json`) |
| Default theme = `pocketcad` | `crates/ui-egui/src/prefs/fields/appearance.rs` |
| Rebrand: the app shows the name PocketCAD and the PocketCAD mark (app bar, window title, start screen, About, messages, web page, Android icon). Texts about SolidCraft's own services (`links.*`, `usage.*`, `prefs.privacy*`, `update.*`, `workshop.*`) keep the SolidCraft name, since they still point there. About credits SolidCraft. Message keys, crate names, file formats and the desktop window are unchanged | `crates/look/src/glyphs.rs` (`brand_mark`), `toolbar.rs`, `view_windows.rs`, `documents.rs`, `starting.rs`, `assets/locales/*.json` values, `apps/solidcraft-web/index.html` + `manifest.webmanifest`, `assets/branding/pocketcad/`, `android/app/src/main/res/` |
| Tablet shell (owner's requests 2026-12-08): one top bar in the tabs-plus-grouped-ribbon shape of desktop CAD. On tablet builds (`prefs::TABLET_DEFAULTS`, mirrored by `ribbon::TOUCH`; desktop and the tests keep SolidCraft's sizes) the whole ribbon shows (not folded), icons only with a caption per group (Sketch, Create, Modify, Arrange, Configure, Construct), 40 pt icon buttons, a 36 pt tab row with tighter tabs so every tab fits ~850 pt without scrolling, and when room runs short the rightmost groups hand buttons to their drop-down first, so Sketch, Extrude, Revolve, Hole, Fillet, Chamfer, Shell and Press Pull stay first-level on Model. Measure is on the Inspect tab (adding an Inspect group to Model needs `workspace.rs` SECTIONS). The earlier separate floating tool bar (`pocket_toolbar.rs`) is removed. Finger drags orbit/pan by default. Donate, Discord and Report a bug are off by default (still under Customize); decision for task G: off. Browser and Android builds use the compact app bar (`HeaderLayout::COMPACT`: command search beside Settings, the version in the Help menu instead of the bar) | `crates/ui-kit/src/ribbon.rs` (`TOUCH`, `ICON_BUTTON_HEIGHT`, `TAB_ROW_HEIGHT`, `tab_width`, `shrink`), `toolbar.rs` (`app_bar`, TOUCH check), `prefs/fields/layout.rs` (`ribbon_labels`, `ribbon_tabs_only`), `prefs/fields/pen.rs` (`touchscreen_navigation`), `prefs/fields/general.rs`, `crates/ui-kit/src/app_bar_items.rs` |
| Selection-aware actions on by default (quick menu opens after picking a face/edge) | `crates/ui-egui/src/prefs/fields/navigation.rs`, test in `quick_menu_tests.rs` |
| Pencil mode on by default: pen taps select/toggle, pen double-tap takes the whole body or sketch, fingers navigate, palm rejection while the pen is down (web app, so also Android). The "turn on Pencil mode" offer no longer appears unless the user turned it off | `crates/ui-egui/src/prefs/fields/pen.rs`; tests in `navigation.rs`, `pen_offer.rs`; CI job `ui-tests` |
| Android app: WebView host serving the browser build offline from `assets/web` (`https://appassets.androidplatform.net`, `?webgl`) | `android/` |
| CI: browser build → APK; headless checks (sketch, extrude, history edit, STEP, MCP) | `.github/workflows/pocketcad.yml`, `pocketcad/ci/` |
| Upstream workflows parked (they need Blacksmith runners and upstream secrets) | `.github/upstream-workflows/` |
| Native Android app (no WebView, owner's request 2026-12-08): NativeActivity loads `libpocketcad_android.so`, eframe + wgpu (Vulkan, else GLES) run the same `SolveApp`. Package `app.pocketcad.native`, installs beside the WebView app. Save/Export write to Android/data/app.pocketcad.native/files/PocketCAD (no file picker yet, task E). No usage statistics compiled in. Built with pinned nightly Rust, `-Zbuild-std=std,panic_abort` and `RUSTFLAGS=-Zhas-thread-local=yes -Ztls-model=global-dynamic`, `--platform 29`, so `minSdk 29` (Android 10): stable std on Android spends one pthread key per `thread_local!`, the app has ~280 and bionic allows 128, so sketching and Extrude aborted in `LazyKey::lazy_init`; the target's default emulated TLS fails to load (`__emutls_get_address`). The soft keyboard opens for dimension fields (seen on the emulator). Not yet known: pen-vs-finger detection under NativeActivity | `apps/pocketcad-android/`, `android-native/`, `.github/workflows/pocketcad-native.yml` (branch `native-android`; separate concurrency group so it never cancels the WebView build) |
| File view (the start screen from File), tablet-first: a light grey rail with soft-blue hover/selection instead of the dark blue column, rows at least 44 pt tall; no Ko-fi/Discord entries; the start tiles lead with New design (mm), Open, Import, then inches, part, assembly, drawing. On Android/iOS (`ctx.os()`, set from the user agent in the WebView) no key hints or Esc badge, and Keyboard shortcuts and Crash reports are left out. Every other File action and About (which credits SolidCraft) stays | `crates/ui-egui/src/home.rs` (`rail`, `start_body`, `touch_device`), `crates/ui-kit/src/file_view.rs` (`TOUCH_ROW`, empty key badge), `crates/look/themes/pocketcad.json` (`file_rail*`), `assets/locales/pending/pocketcad-file-view-touch.json` |
| Calmer panels on tablet builds (browser build/APK and native Android only, `prefs::TABLET_DEFAULTS`; desktop and the tests keep SolidCraft's defaults): the Browser starts folded to its header (tap its arrow to open it); the navigation bar starts with Fit, Look at, Home and the selection, visual style and display menus (fingers orbit, pan and pinch-zoom; Orbit, Pan, Zoom and the other slots stay under the bar's Customize); the selection menu shows its icon only (its text is under Customize); History starts without Play (the History controls' right-click menu or the `history_play_button` preference bring it back). Only first-run defaults: an install with a saved layout or navigation bar keeps it until reset | `crates/ui-egui/src/prefs.rs` (`TABLET_DEFAULTS`, legacy `browser_collapsed`), `navigation_slots.rs` (`HOST`), `prefs/fields/layout.rs` (`history_play_button`) |
| Touch-sized Browser and History on tablet builds (`ribbon::TOUCH`/`prefs::TABLET_DEFAULTS`): Browser and named History rows 44 pt (`TREE_ROW_HEIGHT`); History bar steps take taps over the strip's full height; History's header drops First/Previous/Next/Last, which stay in the History panel's ⋯ menu (the host lists hidden header actions there) | `crates/ui-kit/src/history.rs`, `history_bar.rs`, `crates/ui-egui/src/panel_runtime/app.rs` |
| Mouse plugged into the tablet (first-run tablet defaults only; saved choices and desktop unchanged): navigation starts on the Blender mapping (middle drag orbits, Shift+middle pans, Ctrl+middle zooms, right drag leaves the camera to the right-click menu) instead of Fusion, and the browser build's wheel starts at AlwaysZoom so a mouse wheel (fingers pinch instead) zooms at the cursor. Wheel-at-cursor, right-click menu, hover tooltips/states, row double-clicks and handle drag cursors already run through the shared egui paths; what Android/winit and the WebView deliver from a real mouse still needs a device | `crates/ui-egui/src/prefs/fields/navigation.rs` (`nav`, `browser_scroll_wheel`), tests in `crates/ui-egui/src/navigation.rs` (`tablet_mouse_*`) |

Known limits: panel blur runs only in the native desktop renderer (`docs/blur-behind.md`); in the
browser build and so on Android, panels are translucent without blur.

### Open work, split so agents do not collide (one agent per row; touch only its files)
| # | Task | Files | Done when |
|---|---|---|---|
| A | Tablet layout pass: compact floating toolbar sized for touch and pen (≥ 44 px targets on coarse pointers), panels collapsed by default so the model gets most of the screen. Seen in the original at 884×736 (unfolded Pixel Fold): ribbon labels truncate ("Cham…", "Para…"), the Sheet Metal tab is cut to "She", and the Browser panel takes ~¼ of the width | `crates/ui-egui/src/toolbar.rs`, `ribbon*.rs`, `crates/ui-kit/src/panel*.rs` | screenshots from the APK on a tablet-size screen, before/after |
| B | Group advanced tools without hiding them (ribbon sections/overflow), no tool removed | ribbon/toolbar layout files only | every command still reachable; screenshot |
| C | Projects screen for Android/web: list, open, rename, duplicate, delete-to-trash, version restore (the old PocketCAD had these; check what the browser build already offers first) | `apps/solidcraft-web/`, `crates/ui-egui/src/browser*.rs` | works in the APK, data survives an app restart |
| D | Hebrew/RTL: add `he` to the catalogs and check mirrored layout | `assets/locales/`, `.agents/skills/solidcraft-ui-text/SKILL.md` | screenshot in Hebrew |
| E | Android file flows: STEP/STL export through Save As, import through the file picker, on device | `android/` | exported file opens elsewhere; size and header checked |
| G | Upstream services in the app bar and Privacy page: SolidCraft's usage statistics (asks first, then sends to SolidCraft), Donate, Discord and Report a bug point to SolidCraft. Owner decides: off, or pointed at PocketCAD. Do not ship PocketCAD sending data to SolidCraft's servers | app bar (`crates/ui-egui/src/toolbar.rs`, `app_bar*.rs`), privacy prefs | decision recorded here; screenshot |
| F | MCP from outside the device to the app (free relay, token, permissions, Stop) without shell/file access. State (2026-12-09): the desktop app opens its loopback control channel from Settings > AI > Agents through MCP (off by default; `control_switch` + `apps/solidcraft/src/control_server.rs`). Native Android installs no starter and its manifest (`android-native/`) has no INTERNET permission, so nothing can listen; the browser build cannot listen at all. On both, that section now leads the AI page and says "Not available in this app yet" with no switch or port (`control_switch::IN_THIS_BUILD`). Plan for native Android: (1) add `android.permission.INTERNET` (owner decision: the app is offline today); (2) in `apps/pocketcad-android` install a `control_switch` starter like the desktop's (`Hub` + `Protocol`, bind 127.0.0.1 only, random per-start token); (3) on Android show the token and `adb forward tcp:27878 tcp:27878` in the section, since a PC cannot read the device's token file; the PC runs `solidcraft-cli mcp` with `SOLIDCRAFT_CONTROL_TOKEN`; (4) refuse file-path methods (`file.export`/`doc.open` with paths, `ui.render` paths, plugins) on Android so agents get design commands only; (5) Stop = the switch (closes the listener). LAN/relay only after that works over adb | `crates/mcp/`, `android/`, `android-native/`, `apps/pocketcad-android/`, `crates/ui-egui/src/control_switch.rs`, `agent_chat/settings.rs` (`mcp_section`) | a modeling op sent from a PC lands in the APK |

Before coding a row: read the SolidCraft rules below and the skill for your area.

# SolidCraft: instructions for agents

SolidCraft: clean-room Rust parametric CAD (sketch solver, timeline, B-rep, egui). Hard rules and skill router. Humans: CONTRIBUTING.md.

## Start here
Work: ROADMAP.md, CONTRIBUTING.md ("Where help is wanted most"), `help wanted`, `good first issue`, `needs-triage`. Architecture: `docs/architecture.md`.

## Hard rules (what enforces each)
- Platform integrations need maintainer approval: `.agents/skills/solidcraft-packaging/SKILL.md`.
- Never copy other products' code, icons, text or templates; never drive or take data from commercial CAD. `.agents/skills/solidcraft-ground-rules/SKILL.md`.
- No GPL/LGPL/AGPL code, not even reading it (OpenCASCADE, FreeCAD, SolveSpace, CadQuery, LibreCAD, QCAD): `cargo xtask licences --check`.
- Original/openly licensed assets only, with ATTRIBUTION.md rows; read `assets/AGENTS.md` before icon work: `cargo xtask assets`, `cargo xtask icons`.
- Never crash: no unwrap/expect/panic/unsafe outside tests; errors use `Result`; input is hostile: clippy `-D warnings`, `hostile_params_never_panic`.
- Model decisions (operations, bodies, face/edge picks and names, depths, nearness) use exact geometry; meshes only for display, export, previews, mesh bodies (`xtask/mesh-decisions/` only shrinks): `cargo xtask mesh-decisions`.
- Everything is a command; programmatic calls never open dialogs: `.agents/skills/solidcraft-commands/SKILL.md`.
- Kernel operations (any CAD app needs them) go in `solidcore/`; one feature's math goes in a `crates/feature-*` crate that uses `crates/math` and reaches the kernel only through `kernel-api` (no `solidcore*` dependency): `.agents/skills/solidcraft-layers/SKILL.md`.
- Only `crates/kernel` uses truck; solidcore only via `solidcore-ops`/`-tess`/`-record` (`xtask/solidcore-seam.txt`): `cargo xtask layers`/`app-geometry`, `docs/layers.md`.
- One outer UI container, one camera path (`navigation::handle`), colours from theme tokens: `cargo xtask ui-containers`.
- Rust-only app code with the owner's native Android file-handling exception (2026-12-10,
  expanded 2026-12-15). Java `PocketActivity` and `DesignFiles` in `android-native/app/src/main/java/`
  may handle Android file pickers, incoming model URIs, local copies, Downloads, save locations and verification.
  Java for unrelated features needs the owner's approval first. Builds for wasm: `cargo xtask wasm`,
  `cargo xtask web-offline-test`.
- Name: SolidCraft; old name: `docs/compatibility.md`.
- Sort message catalogs, `mod` lines and languages: `cargo xtask lists`. No generated-file edits (`docs/features.md`, `THIRD-PARTY-LICENSES.txt`).
- One new file per design-format change in `crates/doc/src/format/pending/`: `scripts/test-format-pending.sh`.
- Commands need I/O schemas (soon required; `crates/engine/src/schema/unconverted.txt` only shrinks): `.agents/skills/solidcraft-commands/SKILL.md`.
- New UI strings go in `assets/locales/pending/<slug>.json`, ATTRIBUTION rows in `attribution/pending/<slug>.md`: `cargo xtask lists`.
- UX defaults change only after a maintainer talk (legacy value, tool options, `Changes a default:`); "fixes" check settings: `.agents/skills/solidcraft-repro-first/SKILL.md`.
- Regression tests in existing area files, never per-bug files (#3226).
- Check open PRs, claim by draft (lowest number wins), one topic, English, newcomer-readable title, own screenshots for visible UI/model changes: `.agents/skills/solidcraft-contributing/SKILL.md`.
- Before pushing: `cargo xtask ci`, which runs what your change needs. `cargo xtask skills` checks router and both skill folders.

## Skills: read the one for your task
Dev: `.agents/skills/` (`.claude/skills` symlink; Windows: Developer Mode, `git config core.symlinks true`). MCP: `skills/`.

| Skill | When |
|---|---|
| `.agents/skills/solidcraft-contributing/SKILL.md` | a feature, a fork, a claim, every PR's rules |
| `.agents/skills/solidcraft-file-pr/SKILL.md` | opening a PR |
| `.agents/skills/solidcraft-babysit-pr/SKILL.md` | after a push: CI, review |
| `.agents/skills/solidcraft-full-stop/SKILL.md` | a change end to end |
| `.agents/skills/solidcraft-takeover/SKILL.md` | finishing someone else's PR |
| `.agents/skills/solidcraft-modernize/SKILL.md` | an old PR |
| `.agents/skills/solidcraft-ground-rules/SKILL.md` | licences, assets, the name |
| `.agents/skills/solidcraft-crash-safety/SKILL.md` | non-test Rust, crashes |
| `.agents/skills/solidcraft-commands/SKILL.md` | a command, a crate boundary |
| `.agents/skills/solidcraft-layers/SKILL.md` | SolidCraft or solidcore |
| `.agents/skills/solidcraft-kernel-rules/SKILL.md` | geometry, test expectations |
| `.agents/skills/solidcraft-ui/SKILL.md` | a dialog, panel, camera, icon, colour |
| `.agents/skills/solidcraft-shared-controls/SKILL.md` | selection, keys, tool options |
| `.agents/skills/solidcraft-repro-first/SKILL.md` | behaviour, OS, graphics, updater |
| `skills/solidcraft-sheetmetal/SKILL.md` | sheet metal |
| `.agents/skills/solidcraft-ui-text/SKILL.md` | labels, messages, translations |
| `.agents/skills/solidcraft-file-formats/SKILL.md` | design saving, import, export |
| `.agents/skills/solidcraft-preferences/SKILL.md` | a changed default, a new option |
| `.agents/skills/solidcraft-tests/SKILL.md` | writing or running tests |
| `.agents/skills/solidcraft-performance/SKILL.md` | slow work, the window thread, wasm |
| `.agents/skills/solidcraft-packaging/SKILL.md` | releases, installers, packages |
| `.agents/skills/solidcraft-agent-tools/SKILL.md` | running the app, MCP |
| `skills/solidcraft-modeling/SKILL.md` | building a part over MCP |
| `skills/solidcraft-editing/SKILL.md` | changing an existing design |
| `skills/solidcraft-plugins/SKILL.md` | plugins |
| `skills/solidcraft-reporting/SKILL.md` | a bug report |
| `skills/solidcraft-checking/SKILL.md` | checking, porting, designs in git |
| `skills/solidcraft-mechanisms/SKILL.md` | assemblies, joints, motion |
