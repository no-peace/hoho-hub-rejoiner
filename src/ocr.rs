//! Local OCR for transient Android screenshots.
//!
//! - Windows: native WinRT `Windows.Media.Ocr.OcrEngine` (no external tools).
//! - Android/Termux & Unix: optional `tesseract` CLI with `OMP_THREAD_LIMIT=1`
//!   and pure-Rust raw-RGBA -> downscaled inverted PGM preprocessing so
//!   white-on-dark Roblox error modals read accurately with minimal RAM.
//!
//! The caller must remove the screenshot after recognition. OCR text is returned
//! in a zeroizing buffer and must never be logged or persisted.

use anyhow::{bail, Context, Result};
use std::{path::Path, time::Duration};
use zeroize::Zeroizing;

#[cfg(windows)]
const MAX_SCREENSHOT_BYTES: u64 = 8 * 1024 * 1024;
#[cfg(not(windows))]
const MAX_RAW_SCREENSHOT_BYTES: u64 = 48 * 1024 * 1024;
const MAX_OCR_TEXT_BYTES: usize = 32 * 1024;
const OCR_OPERATION_TIMEOUT: Duration = Duration::from_secs(20);

/// Returns true when local OCR is available on this device.
pub fn is_available() -> bool {
    #[cfg(windows)]
    {
        windows_ocr_engine_available()
    }
    #[cfg(not(windows))]
    {
        find_tesseract().is_some()
    }
}

#[cfg(windows)]
fn windows_ocr_engine_available() -> bool {
    use std::sync::OnceLock;
    use windows::Media::Ocr::OcrEngine;

    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        // Probe once: missing OCR language packs make TryCreate fail.
        OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
    })
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{thread, time::Instant};
    use windows::{
        core::HSTRING,
        Foundation::AsyncStatus,
        Graphics::Imaging::BitmapDecoder,
        Media::Ocr::OcrEngine,
        Storage::{FileAccessMode, StorageFile},
    };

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

    pub fn recognize_png(path: &Path) -> Result<Zeroizing<String>> {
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
}

#[cfg(not(windows))]
fn find_tesseract() -> Option<std::path::PathBuf> {
    if let Some(explicit) = std::env::var_os("HOHO_TESSERACT") {
        let p = std::path::PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join("tesseract");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::{
        fs::File,
        io::{BufReader, BufWriter, Read, Write},
        process::{Command, Stdio},
        thread,
        time::Instant,
    };

    const MAX_OCR_DIMENSION: usize = 1600;

    /// Stream-convert an Android raw `screencap` (12- or 16-byte header + RGBA_8888)
    /// into a box-averaged, luminance-inverted binary PGM (`P5`) file.
    /// Inverting makes white-on-dark Roblox error dialogs crisp black-on-white for
    /// Tesseract, box-averaging preserves thin modal strokes on high-DPI displays,
    /// and streaming avoids Leptonica FPE crashes and large memory spikes.
    fn raw_screencap_to_inverted_pgm(raw_path: &Path, pgm_path: &Path) -> Result<()> {
        let meta = std::fs::metadata(raw_path).context("Could not inspect raw screenshot")?;
        let file_len = meta.len();
        if !(16..=MAX_RAW_SCREENSHOT_BYTES).contains(&file_len) {
            bail!("Raw screenshot size is out of bounds");
        }

        let mut reader = BufReader::with_capacity(64 * 1024, File::open(raw_path)?);
        let mut hdr = [0u8; 12];
        reader.read_exact(&mut hdr)?;
        let width = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
        let height = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
        let format = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);

        // Android PixelFormat::RGBA_8888 = 1, RGBX_8888 = 2
        if width == 0
            || height == 0
            || width > 4096
            || height > 4096
            || (format != 1 && format != 2)
        {
            bail!("Unsupported raw screencap dimensions or pixel format");
        }

        let pixel_bytes = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(4))
            .context("Screenshot dimensions overflow")?;
        let header_extra = file_len
            .checked_sub(pixel_bytes + 12)
            .context("Raw screenshot is truncated")?;
        if header_extra != 0 && header_extra != 4 {
            bail!("Unexpected raw screencap header size");
        }
        if header_extra == 4 {
            let mut cs = [0u8; 4];
            reader.read_exact(&mut cs)?;
        }

        let longest = width.max(height);
        let step = if longest > MAX_OCR_DIMENSION {
            longest.div_ceil(MAX_OCR_DIMENSION)
        } else {
            1
        };
        let out_w = width.div_ceil(step);
        let out_h = height.div_ceil(step);

        let mut writer = BufWriter::with_capacity(64 * 1024, File::create(pgm_path)?);
        writeln!(writer, "P5\n{out_w} {out_h}\n255")?;

        let row_bytes = width * 4;
        let mut row_buf = vec![0u8; row_bytes];
        let mut out_row = Vec::with_capacity(out_w);

        if step == 1 {
            for _ in 0..height {
                reader.read_exact(&mut row_buf)?;
                out_row.clear();
                for px in row_buf.as_chunks::<4>().0 {
                    let lum = ((px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8)
                        .min(255) as u8;
                    out_row.push(255u8.saturating_sub(lum));
                }
                writer.write_all(&out_row)?;
            }
        } else {
            let mut acc_sum = vec![0u32; out_w];
            let mut acc_cnt = vec![0u32; out_w];
            let mut rows_in_block = 0usize;

            for y in 0..height {
                reader.read_exact(&mut row_buf)?;
                for (x, px) in row_buf.as_chunks::<4>().0.iter().enumerate() {
                    let lum = ((px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8)
                        .min(255);
                    let bx = x / step;
                    acc_sum[bx] += lum;
                    acc_cnt[bx] += 1;
                }
                rows_in_block += 1;
                if rows_in_block == step || y + 1 == height {
                    out_row.clear();
                    for bx in 0..out_w {
                        let avg = (acc_sum[bx] / acc_cnt[bx].max(1)).min(255) as u8;
                        out_row.push(255u8.saturating_sub(avg));
                        acc_sum[bx] = 0;
                        acc_cnt[bx] = 0;
                    }
                    writer.write_all(&out_row)?;
                    rows_in_block = 0;
                }
            }
        }
        writer.flush()?;
        Ok(())
    }

    pub fn recognize_image(path: &Path) -> Result<Zeroizing<String>> {
        let tesseract = find_tesseract()
            .context("tesseract is not installed (run 'pkg install tesseract' in Termux)")?;
        let path_str = path
            .to_str()
            .context("Screenshot path is not valid UTF-8")?;

        let mut cmd = Command::new(&tesseract);
        cmd.args([path_str, "stdout", "--psm", "11", "-l", "eng"])
            .env("OMP_THREAD_LIMIT", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        if std::env::var_os("TESSDATA_PREFIX").is_none() {
            if let Some(prefix) = std::env::var_os("PREFIX") {
                let tessdata = std::path::PathBuf::from(prefix).join("share/tessdata");
                if tessdata.is_dir() {
                    cmd.env("TESSDATA_PREFIX", tessdata);
                }
            }
        }

        let mut child = cmd.spawn().context("Could not start tesseract OCR")?;
        let mut stdout = child
            .stdout
            .take()
            .context("Could not capture tesseract stdout")?;
        let reader = thread::spawn(move || -> std::io::Result<(Vec<u8>, bool)> {
            let mut buf = Vec::with_capacity(4096);
            let mut chunk = [0u8; 4096];
            let mut truncated = false;
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let rem = MAX_OCR_TEXT_BYTES.saturating_sub(buf.len());
                        let keep = rem.min(n);
                        buf.extend_from_slice(&chunk[..keep]);
                        truncated |= keep < n;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
            }
            Ok((buf, truncated))
        });

        let deadline = Instant::now() + OCR_OPERATION_TIMEOUT;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                bail!("tesseract OCR timed out");
            }
            thread::sleep(Duration::from_millis(20));
        };

        let (bytes, truncated) = reader
            .join()
            .map_err(|_| anyhow::anyhow!("tesseract reader thread panicked"))??;
        if !status.success() {
            bail!(
                "tesseract OCR exited with status {}",
                status.code().unwrap_or(-1)
            );
        }
        if truncated {
            bail!("OCR output exceeds the safe text size limit");
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        Ok(Zeroizing::new(text))
    }

    pub fn recognize_raw_screencap(raw_path: &Path) -> Result<Zeroizing<String>> {
        let pgm_path = raw_path.with_extension("pgm");
        let result = (|| -> Result<Zeroizing<String>> {
            raw_screencap_to_inverted_pgm(raw_path, &pgm_path)?;
            recognize_image(&pgm_path)
        })();
        let _ = std::fs::remove_file(&pgm_path);
        result
    }
}

/// Recognize text from a temporary PNG using Windows OCR.
#[cfg(windows)]
pub fn recognize_png(path: &Path) -> Result<Zeroizing<String>> {
    let metadata = std::fs::metadata(path).context("Could not inspect temporary screenshot")?;
    if metadata.len() == 0 || metadata.len() > MAX_SCREENSHOT_BYTES {
        bail!("Screenshot is empty or exceeds the safe OCR size limit");
    }
    imp::recognize_png(path)
}

/// Recognize text from a temporary raw Android `screencap` using local Tesseract OCR.
#[cfg(not(windows))]
pub fn recognize_raw_screencap(path: &Path) -> Result<Zeroizing<String>> {
    let metadata = std::fs::metadata(path).context("Could not inspect temporary screenshot")?;
    if metadata.len() == 0 || metadata.len() > MAX_RAW_SCREENSHOT_BYTES {
        bail!("Screenshot is empty or exceeds the safe OCR size limit");
    }
    imp::recognize_raw_screencap(path)
}
