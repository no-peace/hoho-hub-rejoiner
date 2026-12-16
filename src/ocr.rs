//! Windows-native OCR for transient Android screenshots.
//!
//! The caller must remove the screenshot after recognition. OCR text is returned
//! in a zeroizing buffer and must never be logged or persisted.

use anyhow::{bail, Context, Result};
use std::{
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

macro_rules! wait_for_operation {
    ($operation:expr, $label:literal) => {{
        let operation = $operation;
        let deadline = Instant::now() + OCR_OPERATION_TIMEOUT;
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
                    if Instant::now() >= deadline {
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

    let path = path
        .to_str()
        .context("Screenshot path cannot be represented as a Windows string")?;
    let path = HSTRING::from(path);
    let file = wait_for_operation!(StorageFile::GetFileFromPathAsync(&path)?, "file open");
    let stream = wait_for_operation!(file.OpenAsync(FileAccessMode::Read)?, "stream open");
    let decoder = wait_for_operation!(BitmapDecoder::CreateAsync(&stream)?, "image decode");
    let bitmap = wait_for_operation!(decoder.GetSoftwareBitmapAsync()?, "bitmap conversion");
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .context("Windows OCR is unavailable; install a supported OCR language pack")?;
    let result = wait_for_operation!(engine.RecognizeAsync(&bitmap)?, "text recognition");
    let text = result.Text()?.to_string();
    if text.len() > MAX_OCR_TEXT_BYTES {
        bail!("OCR output exceeds the safe text size limit");
    }

    Ok(Zeroizing::new(text))
}

[executed on device: LAPTOP-IMF92QBC (efda119c-91a6-4721-8982-4dac3bec9988)]