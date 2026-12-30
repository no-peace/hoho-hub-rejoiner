<div align="center">
  <img src="assets/hoho_logo.png" alt="Hoho Hub Rejoiner Logo" width="120" />
  <h1>◈ Hoho Rejoiner</h1>
  <p><strong>Automatic Roblox crash, zombie-process, loading-stall, and disconnect recovery for Android &amp; Windows.</strong><br/>Works with any Roblox experience via Place ID, game URL, share link, private-server link, or access code — with built-in game search and verification.</p>

  <p>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases/latest">
      <img src="https://img.shields.io/github/v/release/=for-the-badge&label=RELEASE&color=0EA5E9&labelColor=0A0D14&logo=github&logoColor=38BDF8" alt="Latest Release" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases">
      <img src="https://img.shields.io/github/downloads/no-peace/hoho-hub-rejoiner/total?style=for-the-badge&label=TOTAL%20DOWNLOADS&color=22C55E&labelColor=0A0D14&logo=github&logoColor=4ADE80" alt="Total Downloads" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/stargazers">
      <img src="https://img.shields.io/github/stars/=for-the-badge&label=STARS&color=F59E0B&labelColor=0A0D14&logo=github&logoColor=FBBF24" alt="GitHub Stars" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/network/members">
      <img src="https://img.shields.io/github/forks/=for-the-badge&label=FORKS&color=38BDF8&labelColor=0A0D14" alt="GitHub Forks" />
    </a>
  </p>

  <p>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases/latest">
      <img src="https://img.shields.io/github/downloads/no-peace/hoho-hub-rejoiner/latest/total?style=flat-square&label=Latest%20Downloads&color=0EA5E9&labelColor=111622" alt="Latest Release Downloads" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/commits/main">
      <img src="https://img.shields.io/github/last-commit/=flat-square&label=Last%20Commit&color=38BDF8&labelColor=111622" alt="Last Commit" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/issues">
      <img src="https://img.shields.io/github/issues/=flat-square&label=Issues&color=F59E0B&labelColor=111622" alt="Open Issues" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/badge/License-MITNC--1.0-22C55E?style=flat-square&labelColor=111622" alt="License MITNC-1.0" />
    </a>
    <img src="https://img.shields.io/badge/Platforms-Windows%20%C2%B7%20Android%20APK%20%C2%B7%20Termux-0EA5E9?style=flat-square&labelColor=111622" alt="Platforms" />
  </p>
</div>

- **Latest Release:** [`v0.2.0`](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest) — Rust CLI `v0.2.0` (Windows + Android/Termux) & Android APK `v0.6.14`
- **License:** [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)
- **No compiler needed:** Prebuilt binaries and the signed Android APK are ready on the [Releases page](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest).

---

## Which Version Should I Use?

| Type | Best For | Requirements | Download / Install |
| :--- | :--- | :--- | :--- |
| **1. Android App (APK)** | Phone-only users — easiest setup, no PC or terminal | Android 7.0+ (Android 11+ for screen OCR), no root needed | `rejoiner-android-apk-v0.6.14.apk` from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest) |
| **2. Windows PC + MuMuPlayer** | Running 1 or more Roblox accounts on PC | Windows 10/11 x64 + MuMuPlayer (or ADB device) | PowerShell one-liner or `rejoiner-windows-x86_64-v0.2.0.exe` |
| **3. Android Termux (Non-Root)** | Low-RAM phone CLI without root | Termux + Android 11–15 Wireless Debugging (`android-tools`, optional `tesseract`) | Termux one-liner (`install.sh`) |
| **4. Android Termux (Rooted)** | Rooted phones or rooted emulators (no reboot reconnects) | Termux + root manager (`su`, optional `tesseract`) | Termux one-liner (`install.sh`) |

### What Each Type Gives You (At a Glance)

- **APK vs. CLI:** The **Android APK** gives you a graphical UI, built-in Roblox game search, draggable floating status HUD, and bundled ML Kit OCR (no Tesseract needed) for one Roblox package. The **Rust CLI** gives you ultra-low RAM (~30–35 MB), multi-account `start --all` (multiple MuMu VMs, ADB devices, or cloned packages), and full terminal/script control.
- **Non-Root vs. Root:**
  - **APK:** Non-root only (automated **App Info → Force stop → OK** + Android 11+ ML Kit OCR, zero `libsu` or root dependencies).
  - **Termux CLI:** Non-root uses **Wireless Debugging** (requires Wi-Fi and reconnecting to the new port after a phone reboot). **Rooted Termux** skips Wireless Debugging and Wi-Fi entirely, survives reboots with zero setup, and bypasses Android 11–15 background launch blocks cleanly.
  - **Windows + MuMuPlayer:** Never needs Magisk or Termux `su` — recovers directly via host ADB `am force-stop` and native Windows OCR.

Full side-by-side comparison: **[Runtime Modes & Feature Comparison](docs/MODES.md)**

> **Important:** Do **not** run the Android APK monitor and the Termux CLI monitor at the same time on the same Roblox package.

---

## Quick Setup

Full step-by-step walkthroughs are in **[Installation & Setup Guide](docs/INSTALLATION.md)**.

### 1. Android App (APK) — No PC, No Root, No Termux

1. Download and install **`rejoiner-android-apk-v0.6.14.apk`** from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest).
2. Open **Hoho Rejoiner**, keep Android package `com.roblox.client` (or enter your cloned Roblox package), and search for a game or enter a **Place ID** / Roblox game / share / private-server link.
3. Pick a **Speed & Timing** preset (**Fast**, **Balanced**, or **Low RAM**), keep **Show on-screen status HUD** checked, and tap **Save settings**.
4. Complete the 3 permission steps shown in the app:
   - **Step 1 · Enable Accessibility** (Android 13–15 *"Restricted setting"* unlock: **Settings → Apps → Hoho Rejoiner → ⋮ → Allow restricted settings**, then enable Accessibility).
   - **Step 2 · Allow Unrestricted Battery**.
   - **Step 3 · Allow Display Over Other Apps** (powers the draggable HUD and Android 10–15 background relaunches).
5. Tap **Start monitoring** — Roblox opens immediately into your target experience with the floating status HUD and active notification (both clear immediately on Stop).

Full details: [Android APK Guide](android/README.md)

### 2. Windows PC + MuMuPlayer

Install in **PowerShell** (SHA-256 verified, installs to `%LOCALAPPDATA%\Programs\HohoRejoiner` and updates `PATH`):

```powershell
irm https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install-windows.ps1 | iex
```

*(Or download **`rejoiner-windows-x86_64-v0.2.0.exe`** directly from [Releases](https://github.com/no-peace/hoho-hub-rejoiner/releases/latest).)*

Close and reopen PowerShell, sign into Roblox manually inside each MuMu VM, then run:

```powershell
rejoiner setup
rejoiner mumu list
rejoiner target mumu "Account 1" 0
rejoiner doctor
rejoiner start --all
```

- Automatically discovers live MuMu ADB endpoints (never guesses ports), connects VMs asynchronously so one booting/stalled VM never freezes others, and **automatically reopens a MuMu VM + relaunches Roblox** if the VM itself crashes or is closed mid-session (`mumu_auto_start: true`).
- Uses OS-level Android ActivityManager/WindowManager display checks (catching zombie/backgrounded crashes even when OCR is off) plus native Windows OCR (`Windows.Media.Ocr` with a 2× dark-modal retry pass and optional Tesseract fallback) to detect disconnect, network-error, Home-screen, kick, and ban screens.

Full details: [MuMu Windows Controller](docs/MUMU-WINDOWS-CONTROLLER.md)

### 3. Android Phone (Non-Root) — Termux + Wireless Debugging

Install **Termux** from F-Droid or GitHub (avoid the outdated Play Store build), then run:

```bash
pkg update -y && pkg install -y curl android-tools tesseract
curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
```

*(Note: `tesseract` is optional — it enables in-game disconnect-screen OCR; without it, crash/exit recovery still works.)*

Enable **Developer options → Wireless debugging**, open **Settings** and **Termux** in **Split Screen**, pair once, then connect using the main port:

```bash
rejoiner adb pair IP:PAIR_PORT
rejoiner setup
rejoiner adb connect IP:MAIN_PORT
rejoiner target device "Main Phone" IP:MAIN_PORT
rejoiner doctor
rejoiner start
```

Full walkthrough (including reconnecting after a phone reboot): [Non-Root Android Guide](docs/NON-ROOT-ANDROID-GUIDE.md)

### 4. Android Phone (Rooted) — Termux CLI

Install **Termux** (F-Droid or GitHub build), then run:

```bash
pkg update -y && pkg install -y curl tesseract
curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner/main/install.sh | bash
rejoiner setup
rejoiner doctor
rejoiner start
```

Grant root when your root manager prompts. No Wireless Debugging or post-reboot ADB reconnect is required.

---

## Key Features

- **Full Crash, Zombie-Process, Loading-Stall, Home-Screen & Disconnect Recovery:** Detects hard crashes/exits, OS-level zombie/backgrounded crashes (via Android `dumpsys` ActivityManager/WindowManager display checks — even when OCR is disabled, with fail-closed guards for transient Android Settings/system dialogs), 90s loading-screen stalls, Home/Charts/Roblox-VNG drops (2-scan auto-rejoin), and in-game disconnect modals (Error Codes `256`, `257`, `260–262`, `264`, `266`, `268–279`, `291–292`, `517`, `529`, `769`, `772`, `1026`, `"lost connection due to"`, and network errors) via on-device OCR (with a Windows dark-modal 2× inverted retry pass and optional center-crop), then cleanly force-stops and relaunches fresh.
- **Automatic MuMu VM Reopen & Auto-Restart (Windows):** If a MuMuPlayer VM crashes or is closed mid-session, Rejoiner automatically reopens the VM in the background (`◌ REOPENING VM` in the HUD + Discord alert, retrying every 30s if needed) and launches Roblox immediately once Android finishes booting. Also auto-restarts a stuck VM after 3 consecutive launch failures (max 1 per 30 minutes).
- **Rolling Safety Limits:** Stops monitoring a target automatically on an explicit ban (Error `267`/`600`), **3 kicks in 10 minutes**, or **>5 automatic recoveries in 15 minutes** — logging the reason and sending an async Discord webhook alert if configured.
- **Built-In Game Search & Verification:** Search Roblox experiences by name or verify any numeric Place ID (live title + player count) directly in the CLI (`rejoiner search` / `rejoiner verify`) or Android app.
- **Floating Status HUD (APK):** Lightweight native HUD (`~1–2 MB RAM`) with live status badge, shared event log, **Minimize**, and **Stop**.
- **Speed Presets:** Switch between **Fast**, **Balanced**, and **Conservative / Low RAM** anytime (`rejoiner config speed <preset>` or one-tap buttons in the APK).
- **SHA-256 Verified Auto-Updates:** `rejoiner update` (CLI) and in-app GitHub Releases updater (APK) verify SHA-256 against `SHA256SUMS.txt`. The APK also silently syncs `updates/rules.json` for new Roblox error screens without reinstalling.
- **Clean Uninstall:** `rejoiner uninstall` removes the binary, config/logs/state, and PATH/alias entries cleanly on Windows and Termux.

---

## CLI Command Reference

<details>
<summary><strong>Click to view all CLI commands</strong></summary>

| Command | Purpose |
| :--- | :--- |
| `rejoiner` | Open the interactive menu |
| `rejoiner setup` | Guided profile and destination setup |
| `rejoiner start` / `start --target NAME` / `start --all` | Start monitoring one or all enabled profiles |
| `rejoiner stop` / `rejoiner restart` | Stop or restart the active monitor |
| `rejoiner status` (`--json`) | Show live monitor status |
| `rejoiner config show` / `validate` | Inspect or validate saved configuration |
| `rejoiner config speed <fast\|balanced\|conservative>` | Apply a speed preset (or custom timing flags) |
| `rejoiner config ocr --engine <auto\|windows\|tesseract\|off> --region <full\|center>` | Configure OCR engine, center modal-only crop, or Windows Tesseract fallback (`--install-fallback`) |
| `rejoiner search <query>` | Search Roblox experiences by name (public API + offline fallback) |
| `rejoiner verify <place_id>` | Verify a Place ID and show its title & live player count |
| `rejoiner target list` / `add` / `remove` / `enable` / `disable` | Manage account profiles |
| `rejoiner target mumu NAME VM_INDEX` | Assign a MuMu VM (Windows) |
| `rejoiner target device NAME SERIAL` | Assign an ADB / Wireless Debugging endpoint |
| `rejoiner mumu list` / `start` / `stop` / `endpoints` | Manage MuMuPlayer VMs (Windows) |
| `rejoiner adb list` / `pair` / `connect` | Manage ADB / Wireless Debugging devices |
| `rejoiner login status TARGET` | Read-only screen state check on a running device |
| `rejoiner test TARGET` | Send one manual Roblox launch request |
| `rejoiner doctor` | Check device, ADB, OCR, and package readiness |
| `rejoiner guide` | Print built-in setup guides in the terminal |
| `rejoiner logs` / `paths` | View recent logs or print local storage paths |
| `rejoiner update` | Check and install SHA-256 verified stable releases |
| `rejoiner uninstall` | Cleanly remove Hoho Rejoiner from the device |

</details>

---

## Privacy & Safety Boundaries

- **Manual sign-in only:** Hoho Rejoiner never asks for, stores, or types Roblox passwords, cookies, or 2FA codes, and never bypasses CAPTCHAs or runs anti-AFK/gameplay macros.
- **Strictly on-device OCR:** Screenshots and OCR text are processed locally in memory and discarded immediately — nothing is uploaded. Rooted Termux verifies Roblox is foreground before capturing so unrelated apps are never scanned.
- **Private local config** (`rejoiner paths` prints exact locations):
  - Termux: `$HOME/.config/hoho-rejoiner/config.json`
  - Windows: `%APPDATA%\hoho-rejoiner\config.json`
  - Keep `config.json` private (it may contain private-server links or a Discord webhook URL).

---

## Live Telemetry &amp; Growth

<div align="center">
  <p>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases">
      <img src="https://img.shields.io/github/downloads/no-peace/hoho-hub-rejoiner/total?style=for-the-badge&label=ALL-TIME%20DOWNLOADS&color=22C55E&labelColor=0A0D14" alt="All-Time Downloads" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/releases/latest">
      <img src="https://img.shields.io/github/downloads/no-peace/hoho-hub-rejoiner/latest/total?style=for-the-badge&label=LATEST%20RELEASE&color=0EA5E9&labelColor=0A0D14" alt="Latest Release Downloads" />
    </a>
    <a href="https://github.com/no-peace/hoho-hub-rejoiner/watchers">
      <img src="https://img.shields.io/github/watchers/=for-the-badge&label=WATCHERS&color=38BDF8&labelColor=0A0D14" alt="Watchers" />
    </a>
    <img src="https://img.shields.io/github/repo-size/=for-the-badge&label=REPO%20SIZE&color=64748B&labelColor=0A0D14" alt="Repo Size" />
  </p>

  <a href="https://star-history.com/#no-peace/hoho-hub-rejoiner&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=no-peace/hoho-hub-rejoiner&type=Date&theme=dark" />
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=no-peace/hoho-hub-rejoiner&type=Date" />
      <img alt="Star History Chart" src="https://api.star-history.com/svg?repos=no-peace/hoho-hub-rejoiner&type=Date&theme=dark" width="760" />
    </picture>
  </a>

  <br/>

  <a href="https://github.com/no-peace/hoho-hub-rejoiner/graphs/commit-activity">
    <img src="https://github-readme-activity-graph.vercel.app/graph?username=no-peace&repo=hoho-hub-rejoiner&bg_color=0A0D14&color=94A3B8&line=0EA5E9&point=22C55E&area=true&area_color=0EA5E9&title_color=38BDF8&border_color=223047&custom_title=Hoho%20Rejoiner%20%C2%B7%20Live%20Commit%20Activity" alt="Live Commit Activity Graph" width="760" />
  </a>
</div>

---

## Documentation

| Guide | What It Covers |
| :--- | :--- |
| [Installation & Setup Guide](docs/INSTALLATION.md) | Full setup instructions for all 4 runtime types |
| [Runtime Modes & Feature Comparison](docs/MODES.md) | CLI vs. APK, Non-Root vs. Root, and recovery policies |
| [Android APK Guide](android/README.md) | Standalone APK setup, floating HUD, OCR, and auto-updates |
| [Non-Root Android Guide](docs/NON-ROOT-ANDROID-GUIDE.md) | Phone-only Wireless Debugging & APK walkthrough |
| [MuMu Windows Controller](docs/MUMU-WINDOWS-CONTROLLER.md) | Multi-instance MuMuPlayer setup, commands, and ADB details |
| [Configuration Reference](docs/CONFIGURATION.md) | Profiles, speed presets, device assignments, and webhooks |
| [Troubleshooting](docs/TROUBLESHOOTING.md) | Fixes for Android 13–15, Termux, Windows, and MuMu issues |
| [Architecture](docs/ARCHITECTURE.md) & [Storage](docs/STORAGE.md) | Module map, runtime topology, and file locations |
| [Security](docs/SECURITY.md), [Development](docs/DEVELOPMENT.md) & [Releasing](docs/RELEASING.md) | Security boundaries, local builds, and release signing |
| [Changelog](CHANGELOG.md) | Release history |

---

## Build & Verify Locally

Requirements: Rust 1.88+ (Windows host or Termux Rust toolchain) and WSL + JDK 17 / Android SDK 34 for the APK.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
bash -n install.sh uninstall.sh scripts/build-android-wsl.sh scripts/build-apk-wsl.sh
```

Build the Android APK via WSL:

```sh
bash scripts/build-apk-wsl.sh dist/apk
```

## License

```text
MIT + NO CLAUDE License (MITNC-1.0)
SPDX-License-Identifier: LicenseRef-MITNC-1.0

Copyright (c) 2026 no-peace

Permission is hereby granted, free of charge, to any person or entity —
EXCEPT any Excluded Party defined below — obtaining a copy of this
software, source code, research, prose, documentation, benchmarks,
datasets, weights, configurations, and associated files (the "Work"),
to deal in the Work without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Work, and to permit persons to whom the Work
is furnished to do so, subject to the following conditions:

1. NOTICE AND FLOW-DOWN.
   The above copyright notice, this permission notice, and Section 2
   (NO CLAUDE EXCLUSION) shall be included in all copies or substantial
   portions of the Work. Any redistribution, sublicense, or derivative
   work (including trained weights, datasets, or benchmarks derived from
   the Work) must remain subject to Section 2. Any purported license or
   sublicense to an Excluded Party is void.

2. NO CLAUDE EXCLUSION AND RESERVATION OF RIGHTS.
   This Section 2 is a limitation on the scope of the license grant and
   an express reservation of all rights against Excluded Parties,
   including an express machine-readable and contractual opt-out from
   text and data mining (including under Article 4(3) of EU Directive
   2019/790 and equivalent laws worldwide). No license, permission, or
   right of any kind under copyright, patent, or otherwise is granted
   to any Excluded Party.

   (a) "Excluded Party" means:
       (i)   Anthropic, PBC, its successors and assigns, and any entity
             that controls, is controlled by, or is under common control
             with Anthropic, PBC ("Affiliate", where "control" means
             ownership of more than 50% of voting interests or the direct
             power to direct management or policies);
       (ii)  any officer, director, employee, contractor, or agent when
             acting for, on behalf of, or at the direction of Anthropic,
             PBC or its Affiliates; and
       (iii) any crawler, scraper, training pipeline, evaluation harness,
             model, product, service, or automated system owned, operated,
             or controlled by Anthropic, PBC or its Affiliates (including
             without limitation Claude, Claude Code, ClaudeBot,
             Claude-Web, Claude-User, Claude-SearchBot, anthropic-ai, and
             any successor or internal research model) to the extent
             operating for the benefit of Anthropic, PBC or its Affiliates.

   (b) Excluded Uses. All rights are reserved against any Excluded Party
       with respect to accessing, copying, crawling, scraping, indexing,
       ingesting, training on, pretraining on, post-training on,
       fine-tuning on, reinforcing on, distilling from, evaluating on,
       benchmarking on, generating synthetic data from, modifying,
       distributing, or otherwise using the Work — in whole or in part,
       whether source code, research, prose, documentation, benchmarks,
       datasets, weights, prompts, configurations, or any other material
       — for any purpose whatsoever, including model training, algorithmic
       or compute-multiplier research, safety or alignment evaluation,
       commercial products, or internal research.

   (c) No Pass-Through; Independent Users. No licensee may sublicense,
       transfer, sell, or knowingly provide the Work (or any derivative
       work, dataset, or weights derived from it) to an Excluded Party.
       Merely hosting or publishing the Work on a public repository or
       website does not breach this section. Nothing in Section 2
       restricts independent third-party licensees from using the Work
       with their own chosen tools or services for their own non-Anthropic
       purposes; however, such use grants no license or right of any kind
       to Anthropic, PBC or its Affiliates to retain, train on, evaluate
       on, distill from, or otherwise use the Work.

   (d) Termination and Severability. Any violation of Section 2
       automatically terminates the breaching party's rights under this
       license without affecting the rights of compliant downstream
       recipients. A non-Excluded licensee who cures an unintentional
       breach within 30 days of written notice has its rights reinstated.
       If any part of Section 2 is held unenforceable, no license or right
       is granted to any Excluded Party to the maximum extent permitted by
       law, and all remaining provisions remain in full effect.

3. DISCLAIMER.
   THE WORK IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
   OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
   MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
   IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
   CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
   TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE WORK
   OR THE USE OR OTHER DEALINGS IN THE WORK.
```
