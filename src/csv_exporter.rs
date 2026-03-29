use std::{
    fs::{self, File},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use chrono::Local;
use serde_json::Value;

use crate::models::QueryResult;

pub fn save_to_csv(data: &QueryResult, output_dir: &Path) -> Result<String> {
    let filename = format!("result_{}.csv", Local::now().format("%Y%m%d_%H%M%S_%3f"));
    save_to_csv_with_name(data, output_dir, &filename)
}

pub fn save_to_csv_with_name(
    data: &QueryResult,
    output_dir: &Path,
    filename: &str,
) -> Result<String> {
    fs::create_dir_all(output_dir).with_context(|| {
        format!(
            "No se pudo crear el directorio de salida: {}",
            output_dir.display()
        )
    })?;

    let file_path = output_dir.join(filename);
    let file = File::create(&file_path)
        .with_context(|| format!("No se pudo crear archivo CSV: {}", file_path.display()))?;

    let mut writer = csv::Writer::from_writer(file);
    let columns = resolve_columns(data);

    if !columns.is_empty() {
        writer.write_record(columns.iter())?;
        for row in &data.rows {
            let values = columns
                .iter()
                .map(|column| value_to_string(row.get(column)))
                .collect::<Vec<_>>();
            writer.write_record(values)?;
        }
    }

    writer.flush()?;

    Ok(to_abs_path(&file_path))
}

fn resolve_columns(data: &QueryResult) -> Vec<String> {
    if !data.columns.is_empty() {
        return data.columns.clone();
    }
    data.rows
        .first()
        .map(|first| first.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default()
}

fn value_to_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(boolean)) => boolean.to_string(),
        Some(other) => other.to_string(),
    }
}

fn to_abs_path(path: &PathBuf) -> String {
    let raw = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
}
