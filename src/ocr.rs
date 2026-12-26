//! Local OCR for transient Android screenshots.
//!
//! - Windows: native WinRT `Windows.Media.Ocr.OcrEngine` (user profile or any
//!   installed recognizer language) with optional local `tesseract.exe` fallback
//!   for Windows N/KN, LTSC, or custom ISOs where `Windows.Media.Ocr.dll` is
//!   absent.
//! - Android/Termux & Unix: optional `tesseract` CLI with `OMP_THREAD_LIMIT=1`,
//!   pure-Rust raw-RGBA -> downscaled inverted PGM preprocessing, optional
//!   `HOHO_TESSERACT_LANGS` override (default `eng`), and a `--psm 6` retry when
//!   `--psm 11` yields no digits.
//!
//! The caller must remove the screenshot after recognition. OCR text is returned
//! in a zeroizing buffer and must never be logged or persisted.

use anyhow::{bail, Context, Result};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU8, Ordering},
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[cfg(windows)]
const MAX_SCREENSHOT_BYTES: u64 = 8 * 1024 * 1024;
#[cfg(not(windows))]
const MAX_RAW_SCREENSHOT_BYTES: u64 = 48 * 1024 * 1024;
const MAX_OCR_TEXT_BYTES: usize = 32 * 1024;
const OCR_OPERATION_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OcrEngineMode {
    Auto = 0,
    Windows = 1,
    Tesseract = 2,
    Off = 3,
}

impl OcrEngineMode {
    pub fn from_config(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "windows" => Self::Windows,
            "tesseract" => Self::Tesseract,
            "off" | "disabled" | "none" => Self::Off,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OcrRegionMode {
    Full = 0,
    Center = 1,
}

impl OcrRegionMode {
    pub fn from_config(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "center" | "modal" | "modal-only" => Self::Center,
            _ => Self::Full,
        }
    }
}

static RUNTIME_OCR_ENGINE: AtomicU8 = AtomicU8::new(OcrEngineMode::Auto as u8);
static RUNTIME_OCR_REGION: AtomicU8 = AtomicU8::new(OcrRegionMode::Full as u8);

pub fn set_runtime_options(engine: OcrEngineMode, region: OcrRegionMode) {
    RUNTIME_OCR_ENGINE.store(engine as u8, Ordering::Relaxed);
    RUNTIME_OCR_REGION.store(region as u8, Ordering::Relaxed);
}

pub fn runtime_engine() -> OcrEngineMode {
    match RUNTIME_OCR_ENGINE.load(Ordering::Relaxed) {
        1 => OcrEngineMode::Windows,
        2 => OcrEngineMode::Tesseract,
        3 => OcrEngineMode::Off,
        _ => OcrEngineMode::Auto,
    }
}

pub fn runtime_region() -> OcrRegionMode {
    match RUNTIME_OCR_REGION.load(Ordering::Relaxed) {
        1 => OcrRegionMode::Center,
        _ => OcrRegionMode::Full,
    }
}

/// Compute the modal-only center crop rectangle `(x, y, w, h)` covering the
/// middle 70% width × 60% height where Roblox draws disconnect/kick/ban modals,
/// excluding corner chat boxes and side HUDs. Returns full bounds on tiny frames.
pub fn center_crop_bounds(width: usize, height: usize) -> (usize, usize, usize, usize) {
    if width < 320 || height < 240 {
        return (0, 0, width, height);
    }
    let x = width * 15 / 100;
    let y = height * 20 / 100;
    let w = (width * 70 / 100).max(160).min(width.saturating_sub(x));
    let h = (height * 60 / 100).max(120).min(height.saturating_sub(y));
    (x, y, w, h)
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowsOcrStatus {
    Available { language: String },
    TesseractFallback,
    MissingLanguagePack,
    RuntimeUnavailable { code: String, dll_present: bool },
}

#[cfg(windows)]
fn classify_windows_ocr_probe(
    available_languages: std::result::Result<Vec<String>, i32>,
    active_language: Option<String>,
    dll_present: bool,
    tesseract_available: bool,
) -> WindowsOcrStatus {
    match available_languages {
        Ok(_) => {
            if let Some(language) = active_language {
                WindowsOcrStatus::Available { language }
            } else if tesseract_available {
                WindowsOcrStatus::TesseractFallback
            } else {
                WindowsOcrStatus::MissingLanguagePack
            }
        }
        Err(hresult) => {
            if tesseract_available {
                WindowsOcrStatus::TesseractFallback
            } else {
                WindowsOcrStatus::RuntimeUnavailable {
                    code: format!("0x{:08X}", hresult as u32),
                    dll_present,
                }
            }
        }
    }
}

/// Live probe of Windows OCR availability (uncached so Diagnostics Re-Run picks up
/// newly installed language packs or Tesseract immediately).
#[cfg(windows)]
pub fn probe_windows_ocr_status() -> WindowsOcrStatus {
    use windows::Media::Ocr::OcrEngine;

    let dll_present = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join("Windows.Media.Ocr.dll")
        .is_file();
    let tesseract_available = find_tesseract().is_some();

    let available_languages = match OcrEngine::AvailableRecognizerLanguages() {
        Ok(list) => {
            let mut tags = Vec::new();
            if let Ok(len) = list.Size() {
                for idx in 0..len {
                    if let Ok(lang) = list.GetAt(idx) {
                        if let Ok(tag) = lang.LanguageTag() {
                            tags.push(tag.to_string());
                        }
                    }
                }
            }
            Ok(tags)
        }
        Err(err) => Err(err.code().0),
    };

    let active_language = if available_languages.is_ok() {
        imp::create_engine().ok().map(|(_, lang)| lang)
    } else {
        None
    };

    classify_windows_ocr_probe(
        available_languages,
        active_language,
        dll_present,
        tesseract_available,
    )
}

/// Returns true when local OCR is available under the currently configured engine.
pub fn is_available() -> bool {
    is_available_for(runtime_engine())
}

/// Returns true when local OCR is available for the requested engine mode.
pub fn is_available_for(engine: OcrEngineMode) -> bool {
    match engine {
        OcrEngineMode::Off => false,
        OcrEngineMode::Tesseract => {
            #[cfg(windows)]
            {
                find_tesseract().is_some()
            }
            #[cfg(not(windows))]
            {
                find_tesseract().is_some() && has_english_traineddata()
            }
        }
        OcrEngineMode::Windows => {
            #[cfg(windows)]
            {
                matches!(
                    probe_windows_ocr_status(),
                    WindowsOcrStatus::Available { .. }
                )
            }
            #[cfg(not(windows))]
            {
                false
            }
        }
        OcrEngineMode::Auto => {
            #[cfg(windows)]
            {
                matches!(
                    probe_windows_ocr_status(),
                    WindowsOcrStatus::Available { .. } | WindowsOcrStatus::TesseractFallback
                )
            }
            #[cfg(not(windows))]
            {
                find_tesseract().is_some() && has_english_traineddata()
            }
        }
    }
}

pub fn has_tesseract() -> bool {
    find_tesseract().is_some()
}

fn sanitize_tesseract_langs(raw: Option<&str>) -> String {
    match raw {
        Some(value) => {
            let trimmed = value.trim();
            if !trimmed.is_empty()
                && trimmed.len() <= 64
                && !trimmed.starts_with('-')
                && trimmed
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'_' | b'-'))
            {
                trimmed.to_string()
            } else {
                "eng".to_string()
            }
        }
        None => "eng".to_string(),
    }
}

fn tesseract_langs() -> String {
    let raw = std::env::var("HOHO_TESSERACT_LANGS").ok();
    sanitize_tesseract_langs(raw.as_deref())
}

fn find_tesseract() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("HOHO_TESSERACT") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    let exe_name = if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            let bundled = local.join("HohoRejoiner").join("ocr").join("tesseract.exe");
            if bundled.is_file() {
                return Some(bundled);
            }
            let per_user = local
                .join("Programs")
                .join("Tesseract-OCR")
                .join("tesseract.exe");
            if per_user.is_file() {
                return Some(per_user);
            }
        }
        let default_install = PathBuf::from(r"C:\Program Files\Tesseract-OCR\tesseract.exe");
        if default_install.is_file() {
            return Some(default_install);
        }
    }
    None
}

/// One-click local Tesseract OCR fallback installer for Windows N/KN, LTSC, or
/// stripped gaming ISOs where `Windows.Media.Ocr.dll` is unavailable.
#[cfg(windows)]
pub fn install_windows_tesseract_fallback() -> Result<PathBuf> {
    if let Some(existing) = find_tesseract() {
        return Ok(existing);
    }

    let winget_check = crate::command::run("winget", &["--version"], Duration::from_secs(10));
    let Ok(check_out) = winget_check else {
        bail!(
            "winget is not available on this Windows build. Install Tesseract manually from https://github.com/UB-Mannheim/tesseract/wiki or place tesseract.exe in %LOCALAPPDATA%\\HohoRejoiner\\ocr\\."
        );
    };
    if !check_out.success() {
        bail!(
            "winget is not ready on this Windows build. Install Tesseract manually from https://github.com/UB-Mannheim/tesseract/wiki or place tesseract.exe in %LOCALAPPDATA%\\HohoRejoiner\\ocr\\."
        );
    }

    let install = crate::command::run(
        "winget",
        &[
            "install",
            "--id",
            "UB-Mannheim.TesseractOCR",
            "-e",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ],
        Duration::from_secs(180),
    )
    .context("Failed to launch winget for Tesseract OCR installation")?;

    if let Some(path) = find_tesseract() {
        return Ok(path);
    }
    if install.timed_out {
        bail!("Tesseract OCR installation via winget timed out after 180s.");
    }
    bail!(
        "winget finished (exit {:?}) but tesseract.exe was not found. Install UB-Mannheim.TesseractOCR manually or place tesseract.exe in %LOCALAPPDATA%\\HohoRejoiner\\ocr\\.",
        install.status.code()
    )
}

fn run_tesseract_pass(
    tesseract: &Path,
    path_str: &str,
    langs: &str,
    psm: &str,
    deadline: Instant,
) -> Result<Zeroizing<String>> {
    let mut cmd = Command::new(tesseract);
    cmd.args([path_str, "stdout", "--psm", psm, "-l", langs])
        .env("OMP_THREAD_LIMIT", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    if std::env::var_os("TESSDATA_PREFIX").is_none() {
        if let Some(prefix) = std::env::var_os("PREFIX") {
            let tessdata = PathBuf::from(prefix).join("share/tessdata");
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

fn recognize_image_with_tesseract(path: &Path) -> Result<Zeroizing<String>> {
    let tesseract = find_tesseract()
        .context("tesseract is not installed (run 'pkg install tesseract' in Termux)")?;
    let path_str = path
        .to_str()
        .context("Screenshot path is not valid UTF-8")?;
    let langs = tesseract_langs();
    let deadline = Instant::now() + OCR_OPERATION_TIMEOUT;

    let primary = run_tesseract_pass(&tesseract, path_str, &langs, "11", deadline)?;
    // If sparse-text mode (--psm 11) found no digits and time remains, retry once
    // with uniform-block mode (--psm 6), which often reads centered error footers cleanly.
    let has_digits = primary.bytes().any(|b| b.is_ascii_digit());
    if !has_digits && deadline.saturating_duration_since(Instant::now()) >= Duration::from_secs(2) {
        if let Ok(fallback) = run_tesseract_pass(&tesseract, path_str, &langs, "6", deadline) {
            if fallback.bytes().any(|b| b.is_ascii_digit())
                || (primary.trim().is_empty() && !fallback.trim().is_empty())
            {
                return Ok(fallback);
            }
        }
    }
    Ok(primary)
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::{
        core::HSTRING,
        Foundation::AsyncStatus,
        Graphics::Imaging::{
            BitmapAlphaMode, BitmapBounds, BitmapDecoder, BitmapPixelFormat, BitmapTransform,
            ColorManagementMode, ExifOrientationMode, SoftwareBitmap,
        },
        Media::Ocr::OcrEngine,
        Storage::{FileAccessMode, StorageFile, Streams::DataWriter},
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

    /// Create a Windows OCR engine from user profile languages first, or fall back to
    /// any installed recognizer language (preferring English if installed) so non-English
    /// Windows hosts with an installed OCR pack still work seamlessly.
    pub(super) fn create_engine() -> Result<(OcrEngine, String)> {
        if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
            let tag = engine
                .RecognizerLanguage()
                .ok()
                .and_then(|lang| lang.LanguageTag().ok())
                .map(|tag| tag.to_string())
                .unwrap_or_else(|| "user-profile".to_string());
            return Ok((engine, tag));
        }

        let languages = OcrEngine::AvailableRecognizerLanguages()
            .context("Windows OCR runtime is unavailable")?;
        let count = languages.Size().unwrap_or(0);
        let mut fallback_lang = None;
        for idx in 0..count {
            let Ok(lang) = languages.GetAt(idx) else {
                continue;
            };
            let tag = lang
                .LanguageTag()
                .map(|t| t.to_string())
                .unwrap_or_default();
            if tag.eq_ignore_ascii_case("en-US") || tag.to_ascii_lowercase().starts_with("en-") {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                    return Ok((engine, tag));
                }
            }
            if fallback_lang.is_none() {
                fallback_lang = Some((lang, tag));
            }
        }
        if let Some((lang, tag)) = fallback_lang {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok((engine, tag));
            }
        }
        bail!("Windows OCR is unavailable; install a supported OCR language pack")
    }

    pub fn recognize_png(path: &Path) -> Result<Zeroizing<String>> {
        let engine_mode = runtime_engine();
        if engine_mode == OcrEngineMode::Off {
            bail!("OCR is disabled in configuration");
        }
        if engine_mode == OcrEngineMode::Tesseract {
            return recognize_image_with_tesseract(path);
        }

        let engine = match create_engine() {
            Ok((engine, _)) => engine,
            Err(err) => {
                if engine_mode == OcrEngineMode::Auto && find_tesseract().is_some() {
                    return recognize_image_with_tesseract(path);
                }
                return Err(err);
            }
        };
        let path_str = path
            .to_str()
            .context("Screenshot path cannot be represented as a Windows string")?;
        let path_hstring = HSTRING::from(path_str);
        let file = wait_for_operation!(
            StorageFile::GetFileFromPathAsync(&path_hstring)?,
            "file open"
        );
        let stream = wait_for_operation!(file.OpenAsync(FileAccessMode::Read)?, "stream open");
        let decoder = wait_for_operation!(BitmapDecoder::CreateAsync(&stream)?, "image decode");
        let bitmap = if runtime_region() == OcrRegionMode::Center {
            let width = decoder.PixelWidth().unwrap_or(0) as usize;
            let height = decoder.PixelHeight().unwrap_or(0) as usize;
            let (cx, cy, cw, ch) = center_crop_bounds(width, height);
            if cw < width || ch < height {
                let transform = BitmapTransform::new()?;
                transform.SetBounds(BitmapBounds {
                    X: cx as u32,
                    Y: cy as u32,
                    Width: cw as u32,
                    Height: ch as u32,
                })?;
                let pixel_format = decoder
                    .BitmapPixelFormat()
                    .unwrap_or(BitmapPixelFormat::Bgra8);
                let alpha_mode = decoder.BitmapAlphaMode()?;
                wait_for_operation!(
                    decoder.GetSoftwareBitmapTransformedAsync(
                        pixel_format,
                        alpha_mode,
                        &transform,
                        ExifOrientationMode::RespectExifOrientation,
                        ColorManagementMode::ColorManageToSRgb,
                    )?,
                    "center-crop bitmap conversion"
                )
            } else {
                wait_for_operation!(decoder.GetSoftwareBitmapAsync()?, "bitmap conversion")
            }
        } else {
            wait_for_operation!(decoder.GetSoftwareBitmapAsync()?, "bitmap conversion")
        };
        let result = wait_for_operation!(engine.RecognizeAsync(&bitmap)?, "text recognition");
        let text = result.Text()?.to_string();
        if text.len() > MAX_OCR_TEXT_BYTES {
            bail!("OCR output exceeds the safe text size limit");
        }

        // If raw WinRT OCR produced an unclassified screen (often white-on-dark
        // Roblox disconnect/kick modals like Error Code 256/277 on low-res or
        // dim MuMu windows), run one center-cropped, 2x upscaled, contrast-inverted
        // retry pass directly from the already-opened decoder.
        if crate::login_state::classify_ocr(&text) == crate::login_state::LoginState::Unknown {
            if let Ok(Some(retry_text)) = recognize_dark_modal_retry(&engine, &decoder) {
                if retry_text.len() <= MAX_OCR_TEXT_BYTES
                    && (crate::login_state::classify_ocr(&retry_text)
                        != crate::login_state::LoginState::Unknown
                        || (text.trim().is_empty() && !retry_text.trim().is_empty()))
                {
                    return Ok(Zeroizing::new(retry_text));
                }
            }
        }

        Ok(Zeroizing::new(text))
    }

    fn recognize_dark_modal_retry(
        engine: &OcrEngine,
        decoder: &BitmapDecoder,
    ) -> Result<Option<String>> {
        let width = decoder.PixelWidth().unwrap_or(0) as usize;
        let height = decoder.PixelHeight().unwrap_or(0) as usize;
        if width == 0 || height == 0 {
            return Ok(None);
        }

        let (cx, cy, cw, ch) = center_crop_bounds(width, height);
        let transform = BitmapTransform::new()?;
        if cw < width || ch < height {
            transform.SetBounds(BitmapBounds {
                X: cx as u32,
                Y: cy as u32,
                Width: cw as u32,
                Height: ch as u32,
            })?;
        }
        let provider = wait_for_operation!(
            decoder.GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Ignore,
                &transform,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::ColorManageToSRgb,
            )?,
            "dark-modal pixel read"
        );
        let raw_bgra = provider.DetachPixelData()?;
        let max_dim = OcrEngine::MaxImageDimension()
            .unwrap_or(2600)
            .clamp(320, 2600) as usize;
        let Some((inverted_bgra, out_w, out_h)) =
            prepare_dark_modal_bgra(&raw_bgra, cw, ch, max_dim)
        else {
            return Ok(None);
        };

        let writer = DataWriter::new()?;
        writer.WriteBytes(&inverted_bgra)?;
        let buffer = writer.DetachBuffer()?;
        let retry_bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            i32::try_from(out_w).context("dark-modal bitmap width overflow")?,
            i32::try_from(out_h).context("dark-modal bitmap height overflow")?,
            BitmapAlphaMode::Ignore,
        )?;
        let retry_result = wait_for_operation!(
            engine.RecognizeAsync(&retry_bitmap)?,
            "dark-modal text recognition"
        );
        Ok(Some(retry_result.Text()?.to_string()))
    }
}

#[cfg(not(windows))]
pub fn has_english_traineddata() -> bool {
    if let Some(dir) = std::env::var_os("TESSDATA_PREFIX") {
        let base = PathBuf::from(dir);
        if base.join("eng.traineddata").is_file() || base.join("tessdata/eng.traineddata").is_file()
        {
            return true;
        }
    }
    if let Some(prefix) = std::env::var_os("PREFIX") {
        if PathBuf::from(prefix)
            .join("share/tessdata/eng.traineddata")
            .is_file()
        {
            return true;
        }
    }
    for dir in [
        "/usr/share/tesseract-ocr/5/tessdata",
        "/usr/share/tesseract-ocr/4.00/tessdata",
        "/usr/share/tessdata",
    ] {
        if Path::new(dir).join("eng.traineddata").is_file() {
            return true;
        }
    }
    if let Some(tesseract) = find_tesseract() {
        if let Ok(output) = crate::command::run(
            &tesseract.to_string_lossy(),
            &["--list-langs"],
            Duration::from_secs(5),
        ) {
            if output.success() && output.stdout.lines().any(|line| line.trim() == "eng") {
                return true;
            }
        }
    }
    false
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::{
        fs::File,
        io::{BufReader, BufWriter, Write},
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

        // Android PixelFormat:
        //   1  = RGBA_8888 (4 bytes/px)
        //   2  = RGBX_8888 (4 bytes/px)
        //   43 = RGBA_1010102 (4 bytes/px, HDR10)
        //   22 = RGBA_FP16 (8 bytes/px, wide-color/HDR)
        let bytes_per_pixel: usize = match format {
            1 | 2 | 43 => 4,
            22 => 8,
            _ => bail!("Unsupported raw screencap pixel format ({format})"),
        };
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            bail!("Unsupported raw screencap dimensions");
        }

        let pixel_bytes = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(bytes_per_pixel as u64))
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

        let (crop_x, crop_y, crop_w, crop_h) = if runtime_region() == OcrRegionMode::Center {
            center_crop_bounds(width, height)
        } else {
            (0, 0, width, height)
        };
        let crop_x_end = crop_x + crop_w;
        let crop_y_end = crop_y + crop_h;

        let longest = crop_w.max(crop_h);
        let step = if longest > MAX_OCR_DIMENSION {
            longest.div_ceil(MAX_OCR_DIMENSION)
        } else {
            1
        };
        let out_w = crop_w.div_ceil(step);
        let out_h = crop_h.div_ceil(step);

        let mut writer = BufWriter::with_capacity(64 * 1024, File::create(pgm_path)?);
        writeln!(writer, "P5\n{out_w} {out_h}\n255")?;

        let row_bytes = width * bytes_per_pixel;
        let mut row_buf = vec![0u8; row_bytes];
        let mut out_row = Vec::with_capacity(out_w);

        if step == 1 {
            for y in 0..height {
                reader.read_exact(&mut row_buf)?;
                if y < crop_y || y >= crop_y_end {
                    continue;
                }
                out_row.clear();
                let slice = &row_buf[crop_x * bytes_per_pixel..crop_x_end * bytes_per_pixel];
                for px in slice.chunks_exact(bytes_per_pixel) {
                    let lum = pixel_luminance(px, format);
                    out_row.push(contrast_stretch_invert(lum));
                }
                writer.write_all(&out_row)?;
            }
        } else {
            let mut acc_sum = vec![0u32; out_w];
            let mut acc_cnt = vec![0u32; out_w];
            let mut rows_in_block = 0usize;

            for y in 0..height {
                reader.read_exact(&mut row_buf)?;
                if y < crop_y || y >= crop_y_end {
                    continue;
                }
                let slice = &row_buf[crop_x * bytes_per_pixel..crop_x_end * bytes_per_pixel];
                for (x, px) in slice.chunks_exact(bytes_per_pixel).enumerate() {
                    let lum = u32::from(pixel_luminance(px, format));
                    let bx = x / step;
                    acc_sum[bx] += lum;
                    acc_cnt[bx] += 1;
                }
                rows_in_block += 1;
                if rows_in_block == step || y + 1 == crop_y_end {
                    out_row.clear();
                    for bx in 0..out_w {
                        let avg = (acc_sum[bx] / acc_cnt[bx].max(1)).min(255) as u8;
                        out_row.push(contrast_stretch_invert(avg));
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

    pub fn recognize_raw_screencap(raw_path: &Path) -> Result<Zeroizing<String>> {
        if runtime_engine() == OcrEngineMode::Off {
            bail!("OCR is disabled in configuration");
        }
        let pgm_path = raw_path.with_extension("pgm");
        let result = (|| -> Result<Zeroizing<String>> {
            raw_screencap_to_inverted_pgm(raw_path, &pgm_path)?;
            recognize_image_with_tesseract(&pgm_path)
        })();
        let _ = std::fs::remove_file(&pgm_path);
        result
    }
}

/// Convert an IEEE-754 binary16 (half-float) channel value to 8-bit 0..=255.
#[cfg(any(not(windows), test))]
fn f16_to_u8(bits: u16) -> u8 {
    let sign = (bits >> 15) & 1;
    if sign != 0 {
        return 0;
    }
    let exp = ((bits >> 10) & 0x1F) as i32;
    let frac = (bits & 0x03FF) as u32;
    let val = if exp == 0 {
        (frac as f32) * (1.0 / 1024.0) * (1.0 / 16384.0)
    } else if exp == 31 {
        if frac == 0 {
            1.0
        } else {
            0.0
        }
    } else {
        (1.0 + (frac as f32) / 1024.0) * 2.0_f32.powi(exp - 15)
    };
    (val.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Extract 8-bit Rec.601 luminance for Android `RGBA_8888` (1), `RGBX_8888` (2),
/// `RGBA_1010102` (43), and `RGBA_FP16` (22) raw screencap pixels.
#[cfg(any(not(windows), test))]
fn pixel_luminance(px: &[u8], format: u32) -> u8 {
    let (r, g, b): (u32, u32, u32) = match format {
        43 => {
            let v = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
            let r = (v & 0x3FF) >> 2;
            let g = ((v >> 10) & 0x3FF) >> 2;
            let b = ((v >> 20) & 0x3FF) >> 2;
            (r, g, b)
        }
        22 => {
            let r = u32::from(f16_to_u8(u16::from_le_bytes([px[0], px[1]])));
            let g = u32::from(f16_to_u8(u16::from_le_bytes([px[2], px[3]])));
            let b = u32::from(f16_to_u8(u16::from_le_bytes([px[4], px[5]])));
            (r, g, b)
        }
        _ => (u32::from(px[0]), u32::from(px[1]), u32::from(px[2])),
    };
    ((r * 77 + g * 150 + b * 29) >> 8).min(255) as u8
}

/// Stretch luminance into crisp inverted grayscale for white-on-dark Roblox
/// error modals: dark backgrounds (`lum <= 90`, e.g. `#393B3D`) map to pure
/// white (`255`), bright white text (`lum >= 180`) maps to pure black (`0`),
/// and midtones map linearly. This prevents bright gameplay scenes behind the
/// modal from skewing OCR binarization thresholds.
fn contrast_stretch_invert(lum: u8) -> u8 {
    if lum <= 90 {
        255
    } else if lum >= 180 {
        0
    } else {
        (255 - ((lum as u32 - 90) * 255 / 90)) as u8
    }
}

/// Upscale a cropped BGRA8 frame by 2x (clamped to `max_dim` while preserving
/// aspect ratio) with bilinear luminance interpolation and `contrast_stretch_invert`
/// so white-on-dark Roblox disconnect modals become crisp black-on-white for WinRT OCR.
#[cfg(any(windows, test))]
fn prepare_dark_modal_bgra(
    src_bgra: &[u8],
    src_w: usize,
    src_h: usize,
    max_dim: usize,
) -> Option<(Vec<u8>, usize, usize)> {
    if src_w == 0 || src_h == 0 || max_dim == 0 {
        return None;
    }
    let pixel_count = src_w.checked_mul(src_h)?;
    let expected_bytes = pixel_count.checked_mul(4)?;
    if src_bgra.len() < expected_bytes {
        return None;
    }

    let target_w = src_w.checked_mul(2)?;
    let target_h = src_h.checked_mul(2)?;
    let max_edge = target_w.max(target_h);
    let (out_w, out_h) = if max_edge > max_dim {
        (
            (target_w * max_dim / max_edge).max(1),
            (target_h * max_dim / max_edge).max(1),
        )
    } else {
        (target_w, target_h)
    };

    let mut lum = Vec::with_capacity(pixel_count);
    for px in src_bgra[..expected_bytes].as_chunks::<4>().0 {
        let b = u32::from(px[0]);
        let g = u32::from(px[1]);
        let r = u32::from(px[2]);
        lum.push(((r * 77 + g * 150 + b * 29) >> 8).min(255) as u8);
    }

    let out_bytes = out_w.checked_mul(out_h)?.checked_mul(4)?;
    let mut out = vec![0u8; out_bytes];
    let src_w_minus_1 = (src_w - 1) as u64;
    let src_h_minus_1 = (src_h - 1) as u64;
    let out_w_minus_1 = (out_w - 1) as u64;
    let out_h_minus_1 = (out_h - 1) as u64;

    for oy in 0..out_h {
        let (y0, y1, fy) = match ((oy as u64) * src_h_minus_1 * 256).checked_div(out_h_minus_1) {
            Some(sy_fixed) => {
                let y0 = (sy_fixed >> 8) as usize;
                let y1 = (y0 + 1).min(src_h - 1);
                (y0, y1, (sy_fixed & 0xFF) as u32)
            }
            None => (0usize, 0usize, 0u32),
        };
        let row0 = y0 * src_w;
        let row1 = y1 * src_w;
        let wy0 = 256 - fy;
        let dst_row = oy * out_w * 4;

        for ox in 0..out_w {
            let (x0, x1, fx) = match ((ox as u64) * src_w_minus_1 * 256).checked_div(out_w_minus_1)
            {
                Some(sx_fixed) => {
                    let x0 = (sx_fixed >> 8) as usize;
                    let x1 = (x0 + 1).min(src_w - 1);
                    (x0, x1, (sx_fixed & 0xFF) as u32)
                }
                None => (0usize, 0usize, 0u32),
            };
            let wx0 = 256 - fx;
            let p00 = u32::from(lum[row0 + x0]);
            let p10 = u32::from(lum[row0 + x1]);
            let p01 = u32::from(lum[row1 + x0]);
            let p11 = u32::from(lum[row1 + x1]);
            let top = p00 * wx0 + p10 * fx;
            let bot = p01 * wx0 + p11 * fx;
            let avg = ((top * wy0 + bot * fy + 32_768) >> 16).min(255) as u8;
            let v = contrast_stretch_invert(avg);
            let idx = dst_row + ox * 4;
            out[idx] = v;
            out[idx + 1] = v;
            out[idx + 2] = v;
            out[idx + 3] = 255;
        }
    }

    Some((out, out_w, out_h))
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

#[cfg(test)]
mod tests {
    use super::{
        center_crop_bounds, contrast_stretch_invert, is_available_for, pixel_luminance,
        prepare_dark_modal_bgra, sanitize_tesseract_langs, OcrEngineMode, OcrRegionMode,
    };
    #[cfg(windows)]
    use super::{classify_windows_ocr_probe, WindowsOcrStatus};

    #[test]
    fn parses_ocr_engine_and_region_modes_and_computes_center_crop() {
        assert_eq!(OcrEngineMode::from_config("auto"), OcrEngineMode::Auto);
        assert_eq!(
            OcrEngineMode::from_config("WINDOWS"),
            OcrEngineMode::Windows
        );
        assert_eq!(
            OcrEngineMode::from_config("tesseract"),
            OcrEngineMode::Tesseract
        );
        assert_eq!(OcrEngineMode::from_config("off"), OcrEngineMode::Off);
        assert_eq!(OcrEngineMode::from_config("unknown"), OcrEngineMode::Auto);
        assert!(!is_available_for(OcrEngineMode::Off));

        assert_eq!(OcrRegionMode::from_config("full"), OcrRegionMode::Full);
        assert_eq!(OcrRegionMode::from_config("center"), OcrRegionMode::Center);
        assert_eq!(
            OcrRegionMode::from_config("modal-only"),
            OcrRegionMode::Center
        );
        assert_eq!(center_crop_bounds(1600, 900), (240, 180, 1120, 540));
        assert_eq!(center_crop_bounds(200, 150), (0, 0, 200, 150));
    }

    #[test]
    fn contrast_stretch_inverts_dark_modal_cards_and_white_text() {
        assert_eq!(contrast_stretch_invert(0), 255);
        assert_eq!(contrast_stretch_invert(59), 255); // #393B3D Roblox modal background
        assert_eq!(contrast_stretch_invert(90), 255);
        assert_eq!(contrast_stretch_invert(135), 128);
        assert_eq!(contrast_stretch_invert(180), 0);
        assert_eq!(contrast_stretch_invert(255), 0); // crisp white modal text
    }

    #[test]
    fn dark_modal_bgra_retry_upscales_2x_and_inverts_white_on_dark_pixels() {
        // 2x2 BGRA8 image: dark #393B3D top row, bright white bottom row.
        let src = [
            0x3D, 0x3B, 0x39, 0xFF, 0x3D, 0x3B, 0x39, 0xFF, // dark background
            0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, // white text
        ];
        let (out, out_w, out_h) = prepare_dark_modal_bgra(&src, 2, 2, 2600).unwrap();
        assert_eq!((out_w, out_h), (4, 4));
        // Top-left pixel (dark bg) -> pure white (255, 255, 255, 255)
        assert_eq!(&out[0..4], &[255, 255, 255, 255]);
        // Bottom-right pixel (white text) -> pure black (0, 0, 0, 255)
        assert_eq!(&out[out.len() - 4..], &[0, 0, 0, 255]);

        // Clamps oversized 2x frames to max_dim while preserving aspect ratio.
        let big = vec![0x39u8; 400 * 200 * 4];
        let (_, cw, ch) = prepare_dark_modal_bgra(&big, 400, 200, 600).unwrap();
        assert_eq!((cw, ch), (600, 300));
        assert!(prepare_dark_modal_bgra(&[], 0, 0, 2600).is_none());
    }

    #[test]
    fn decodes_hdr_10bit_and_fp16_screencap_pixels() {
        // RGBA_1010102 white (R=1023, G=1023, B=1023, A=3)
        let white_10bit: u32 = 0xFFFF_FFFF;
        assert_eq!(pixel_luminance(&white_10bit.to_le_bytes(), 43), 255);
        let black_10bit: u32 = 0xC000_0000;
        assert_eq!(pixel_luminance(&black_10bit.to_le_bytes(), 43), 0);

        // RGBA_FP16 white (1.0 = 0x3C00 per channel)
        let white_fp16: [u8; 8] = [0x00, 0x3C, 0x00, 0x3C, 0x00, 0x3C, 0x00, 0x3C];
        assert_eq!(pixel_luminance(&white_fp16, 22), 255);
        let black_fp16: [u8; 8] = [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3C];
        assert_eq!(pixel_luminance(&black_fp16, 22), 0);
    }

    #[test]
    fn sanitizes_optional_tesseract_lang_override() {
        assert_eq!(sanitize_tesseract_langs(None), "eng");
        assert_eq!(sanitize_tesseract_langs(Some("   ")), "eng");
        assert_eq!(sanitize_tesseract_langs(Some("eng+rus")), "eng+rus");
        assert_eq!(sanitize_tesseract_langs(Some("eng+chi_sim")), "eng+chi_sim");
        assert_eq!(sanitize_tesseract_langs(Some("-l rus")), "eng");
        assert_eq!(sanitize_tesseract_langs(Some("eng;rm -rf /")), "eng");
    }

    #[cfg(windows)]
    #[test]
    fn classifies_windows_ocr_runtime_language_pack_and_tesseract_fallback() {
        const REGDB_E_CLASSNOTREG: i32 = 0x8004_0154_u32 as i32;

        assert_eq!(
            classify_windows_ocr_probe(
                Ok(vec!["ru-RU".to_string()]),
                Some("ru-RU".to_string()),
                true,
                false,
            ),
            WindowsOcrStatus::Available {
                language: "ru-RU".to_string(),
            }
        );
        assert_eq!(
            classify_windows_ocr_probe(Ok(Vec::new()), None, true, false),
            WindowsOcrStatus::MissingLanguagePack
        );
        assert_eq!(
            classify_windows_ocr_probe(Ok(Vec::new()), None, true, true),
            WindowsOcrStatus::TesseractFallback
        );
        assert_eq!(
            classify_windows_ocr_probe(Err(REGDB_E_CLASSNOTREG), None, false, false),
            WindowsOcrStatus::RuntimeUnavailable {
                code: "0x80040154".to_string(),
                dll_present: false,
            }
        );
        assert_eq!(
            classify_windows_ocr_probe(Err(REGDB_E_CLASSNOTREG), None, false, true),
            WindowsOcrStatus::TesseractFallback
        );
    }
}
