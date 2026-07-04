use std::collections::{HashMap, HashSet};

use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use tauri::Manager;

/// A single Project-code -> full-name mapping entry (ordered for the UI).
#[derive(Serialize, Deserialize, Clone)]
struct Mapping {
    code: String,
    name: String,
}

/// One converted output row (matches the target CSV columns).
#[derive(Serialize, Clone)]
struct OutputRow {
    project: String,
    notes: String,
    person: String,
    date: String,
    hours: String,
}

#[derive(Serialize)]
struct ConversionResult {
    rows: Vec<OutputRow>,
    csv: String,
    /// Project codes found in the file that have no mapping entry.
    unknown_projects: Vec<String>,
    source_name: String,
}

fn seed_mappings() -> Vec<Mapping> {
    vec![Mapping {
        code: "P686".to_string(),
        name: "Promise686 [585]".to_string(),
    }]
}

/// Text value of a cell, trimmed.
fn cell_string(cell: &Data) -> String {
    match cell {
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => fmt_num(*f),
        Data::Bool(b) => b.to_string(),
        Data::DateTimeIso(s) => s.trim().to_string(),
        Data::DurationIso(s) => s.trim().to_string(),
        Data::DateTime(dt) => fmt_num(dt.as_f64()),
        _ => String::new(),
    }
}

/// Excel serial number (1900 date system) of a cell, if numeric/date.
fn cell_serial(cell: &Data) -> Option<f64> {
    match cell {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::DateTime(dt) => Some(dt.as_f64()),
        Data::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// Format a float without a trailing ".0" for whole numbers.
fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        // Trim to a reasonable precision and drop trailing zeros.
        let s = format!("{:.4}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Convert an Excel serial date (1900 system) to `YYYY-MM-DD`.
fn serial_to_date(serial: f64) -> Option<String> {
    // Excel's day 0 is 1899-12-30 (accounts for the 1900 leap-year bug for
    // any date past 1900-03-01, which all real timesheet dates are).
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let date = epoch + Duration::days(serial.trunc() as i64);
    Some(date.format("%Y-%m-%d").to_string())
}

/// Find the column index whose header matches `target` (case-insensitive, trimmed).
fn find_col(headers: &[String], target: &str) -> Option<usize> {
    let t = target.trim().to_lowercase();
    headers.iter().position(|h| h.trim().to_lowercase() == t)
}

#[tauri::command]
fn parse_timesheet(path: String, mappings: Vec<Mapping>) -> Result<ConversionResult, String> {
    let source_name = std::path::Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.clone());

    let mut workbook =
        open_workbook_auto(&path).map_err(|e| format!("Could not open file: {e}"))?;
    let range = workbook
        .worksheet_range_at(0)
        .ok_or_else(|| "The workbook has no sheets.".to_string())?
        .map_err(|e| format!("Could not read the sheet: {e}"))?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| "The sheet is empty.".to_string())?;
    let headers: Vec<String> = header_row.iter().map(cell_string).collect();

    // Locate the columns we care about (Clockify Detailed export layout).
    let col_project = find_col(&headers, "Project");
    let col_desc = find_col(&headers, "Description");
    let col_user = find_col(&headers, "User");
    let col_date = find_col(&headers, "Start Date");
    let col_hours =
        find_col(&headers, "Duration (decimal)").or_else(|| find_col(&headers, "Duration (h)"));

    let mut missing = Vec::new();
    if col_project.is_none() {
        missing.push("Project");
    }
    if col_desc.is_none() {
        missing.push("Description");
    }
    if col_user.is_none() {
        missing.push("User");
    }
    if col_date.is_none() {
        missing.push("Start Date");
    }
    if col_hours.is_none() {
        missing.push("Duration (decimal)");
    }
    if !missing.is_empty() {
        return Err(format!(
            "This doesn't look like a Clockify detailed export. Missing columns: {}",
            missing.join(", ")
        ));
    }
    let (col_project, col_desc, col_user, col_date, col_hours) = (
        col_project.unwrap(),
        col_desc.unwrap(),
        col_user.unwrap(),
        col_date.unwrap(),
        col_hours.unwrap(),
    );

    // Build a lookup from the ordered mapping list.
    let lookup: HashMap<String, String> = mappings
        .iter()
        .map(|m| (m.code.trim().to_lowercase(), m.name.clone()))
        .collect();

    let get = |row: &[Data], idx: usize| -> Data { row.get(idx).cloned().unwrap_or(Data::Empty) };

    let mut rows = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut unknown_seen: HashSet<String> = HashSet::new();

    for row in rows_iter {
        // Skip fully-empty rows.
        if row.iter().all(|c| matches!(c, Data::Empty)) {
            continue;
        }

        let raw_project = cell_string(&get(row, col_project));
        if raw_project.is_empty() {
            continue;
        }

        let project = match lookup.get(&raw_project.trim().to_lowercase()) {
            Some(name) => name.clone(),
            None => {
                if unknown_seen.insert(raw_project.to_lowercase()) {
                    unknown.push(raw_project.clone());
                }
                raw_project.clone()
            }
        };

        let notes = cell_string(&get(row, col_desc));
        let person = cell_string(&get(row, col_user));

        let date = match cell_serial(&get(row, col_date)) {
            Some(serial) => serial_to_date(serial).unwrap_or_default(),
            None => cell_string(&get(row, col_date)),
        };

        let hours = match cell_serial(&get(row, col_hours)) {
            Some(v) => fmt_num(v),
            None => cell_string(&get(row, col_hours)),
        };

        rows.push(OutputRow {
            project,
            notes,
            person,
            date,
            hours,
        });
    }

    let csv = build_csv(&rows).map_err(|e| format!("Could not build CSV: {e}"))?;

    Ok(ConversionResult {
        rows,
        csv,
        unknown_projects: unknown,
        source_name,
    })
}

/// Serialize the output rows to a CSV string with correct quoting.
fn build_csv(rows: &[OutputRow]) -> Result<String, String> {
    let mut wtr = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(vec![]);
    wtr.write_record(["Project", "Notes", "Person", "Date", "Hours"])
        .map_err(|e| e.to_string())?;
    for r in rows {
        wtr.write_record([&r.project, &r.notes, &r.person, &r.date, &r.hours])
            .map_err(|e| e.to_string())?;
    }
    let bytes = wtr.into_inner().map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn write_csv(path: String, contents: String) -> Result<(), String> {
    std::fs::write(&path, contents).map_err(|e| format!("Could not save file: {e}"))
}

fn mappings_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("No config dir: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create config dir: {e}"))?;
    Ok(dir.join("mappings.json"))
}

#[tauri::command]
fn load_mappings(app: tauri::AppHandle) -> Result<Vec<Mapping>, String> {
    let path = mappings_path(&app)?;
    if !path.exists() {
        return Ok(seed_mappings());
    }
    let data = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    serde_json::from_str(&data).map_err(|e| format!("Corrupt mappings file: {e}"))
}

#[tauri::command]
fn save_mappings(app: tauri::AppHandle, mappings: Vec<Mapping>) -> Result<(), String> {
    let path = mappings_path(&app)?;
    let json = serde_json::to_string_pretty(&mappings).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_target_csv() {
        let xlsx =
            "/Users/eaclaya/Downloads/Clockify_Time_Report_Detailed_22_06_2026-28_06_2026.xlsx";
        let target = "/Users/eaclaya/Downloads/timesheet_20260604.csv";
        if !std::path::Path::new(xlsx).exists() {
            eprintln!("example file missing; skipping");
            return;
        }
        let result = parse_timesheet(xlsx.to_string(), seed_mappings()).expect("convert");
        let expected = std::fs::read_to_string(target).expect("read target");
        assert_eq!(
            result.csv, expected,
            "\n--- GOT ---\n{}\n--- EXPECTED ---\n{}",
            result.csv, expected
        );
        assert!(result.unknown_projects.is_empty());
    }

    #[test]
    fn serial_dates() {
        assert_eq!(serial_to_date(46199.0).unwrap(), "2026-06-26");
        assert_eq!(serial_to_date(46195.0).unwrap(), "2026-06-22");
    }

    #[test]
    fn number_formatting() {
        assert_eq!(fmt_num(9.0), "9");
        assert_eq!(fmt_num(8.5), "8.5");
        assert_eq!(fmt_num(7.25), "7.25");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            parse_timesheet,
            write_csv,
            load_mappings,
            save_mappings
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
