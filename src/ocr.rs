//! Windows-native OCR for transient Android screenshots.
//!
//! The caller must remove the screenshot after recognition. OCR text is returned
//! in a zeroizing buffer and must never be logged or persisted.

use anyhow::{bail, Context, Result};
use std::{
    fs::File,
    io::Read,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Foundation::AsyncStatus,
    Graphics::Imaging::BitmapDecoder,
    Media::Ocr::OcrEngine,
    Storage::{FileAccessMode, StorageFile},
};
use zeroize::Zeroizing;

const MAX_SCREENSHOT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_OCR_TEXT_BYTES: usize = 32 * 1024;
const OCR_OPERATION_TIMEOUT: Duration = Duration::from_secs(20);
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn ensure_within_deadline(deadline: Instant, label: &str) -> Result<()> {
    if Instant::now() >= deadline {
        bail!("Windows OCR {label} timed out");
    }
    Ok(())
}

fn has_png_signature(path: &Path) -> Result<bool> {
    let mut file = File::open(path).context("Could not open temporary screenshot")?;
    let mut header = [0_u8; 8];
    match file.read_exact(&mut header) {
        Ok(()) => Ok(is_png_header(&header)),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error).context("Could not read temporary screenshot header"),
    }
}

fn is_png_header(header: &[u8]) -> bool {
    header.starts_with(&PNG_SIGNATURE)
}

macro_rules! wait_for_operation {
    ($operation:expr, $deadline:expr, $label:literal) => {{
        let operation = $operation;
        loop {
            match operation
                .Status()
                .with_context(|| format!("Could not read Windows OCR {} status", $label))?
            {
                AsyncStatus::Completed => {
                    break operation
                        .GetResults()
                        .with_context(|| format!("Windows OCR {} failed", $label))?
                }
                AsyncStatus::Error | AsyncStatus::Canceled => {
                    break operation
                        .GetResults()
                        .with_context(|| format!("Windows OCR {} failed", $label))?
                }
                _ => {
                    if Instant::now() >= $deadline {
                        let _ = operation.Cancel();
                        bail!("Windows OCR {} timed out", $label);
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }};
}

/// Recognize a temporary PNG using the current Windows user's installed OCR languages.
/// No external OCR executable, network service, or model download is required.
pub fn recognize_png(path: &Path) -> Result<Zeroizing<String>> {
    let metadata = std::fs::metadata(path).context("Could not inspect temporary screenshot")?;
    if metadata.len() == 0 || metadata.len() > MAX_SCREENSHOT_BYTES {
        bail!("Screenshot is empty or exceeds the safe OCR size limit");
    }
    if !has_png_signature(path)? {
        bail!("Temporary screenshot is not a valid PNG image");
    }

    let deadline = Instant::now() + OCR_OPERATION_TIMEOUT;
    let path = path
        .to_str()
        .context("Screenshot path cannot be represented as a Windows string")?;
    let path = HSTRING::from(path);
    ensure_within_deadline(deadline, "file open")?;
    let file = wait_for_operation!(StorageFile::GetFileFromPathAsync(&path)?, deadline, "file open");
    ensure_within_deadline(deadline, "stream open")?;
    let stream = wait_for_operation!(file.OpenAsync(FileAccessMode::Read)?, deadline, "stream open");
    ensure_within_deadline(deadline, "image decode")?;
    let decoder = wait_for_operation!(BitmapDecoder::CreateAsync(&stream)?, deadline, "image decode");
    ensure_within_deadline(deadline, "bitmap conversion")?;
    let bitmap = wait_for_operation!(decoder.GetSoftwareBitmapAsync()?, deadline, "bitmap conversion");
    ensure_within_deadline(deadline, "engine initialization")?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .context("Windows OCR is unavailable; install a supported OCR language pack")?;
    ensure_within_deadline(deadline, "text recognition")?;
    let result = wait_for_operation!(engine.RecognizeAsync(&bitmap)?, deadline, "text recognition");
    let text = Zeroizing::new(result.Text()?.to_string());
    if text.len() > MAX_OCR_TEXT_BYTES {
        bail!("OCR output exceeds the safe text size limit");
    }

    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::{ensure_within_deadline, is_png_header, PNG_SIGNATURE};
    use std::time::{Duration, Instant};

    #[test]
    fn recognizes_valid_and_invalid_png_headers() {
        assert!(is_png_header(&PNG_SIGNATURE));
        assert!(is_png_header(&[
            0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00
        ]));
        assert!(!is_png_header(b"error: no display"));
        assert!(!is_png_header(&PNG_SIGNATURE[..4]));
    }

    #[test]
    fn enforces_shared_ocr_deadline() {
        let now = Instant::now();
        assert!(ensure_within_deadline(now + Duration::from_secs(1), "decode").is_ok());
        assert!(ensure_within_deadline(now, "decode").is_err());
    }
}
