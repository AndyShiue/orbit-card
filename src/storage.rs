use crate::{model::Progress, render};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const MAX_JSON_SIZE: u64 = 256 * 1024;

pub fn read(path: &Path) -> Result<Progress, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_JSON_SIZE + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Could not read the file. {e}"))?;
    if bytes.len() as u64 > MAX_JSON_SIZE {
        return Err("Please select an Orbit Card JSON file up to 256 KiB.".into());
    }
    let data: Progress =
        serde_json::from_slice(&bytes).map_err(|e| format!("Invalid Orbit Card file. {e}"))?;
    data.validate()?;
    Ok(data)
}

// Replace files only after the complete new data has been written successfully.
fn save(path: &Path, bytes: &[u8], extension: &str) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err(format!("Choose a filename ending in .{extension}."));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn export_png(path: &Path, data: &Progress) -> Result<(), String> {
    let image = render::card(data, render::OUTPUT)?;
    save(path, &image.png, "png")
}

pub fn save_data(path: &Path, data: &Progress) -> Result<(), String> {
    data.validate()?;
    save(
        path,
        &serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?,
        "json",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_files_are_rejected_without_rewriting_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("invalid.json");
        for input in [
            r#"{"level":"1","metabits":"","knowledge":"","extra":true}"#,
            r#"{"level":"1","metabits":"","knowledge":"","upgrades":[{"name":"Idea Boost","value":"5"}]}"#,
            r#"{"level":"1","metabits":"","knowledge":"","modules":["Unknown"]}"#,
            r#"{"level":"1","metabits":"","knowledge":"","logits":["Amoeba"]}"#,
        ] {
            fs::write(&path, input).unwrap();
            assert!(read(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), input);
        }
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_JSON_SIZE + 1)
            .unwrap();
        assert!(read(&path).unwrap_err().contains("256 KiB"));
    }

    #[test]
    fn valid_files_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("備份.JSON");
        let mut data = Progress::default();
        save_data(&path, &data).unwrap();
        data.level = "44".into();
        save_data(&path, &data).unwrap();
        assert_eq!(read(&path).unwrap(), data);
        data.level = "bad".into();
        assert!(save_data(&path, &data).is_err());
        assert!(save(&path, b"abc", "png").is_err());
        assert_eq!(read(&path).unwrap().level, "44");
    }
}
