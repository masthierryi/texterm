# Editor mutation audit

## Contract

The live Rope is private to `src/editor/buffer.rs`. Readers use `DocumentBuffer::rope()` and get only `&Rope`. New documents start at revision zero. Every change to a live document goes through `apply_edit(range, replacement, origin)`. Ranges are half-open Unicode scalar offsets in the pre-edit rope. Whole snapshots use the full range and share the Rope root to retain cheap undo and exact file bytes.

The optional `on_mutation` callback receives the origin, new revision, pre-edit **LF scalar range** and **LF replacement**. `sync::contract::normalize_source_lf` and `OffsetMap` translate the original range before mutation. Fragment conversion preserves embedded U+FEFF. The leading BOM is outside source coordinates. A caret inside CRLF snaps left and a deletion touching either half consumes the pair. No offset map is built for an unobserved buffer. A single undo group can emit multiple edits in order. Debug checks cover scalar boundaries, length and revision advancement.

The file's first newline selects `LineEnding::Lf` or `Crlf`, defaulting to LF. The preference survives deletion of all line breaks and is included in recovery data. Local replacements render in that convention before entering the rope. Save, Save As and staged autosave stream the original-format rope. Untouched mixed endings and full disk snapshots keep their bytes. A disk reload adopts the incoming convention if present.

## Path inventory

| Entry point | Origin | Status and resolution |
| --- | --- | --- |
| Standard typing, Vim INSERT, paired delimiters, open line, Enter and auto-dedent | LocalUser | Routed through `type_text`, `insert_edit`, `enter_line`, `replace` or joined `edit`. Moving over a closer alone changes no text. |
| Standard overwrite and Vim REPLACE | LocalUser | `replace_text` computes a scalar range and calls `replace`. |
| Paste, IME commit, cut, backspace, Delete, empty pairs | LocalUser | `insert_input` calls `insert` or `replace`. Copy is read-only. |
| Vim NORMAL operators, motions with delete/change, text objects, line deletes, register p/P | LocalUser | `apply_operator` and `execute_character` call `replace`. Yanks only populate registers. |
| Vim VISUAL delete/change, line selection, visual Tab and snippet stash | LocalUser | Selection removal uses `replace`. Indentation and comments use the prefix path. |
| Vim COMMAND and search | None | Command text is separate. Submission navigates or dispatches actions. No Ex substitution handler exists. |
| Vim dot repeat | None | No dot binding exists in this keymap. A test checks that dot after a delete emits no mutation. Key repeats on bound actions use the original handlers. |
| Tab, Shift+Tab, Vim indentation, comment toggle, smart reindent | LocalUser | Fixed direct remove/insert loops. `edit_prefix` joins reverse-order edits under one checkpoint and remaps both selection ends. |
| Move lines, formatting and wrappers, autocomplete | LocalUser | `move_lines`, `keymap::format` and `Completion::accept` call `replace` or smart reindent. |
| Find and replace, replace all | LocalUser | The find panel calls `replace` on the selection or full text. |
| Manual and automatic UltiSnips, visual and nested expansion, fractions | LocalUser | `snippets::engine` renders with the file newline and calls `replace`. Tabstop navigation is selection-only. |
| Snippet mirrors, image paste, figure path and label updates | LocalUser | Figure insertion uses `replace`. Mirrors and path corrections use joined `edit`. |
| Figure cancel and rejected filename edit | Rollback | Fixed whole-buffer assignments in `Figure::cancel` and `figure_event`. Rollback restores the original snapshot and undo state while retaining the live observer and revision. |
| Copilot accept | LocalUser | A current suggestion calls `replace`. Stale suggestions are discarded. |
| AI fenced-code insert and selection replace | LocalUser | `integrations/ai.rs` supplies responses. The buttons dispatch `ui::ai_panel::Edit::apply` through `app.rs` to `replace`. |
| Undo and redo, including Vim u and Ctrl+R | Undo, Redo | Fixed direct rope assignment in `restore`. The full snapshot goes through the primitive without another checkpoint. |
| Watched recipe, theme and keybinding buffers | ExternalReload | Fixed whole-buffer reconstruction in `app.rs`. Parsed updates use `reload_external` on clean buffers only. |
| Project notify events for open .tex files | ExternalReload | The watcher previously rescanned the tree only. Debounced changed paths now reload matching clean tabs, preserve the clamped caret and reset stale editing state. Dirty, unchanged and missing files are skipped. |
| Version History single-file and full restore | Restore | `History::restore` backs up disk and unsaved edits and persists each blob. Its `ui::history_modal` callback now calls `restore_history` for open files instead of replacing the buffer. Closed files have no editor mutation. |
| Git snapshot review | Restore | `restore_snapshot` replaces the full range, keeps undo and requires explicit save for changed content. |
| Session recovery including untitled and empty edits | Recovery | Fixed direct rope assignment in `Recovery::resolve`. `recover` applies the snapshot over the disk baseline and retains dirty review state. Older entries can omit the EOL preference. |
| Folding, HeightMap, highlights and preview projections | None | Read-only consumers of text. Ordinary edits update fold caches and relocate collapsed lines. Snapshot restore reinstates folds or clears stale state. |
| Open, close, project switch, delete file, tab reorder | None | Create, retire or move document identities. No in-place edit to an existing document. |
| Snippet store reload, config preferences, diagnostics and PDF reload | None | Refresh definitions, settings, analysis or viewer state only. |

This is an editor transaction hook. There is no network transport or inbound remote edit dispatcher in these paths. No live mutation above needs a collaborative-mode exclusion.

## Regression coverage

Buffer tests replay canonical edits against independent LF text, exercise snapshot origins, verify prefix ordering and compare CRLF disk bytes after deleting and reinserting every line. Keymap tests cover modal input, paste, IME, cut and deletion. Snippet, figure, completion, Copilot, AI button and timeline tests inspect emitted edits. Project tests inject watcher messages and app tests reload actual temporary files. Recovery tests reopen serialized sessions with an empty CRLF document.
