# Timesheet Converter

A small macOS desktop app (Tauri + Rust) that takes a **Clockify "Detailed" `.xlsx`**
export, transforms it, and exports a clean timesheet `.csv`.

## What it does

Drop an `.xlsx` and it produces a CSV with these columns:

| Output column | Source column          | Transform                                  |
| ------------- | ---------------------- | ------------------------------------------ |
| `Project`     | `Project`              | looked up in the **project mapping** table |
| `Notes`       | `Description`          | copied                                      |
| `Person`      | `User`                 | copied                                      |
| `Date`        | `Start Date`           | Excel serial → `YYYY-MM-DD`                |
| `Hours`       | `Duration (decimal)`   | number, no trailing `.0`                    |

The output CSV is CRLF-terminated with standard quoting.

### Project mapping

Codes like `P686` don't map to full names algorithmically, so the app keeps an
**editable mapping table** (Code → Full name), seeded with `P686 → Promise686 [585]`.
It's persisted to the app config dir
(`~/Library/Application Support/com.sptimesheet.converter/mappings.json`).

Any project code found in the file with no mapping is passed through unchanged and
flagged in an "Unmapped project codes" box, with a one-click button to add it.

## Run it

```bash
npm install
npm run tauri dev      # launch the app in development
```

## Build a distributable app

```bash
npm run tauri build    # produces .app + .dmg under src-tauri/target/release/bundle
```

## Verify the conversion logic

```bash
cd src-tauri && cargo test
```

`tests::matches_target_csv` converts the sample Clockify export and asserts the result
is byte-identical to the reference `timesheet_20260604.csv`. It self-skips if the sample
files aren't present in `~/Downloads`.

## Structure

- `src-tauri/src/lib.rs` — xlsx parsing (`calamine`), transform, CSV generation (`csv`),
  mapping persistence. Exposed as Tauri commands: `parse_timesheet`, `write_csv`,
  `load_mappings`, `save_mappings`.
- `src/main.ts` — drag-and-drop, mapping editor, preview, export.
- `index.html` / `src/styles.css` — UI.
# timesheet-converter
