use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

/// Packs the files of the session folder `session` into a ZIP at `destination`. The folder is
/// left as it is: the session exported is the one NoteCraft is still writing to, so it stays
/// until Clear telemetry deletes it (issue #861).
pub fn export(session: &Path, destination: &Path) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(File::create(destination)?);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for entry in fs::read_dir(session)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut contents = Vec::new();
        File::open(entry.path())?.read_to_end(&mut contents)?;
        zip.start_file(name, options).map_err(io::Error::other)?;
        zip.write_all(&contents)?;
    }
    zip.finish().map_err(io::Error::other)?;
    let mut signature = [0_u8; 2];
    File::open(destination)?.read_exact(&mut signature)?;
    if signature != [0x50, 0x4b] {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid ZIP export"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_packs_the_session_files_and_keeps_the_session_folder() {
        let dir = tempfile::tempdir().unwrap();
        let session = dir.path().join("session-1");
        fs::create_dir(&session).unwrap();
        fs::write(session.join("manifest.json"), b"{}").unwrap();
        fs::write(session.join("events.jsonl"), b"{\"event\":1}\n").unwrap();
        let destination = dir.path().join("out.zip");
        export(&session, &destination).unwrap();

        let mut zip = zip::ZipArchive::new(File::open(&destination).unwrap()).unwrap();
        let mut names: Vec<String> = Vec::new();
        for i in 0..zip.len() {
            let entry = zip.by_index(i).unwrap();
            names.push(entry.name().unwrap().into_owned());
        }
        names.sort();
        assert_eq!(names, ["events.jsonl".to_string(), "manifest.json".to_string()]);
        assert!(session.join("events.jsonl").is_file(), "the session folder stays as the text in File > Options says");
        assert!(session.join("manifest.json").is_file());
    }
}
