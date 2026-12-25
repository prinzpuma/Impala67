//! Gespeicherte Medien für Player und Export: Typ und Größe ohne die Bytes, Kopie in eine Datei, Notizen
//! eines Arbeitsbereichs als Markdown-ZIP.

use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::Path;

use impala_markdown::mime_from_name;
use impala_model::markdown_export::{self, FileInfo, Source};
use impala_storage::Storage;

use crate::zip::ZipWriter;
use crate::{CoreError, ImpalaCore};

/// Was ein Dateiblock zeigen soll (`hydrateFileBlock` der PWA).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MediaInfo {
    /// ID im Speicher (für [`ImpalaCore::copy_file`]); `None` bei einer Web-Adresse.
    pub file_id: Option<String>,
    /// MIME-Typ, leer, wenn unbekannt.
    pub mime: String,
    /// Größe in Bytes; 0 bei einer Web-Adresse.
    pub size: u64,
}

/// Ein Heft, das die App für den Export schon als PDF gezeichnet hat.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HeftPdfFile {
    pub page_id: String,
    pub path: String,
}

fn io_error(e: io::Error) -> CoreError {
    CoreError::Storage { reason: e.to_string() }
}

/// Schreibt über eine Nebendatei: Bricht es ab, liegt unter `path` nie eine halbe Datei.
fn write_whole(path: &str, write: impl FnOnce(File) -> Result<(), CoreError>) -> Result<(), CoreError> {
    let part = format!("{path}.{}.part", uuid::Uuid::new_v4());
    let done = File::create(&part).map_err(io_error).and_then(write);
    let done = done.and_then(|()| fs::rename(&part, path).map_err(io_error));
    if done.is_err() {
        _ = fs::remove_file(&part);
    }
    done
}

#[uniffi::export]
impl ImpalaCore {
    /// Typ und Größe eines Medienblocks; `None`, solange die gespeicherte Datei noch fehlt (Sync lädt sie
    /// nach der Notiz).
    pub fn media_info(&self, src: String, name: String) -> Result<Option<MediaInfo>, CoreError> {
        let by_name = mime_from_name(&name).or_else(|| mime_from_name(&src)).unwrap_or_default();
        // Altformat `blob:<uuid>` ist unter der bloßen UUID gespeichert.
        let id = src.strip_prefix("blob:").unwrap_or(&src);
        if id.contains('/') {
            return Ok(Some(MediaInfo { file_id: None, mime: by_name.into(), size: 0 }));
        }
        let info = self.with_storage(|st| st.blob_info(id))?;
        Ok(info.map(|info| {
            // Unbekannte Dateien speichern die Apps als „octet-stream“: Dann sagt der Name mehr.
            let vague = matches!(info.mime(), "" | "application/octet-stream");
            let by_name = if by_name.is_empty() { mime_from_name(info.name()).unwrap_or_default() } else { by_name };
            let mime = if vague && !by_name.is_empty() { by_name } else { info.mime() };
            MediaInfo { file_id: Some(id.to_owned()), mime: mime.to_owned(), size: info.size }
        }))
    }

    /// Gespeicherte Datei nach `path` schreiben, ohne die Bytes an die App zu geben (Videos); `false`, wenn
    /// es sie noch nicht gibt.
    pub fn copy_file(&self, id: String, path: String) -> Result<bool, CoreError> {
        let Some(blob) = self.with_storage(|st| st.blob(&id))? else { return Ok(false) };
        write_whole(&path, |mut file| io::Write::write_all(&mut file, &blob.bytes).map_err(io_error))?;
        Ok(true)
    }

    /// Hefte, die in [`ImpalaCore::export_markdown_zip`] gehören: Die App zeichnet sie vorher als PDF.
    pub fn markdown_export_hefte(&self, workspace_id: String) -> Vec<String> {
        markdown_export::heft_ids(self.lock().model.state(), &workspace_id)
    }

    /// Alle Notizen eines Arbeitsbereichs als ZIP nach `path`: je Seite eine `.md` im Ordner ihrer Elternseite,
    /// Bilder, Videos, PDFs und Hefte unter `_assets/`. `false`, wenn der Bereich keine Seiten hat.
    // funktion: editor.markdown-zip
    pub fn export_markdown_zip(
        &self,
        workspace_id: String,
        path: String,
        hefte: Vec<HeftPdfFile>,
    ) -> Result<bool, CoreError> {
        let heft_pdf = |id: &str| hefte.iter().find(|h| h.page_id == id).map(|h| Path::new(&h.path));
        // Eigene Verbindung statt gemeinsamer Leseverbindung: Große Medien hielten sonst die Oberfläche auf.
        let own = self.with_storage(|st| st.reopen());
        let read = |f: &mut dyn FnMut(&dyn Storage) -> Result<(), CoreError>| match &own {
            Some(st) => f(st),
            None => self.with_storage(|st| f(st)),
        };
        let ids = markdown_export::file_ids(self.lock().model.state(), &workspace_id);
        let mut known = std::collections::HashMap::new();
        read(&mut |st| {
            for id in &ids {
                if let Some(info) = st.blob_info(id)? {
                    let file = FileInfo { name: info.name().to_owned(), mime: info.mime().to_owned() };
                    known.insert(id.as_str(), file);
                }
            }
            Ok(())
        })?;
        let entries = markdown_export::workspace_entries(
            self.lock().model.state(),
            &workspace_id,
            &|id| known.get(id).cloned(),
            &|id| heft_pdf(id).is_some_and(Path::is_file),
        );
        if entries.is_empty() {
            return Ok(false);
        }
        write_whole(&path, |file| {
            let mut zip = ZipWriter::new(BufWriter::new(file));
            for entry in &entries {
                match &entry.source {
                    Source::Text(text) => zip.text(&entry.path, text).map_err(io_error)?,
                    Source::File(id) => read(&mut |st| {
                        let bytes = st.blob(id)?.map(|b| b.bytes).unwrap_or_default();
                        zip.file(&entry.path, bytes.as_slice()).map_err(io_error)
                    })?,
                    Source::Heft(id) => {
                        let pdf = heft_pdf(id).map(File::open).transpose().map_err(io_error)?;
                        if let Some(pdf) = pdf {
                            zip.file(&entry.path, pdf).map_err(io_error)?;
                        }
                    }
                }
            }
            zip.finish().map(drop).map_err(io_error)
        })?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("impala-media-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn medien_typ_und_kopie() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let id = core.add_file(vec![7; 9], "application/octet-stream".into(), "Film.mkv".into()).unwrap();
        let info = core.media_info(id.clone(), String::new()).unwrap().unwrap();
        assert_eq!((info.mime.as_str(), info.size), ("video/x-matroska", 9));
        assert_eq!(core.media_info("file:fehlt".into(), "a.mp4".into()).unwrap(), None);
        let web = core.media_info("https://a.de/x.mp3?y=1".into(), String::new()).unwrap().unwrap();
        assert_eq!((web.file_id, web.mime.as_str()), (None, "audio/mpeg"));
        let path = temp("film.mkv");
        assert!(core.copy_file(id, path.clone()).unwrap());
        assert_eq!(fs::read(&path).unwrap(), [7; 9]);
        assert!(!core.copy_file("file:fehlt".into(), path).unwrap());
    }

    #[test]
    fn zip_laesst_sich_entpacken() {
        let core = ImpalaCore::open_in_memory().unwrap();
        let file = core.add_file(b"videodaten".to_vec(), "video/mp4".into(), "Film.mp4".into()).unwrap();
        let ws = core.workspaces()[0].id.clone();
        let page =
            core.create_page("Prüfung".into(), format!(":::file {file} Film.mp4"), None, Some(ws.clone())).unwrap();
        let heft = core.create_heft("Übung".into(), Some(page), Some(ws.clone())).unwrap();
        assert_eq!(core.markdown_export_hefte(ws.clone()), std::slice::from_ref(&heft));
        let pdf = temp("h.pdf");
        fs::write(&pdf, "%PDF").unwrap();
        let path = temp("export.zip");
        let hefte = vec![HeftPdfFile { page_id: heft, path: pdf }];
        assert!(core.export_markdown_zip(ws, path.clone(), hefte).unwrap());
        let zip = fs::read(&path).unwrap();
        // Unabhängig gegengeprüft, wo Python vorhanden ist.
        let script = "import sys,zipfile;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;\
                      print('|'.join(n+'='+z.read(n).decode() for n in sorted(z.namelist())))";
        if let Ok(out) = std::process::Command::new("python3").args(["-c", script, &path]).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(text.contains("Prüfung.md=# Prüfung\n\n[Film.mp4](_assets/Film.mp4)|"), "{text}");
            assert!(text.contains("_assets/Film.mp4=videodaten|_assets/Übung.pdf=%PDF"), "{text}");
        }
        assert!(zip.starts_with(b"PK\x03\x04"));
        assert!(!core.export_markdown_zip("leer".into(), path, vec![]).unwrap());
    }
}
