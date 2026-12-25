//! ZIP-Datei schreiben: Einträge laufen der Reihe nach durch, große Medien liegen nie doppelt im Speicher.

use std::io::{self, Read, Seek, SeekFrom, Write};

use flate2::{Compression, Crc, write::DeflateEncoder};

/// 1.1.1980, der früheste Zeitpunkt des Formats: gleiche Notizen ergeben die gleiche Datei.
const DATE: u16 = 0x0021;
/// Namen sind UTF-8 (sonst wird „Prüfung.md“ beim Entpacken zu Zeichensalat).
const UTF8: u16 = 0x0800;
const LOCAL_HEADER: u32 = 30;

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    packed: u32,
    size: u32,
    offset: u32,
}

pub(crate) struct ZipWriter<W: Write + Seek> {
    out: W,
    entries: Vec<Entry>,
}

fn too_big() -> io::Error {
    io::Error::new(io::ErrorKind::FileTooLarge, "Der Export ist größer als 4 GB.")
}

fn small(n: u64) -> io::Result<u32> {
    u32::try_from(n).ok().filter(|n| *n != u32::MAX).ok_or_else(too_big)
}

fn put(out: &mut Vec<u8>, shorts: &[u16]) {
    shorts.iter().for_each(|s| out.extend(s.to_le_bytes()));
}

impl<W: Write + Seek> ZipWriter<W> {
    pub(crate) fn new(out: W) -> Self {
        ZipWriter { out, entries: Vec::new() }
    }

    /// Text komprimiert ablegen.
    pub(crate) fn text(&mut self, name: &str, text: &str) -> io::Result<()> {
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
        packed.write_all(text.as_bytes())?;
        let mut crc = Crc::new();
        crc.update(text.as_bytes());
        let (packed, size) = (packed.finish()?, small(text.len() as u64)?);
        self.entry(name, 8, |out| {
            out.write_all(&packed)?;
            Ok((crc.sum(), size))
        })
    }

    /// Datei unverändert ablegen: Medien und PDFs sind schon komprimiert.
    pub(crate) fn file(&mut self, name: &str, mut data: impl Read) -> io::Result<()> {
        self.entry(name, 0, |out| {
            let (mut crc, mut size) = (Crc::new(), 0u64);
            let mut buf = vec![0; 64 * 1024];
            loop {
                let n = data.read(&mut buf)?;
                if n == 0 {
                    return Ok((crc.sum(), small(size)?));
                }
                crc.update(&buf[..n]);
                out.write_all(&buf[..n])?;
                size += n as u64;
            }
        })
    }

    /// Kopf, Daten, dann Prüfsumme und Größen im Kopf nachtragen.
    fn entry(
        &mut self,
        name: &str,
        method: u16,
        write: impl FnOnce(&mut W) -> io::Result<(u32, u32)>,
    ) -> io::Result<()> {
        let offset = small(self.out.stream_position()?)?;
        let name_len = u16::try_from(name.len()).map_err(|_| too_big())?;
        let mut head = b"PK\x03\x04".to_vec();
        put(&mut head, &[20, UTF8, method, 0, DATE, 0, 0, 0, 0, 0, 0, name_len, 0]);
        self.out.write_all(&head)?;
        self.out.write_all(name.as_bytes())?;
        let (crc, size) = write(&mut self.out)?;
        let end = self.out.stream_position()?;
        let packed = small(end - u64::from(offset) - u64::from(LOCAL_HEADER) - u64::from(name_len))?;
        self.out.seek(SeekFrom::Start(u64::from(offset) + 14))?;
        for n in [crc, packed, size] {
            self.out.write_all(&n.to_le_bytes())?;
        }
        self.out.seek(SeekFrom::Start(end))?;
        self.entries.push(Entry { name: name.to_owned(), method, crc, packed, size, offset });
        Ok(())
    }

    /// Inhaltsverzeichnis schreiben.
    pub(crate) fn finish(mut self) -> io::Result<W> {
        let start = small(self.out.stream_position()?)?;
        let count = u16::try_from(self.entries.len()).ok().filter(|n| *n != u16::MAX);
        let count = count.ok_or_else(|| io::Error::other("Zu viele Dateien für ein ZIP."))?;
        let mut dir = Vec::new();
        for e in &self.entries {
            dir.extend(b"PK\x01\x02");
            put(&mut dir, &[20, 20, UTF8, e.method, 0, DATE]);
            [e.crc, e.packed, e.size].iter().for_each(|n| dir.extend(n.to_le_bytes()));
            put(&mut dir, &[e.name.len() as u16, 0, 0, 0, 0, 0, 0]);
            dir.extend(e.offset.to_le_bytes());
            dir.extend(e.name.as_bytes());
        }
        let len = small(dir.len() as u64)?;
        dir.extend(b"PK\x05\x06");
        put(&mut dir, &[0, 0, count, count]);
        dir.extend(len.to_le_bytes());
        dir.extend(start.to_le_bytes());
        put(&mut dir, &[0]);
        self.out.write_all(&dir)?;
        self.out.flush()?;
        Ok(self.out)
    }
}
