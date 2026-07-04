import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";

interface Mapping {
  code: string;
  name: string;
}

interface OutputRow {
  project: string;
  notes: string;
  person: string;
  date: string;
  hours: string;
}

interface ConversionResult {
  rows: OutputRow[];
  csv: string;
  unknown_projects: string[];
  source_name: string;
}

let mappings: Mapping[] = [];
let lastResult: ConversionResult | null = null;

// ---- element helpers ----
const $ = <T extends HTMLElement>(sel: string) => document.querySelector(sel) as T;

function showError(msg: string) {
  const el = $<HTMLParagraphElement>("#error");
  el.textContent = msg;
  el.hidden = false;
}
function clearError() {
  $<HTMLParagraphElement>("#error").hidden = true;
}

// ---- mapping table ----
function renderMappingTable() {
  const body = $<HTMLTableSectionElement>("#mapping-body");
  body.innerHTML = "";
  mappings.forEach((m, i) => {
    const tr = document.createElement("tr");

    const codeTd = document.createElement("td");
    const codeInput = document.createElement("input");
    codeInput.value = m.code;
    codeInput.placeholder = "P686";
    codeInput.addEventListener("input", () => (mappings[i].code = codeInput.value));
    codeTd.appendChild(codeInput);

    const nameTd = document.createElement("td");
    const nameInput = document.createElement("input");
    nameInput.value = m.name;
    nameInput.placeholder = "Promise686 [585]";
    nameInput.addEventListener("input", () => (mappings[i].name = nameInput.value));
    nameTd.appendChild(nameInput);

    const delTd = document.createElement("td");
    const del = document.createElement("button");
    del.className = "btn btn-ghost";
    del.textContent = "✕";
    del.title = "Remove";
    del.addEventListener("click", () => {
      mappings.splice(i, 1);
      renderMappingTable();
    });
    delTd.appendChild(del);

    tr.append(codeTd, nameTd, delTd);
    body.appendChild(tr);
  });
}

async function saveMappings() {
  // Drop fully-empty rows before persisting.
  mappings = mappings.filter((m) => m.code.trim() !== "" || m.name.trim() !== "");
  try {
    await invoke("save_mappings", { mappings });
    const status = $<HTMLSpanElement>("#mapping-status");
    status.textContent = "Saved ✓";
    setTimeout(() => (status.textContent = ""), 2000);
    renderMappingTable();
    // Re-run the conversion so the preview reflects the new mapping.
    if (lastResult) await convert(lastSourcePath);
  } catch (e) {
    showError(String(e));
  }
}

// ---- conversion ----
let lastSourcePath = "";

async function convert(path: string) {
  clearError();
  lastSourcePath = path;
  try {
    const result = await invoke<ConversionResult>("parse_timesheet", { path, mappings });
    lastResult = result;
    renderResult(result);
  } catch (e) {
    lastResult = null;
    $<HTMLElement>("#result").hidden = true;
    $<HTMLElement>("#unknown-box").hidden = true;
    showError(String(e));
  }
}

function renderResult(result: ConversionResult) {
  $<HTMLParagraphElement>("#source-name").textContent = result.source_name;

  // Unknown projects
  const unknownBox = $<HTMLElement>("#unknown-box");
  const unknownList = $<HTMLElement>("#unknown-list");
  unknownList.innerHTML = "";
  if (result.unknown_projects.length > 0) {
    unknownBox.hidden = false;
    result.unknown_projects.forEach((code) => {
      const chip = document.createElement("button");
      chip.className = "chip";
      chip.textContent = `+ Map "${code}"`;
      chip.addEventListener("click", () => {
        if (!mappings.some((m) => m.code.trim().toLowerCase() === code.trim().toLowerCase())) {
          mappings.push({ code, name: "" });
          renderMappingTable();
        }
        // Focus the new/existing row's name field.
        const idx = mappings.findIndex(
          (m) => m.code.trim().toLowerCase() === code.trim().toLowerCase()
        );
        const input = document.querySelectorAll<HTMLInputElement>("#mapping-body tr")[idx]
          ?.querySelectorAll("input")[1];
        input?.focus();
        input?.scrollIntoView({ behavior: "smooth", block: "center" });
      });
      unknownList.appendChild(chip);
    });
  } else {
    unknownBox.hidden = true;
  }

  // Preview table
  const tbody = $<HTMLTableSectionElement>("#preview-table tbody");
  tbody.innerHTML = "";
  for (const r of result.rows) {
    const tr = document.createElement("tr");
    for (const v of [r.project, r.notes, r.person, r.date, r.hours]) {
      const td = document.createElement("td");
      td.textContent = v;
      tr.appendChild(td);
    }
    tbody.appendChild(tr);
  }
  $<HTMLSpanElement>("#row-count").textContent =
    `${result.rows.length} row${result.rows.length === 1 ? "" : "s"}`;
  $<HTMLElement>("#result").hidden = result.rows.length === 0;
}

// Suggest timesheet_YYYYMMDD.csv from the most recent date in the data.
function suggestedName(): string {
  const dates = (lastResult?.rows ?? []).map((r) => r.date).filter(Boolean).sort();
  const latest = dates[dates.length - 1];
  if (latest) return `timesheet_${latest.replace(/-/g, "")}.csv`;
  return "timesheet.csv";
}

async function exportCsv() {
  if (!lastResult) return;
  try {
    const path = await saveDialog({
      defaultPath: suggestedName(),
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (!path) return;
    await invoke("write_csv", { path, contents: lastResult.csv });
    const status = $<HTMLSpanElement>("#mapping-status");
    // reuse nothing; brief inline confirmation on the export button
    const btn = $<HTMLButtonElement>("#export-btn");
    const orig = btn.textContent;
    btn.textContent = "Saved ✓";
    setTimeout(() => (btn.textContent = orig), 2000);
    void status;
  } catch (e) {
    showError(String(e));
  }
}

async function browse() {
  const selected = await openDialog({
    multiple: false,
    filters: [{ name: "Excel", extensions: ["xlsx", "xls", "xlsm"] }],
  });
  if (typeof selected === "string") await convert(selected);
}

// ---- wiring ----
window.addEventListener("DOMContentLoaded", async () => {
  try {
    mappings = await invoke<Mapping[]>("load_mappings");
  } catch (e) {
    mappings = [];
    showError(String(e));
  }
  renderMappingTable();

  $<HTMLButtonElement>("#browse-btn").addEventListener("click", browse);
  $<HTMLButtonElement>("#export-btn").addEventListener("click", exportCsv);
  $<HTMLButtonElement>("#add-mapping-btn").addEventListener("click", () => {
    mappings.push({ code: "", name: "" });
    renderMappingTable();
  });
  $<HTMLButtonElement>("#save-mapping-btn").addEventListener("click", saveMappings);

  // Native OS file drag & drop.
  const dropzone = $<HTMLElement>("#dropzone");
  await getCurrentWebview().onDragDropEvent((event) => {
    const p = event.payload;
    if (p.type === "over" || p.type === "enter") {
      dropzone.classList.add("dragover");
    } else if (p.type === "leave") {
      dropzone.classList.remove("dragover");
    } else if (p.type === "drop") {
      dropzone.classList.remove("dragover");
      const file = p.paths.find((f) => /\.(xlsx|xls|xlsm)$/i.test(f));
      if (file) {
        void convert(file);
      } else {
        showError("Please drop an .xlsx file.");
      }
    }
  });
});
