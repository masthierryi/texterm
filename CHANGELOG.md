# Changelog

## Unreleased

### Added

- **Go to anything (`Ctrl+P`).** One search for files, commands, sections and labels of the whole project, with or without accents. `>` keeps commands, `#` sections, `@` labels.
- Vim: `x X s S A I D C r J ~ n N ^ % { } .` and counts before `G`.
- The PDF viewer reloads a PDF rebuilt by another program.

### Changed

- 56 options are gone: folding categories, preview alignment, Draft Run contents, PDF page colors, and details of windows, icons and autosave. Each now follows one rule. Old keys are ignored and leave `config.toml` on the next save.
- Recolored PDF pages always use the theme. Interface colors come from `themes.toml`.
- With autosave on, files are also saved when the window loses focus.
- The AI key moved from `config.toml` to its own file in the local data folder.
- One SyncTeX engine. The experimental second one was removed.
- The code is split into five crates. See `AGENTS.md`.

### Fixed

- Saving no longer overwrites changes made by another program without asking.
- Saving keeps symbolic links and file permissions on Linux and macOS.
- `%` inside `\url` no longer raises false errors.
- Long AI answers are not cut at 90 seconds.
- Outside a project, a file is never compiled through an unrelated document of a folder above.
- Deleting a folder closes the tabs of its files.
- Highlighted rows are readable, and the Fast Mode switch no longer overlaps its icon.

### Faster

- Fonts are scanned while the window opens. Pictures are decoded in the background.
- Typing no longer reads unchanged project files again.
- Release binaries use the `dist` profile, about a third smaller.
