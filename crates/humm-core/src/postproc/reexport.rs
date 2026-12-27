//! Re-export after editing, ported from
//! `buzz/plugins/reexport_after_editing/plugin.py`.

use std::path::{Path, PathBuf};

use crate::domain::{OutputFormat, Segment, TaskKind};
use crate::export::{TextKey, output_file_path, safe_filename_component, write_format};
use crate::settings::ReexportSettings;

/// Inputs for [`run`], matching the fields Buzz reads from the closed viewer.
pub struct Request<'a> {
    /// Re-export settings.
    pub settings: &'a ReexportSettings,
    /// Current transcript segments.
    pub segments: &'a [Segment],
    /// Source media path, used for the folder and the default file name.
    pub file: Option<&'a Path>,
    /// Folder chosen when the transcript was first exported.
    pub output_folder: Option<&'a Path>,
    /// Display name, when the task has one.
    pub name: Option<&'a str>,
    /// Transcribe or translate.
    pub task: TaskKind,
    /// Language code filled into `{{ language }}`.
    pub language: Option<&'a str>,
    /// Model size filled into `{{ model_size }}`.
    pub model_size: &'a str,
    /// Model type filled into `{{ model_type }}` (Buzz `transcription.model_type`).
    pub model_type: &'a str,
    /// Formats chosen when the transcript was first exported.
    pub formats: &'a [OutputFormat],
}

/// Writes the original export formats after a modified viewer closes.
pub fn run(request: Request<'_>) -> Vec<PathBuf> {
    let Request {
        settings,
        segments,
        file,
        output_folder,
        name,
        task,
        language,
        model_size,
        model_type,
        formats,
    } = request;
    if !settings.enabled || formats.is_empty() || segments.is_empty() {
        return Vec::new();
    }
    let folder = output_folder
        .map(Path::to_path_buf)
        .or_else(|| file.and_then(|path| path.parent().map(Path::to_path_buf)));
    let Some(folder) = folder else {
        log::info!("Re-export skipped: no folder to export to");
        return Vec::new();
    };
    if let Err(err) = std::fs::create_dir_all(&folder) {
        log::error!(
            "Re-export failed, cannot create {}: {err}",
            folder.display()
        );
        return Vec::new();
    }
    let template = settings.file_name.trim();
    let template = if template.is_empty() {
        ReexportSettings::DEFAULT_FILE_NAME
    } else {
        template
    };
    let file_name = output_file_name(name, file, task, language, model_type, model_size, template);
    let mut written = Vec::new();
    for format in formats {
        let path = folder.join(format!("{file_name}.{}", format.as_str()));
        match std::fs::File::create(&path).and_then(|mut out| {
            write_format(
                *format,
                segments,
                TextKey::Text,
                crate::export::DEFAULT_PARAGRAPH_SPLIT,
                &mut out,
            )
        }) {
            Ok(()) => {
                log::info!("Re-exported {}", path.display());
                written.push(path);
            }
            Err(err) => log::error!("Re-export to {} failed: {err}", path.display()),
        }
    }
    written
}

fn output_file_name(
    name: Option<&str>,
    file: Option<&Path>,
    task: TaskKind,
    language: Option<&str>,
    model_type: &str,
    model_size: &str,
    template: &str,
) -> String {
    let mut input_file_name = name
        .map(str::to_string)
        .or_else(|| {
            file.and_then(|path| {
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            })
        })
        .unwrap_or_default();
    if name.is_none()
        && let Some(stripped) = input_file_name.strip_suffix("_speech")
    {
        input_file_name = stripped.to_string();
    }
    let filled = template
        .replace("{{ input_file_name }}", &input_file_name)
        .replace("{{ task }}", task.as_str())
        .replace("{{ language }}", language.unwrap_or(""))
        .replace("{{ model_type }}", model_type)
        .replace("{{ model_size }}", model_size)
        .replace(
            "{{ date_time }}",
            &chrono::Local::now().format("%d-%b-%Y %H-%M-%S").to_string(),
        );
    let _ = output_file_path;
    safe_filename_component(&filled)
}
