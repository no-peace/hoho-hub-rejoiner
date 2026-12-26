# Non-Root Android Setup Guide (Phone-Only, No PC)

This guide is for **phone-only, non-root Android users** who do not have a PC.

> **Separate builds note:**
> - **Windows + MuMuPlayer** uses `rejoiner-windows-x86_64-v<version>.exe` (Windows host controller).
> - **Android / Termux CLI** uses `rejoiner-android-aarch64-v<version>` (or `armv7` / `i686` / `x86_64`), a separate Android-only binary.
> - **Android APK** (`android/`) is a separate standalone Android app (`rejoiner-android-apk-v<apk_version>.apk`).
>
> Do **not** run the Termux CLI monitor and the Android APK monitor at the same time on the same Roblox package.

---

## Why plain non-root Termux needs Wireless Debugging on Android 10–15

On modern non-root Android (especially Android 11–15), Android's app sandbox hides other apps' `/proc` entries from untrusted apps like Termux (`pidof` and `ps -A` cannot see `com.roblox.client`). To prevent blind relaunch loops, Rejoiner's local backend refuses to guess when `/proc` visibility is restricted.

You have **two non-root phone-only options**:

1. **Option 1 (Termux + Wireless Debugging):** Best for automatic crash recovery using Android's built-in Wireless Debugging (`adb`) on Android 11–15 — no PC and no root required.
2. **Option 2 (Android Accessibility APK):** Best if you prefer a simple graphical app without Termux and want direct detection of visible disconnect/reconnect popups.

---

## Option 1 — Termux + Wireless Debugging (No PC, No Root, Android 11+)

### Step 1: Install `rejoiner`, `android-tools`, and optional `tesseract` in Termux
1. Install **Termux** (use the F-Droid or GitHub build, not the outdated Play Store version).
2. Inside Termux, install dependencies and Hoho Rejoiner:
   ```bash
   pkg update -y && pkg install -y curl android-tools tesseract
   curl -fsSL https://raw.githubusercontent.com/no-peace/hoho-hub-rejoiner-releases/main/install.sh | bash
   ```
   *(Note: `tesseract` is optional — it enables low-memory disconnect-screen OCR; without it, crash/exit recovery still works.)*
3. Verify the installation:
   ```bash
   rejoiner --version
   ```

### Step 2: Turn on Wireless Debugging on your phone
1. Open **Settings → About phone** and tap **Build number** 7 times until Developer options are unlocked.
2. Go to **Settings → System → Developer options** (on Samsung/MIUI/ColorOS, look under **Additional settings → Developer options**).
3. Connect to Wi-Fi, then turn ON **Wireless debugging**.
4. Tap **Wireless debugging** to open its details screen.

### Step 3: Pair your phone once (use Split Screen!)
1. Put **Settings (Wireless debugging)** and **Termux** in **Split Screen** (or floating window) so the pairing dialog stays open.
2. In Settings, tap **Pair device with pairing code** — note the **IP address & Port** (example: `192.168.1.5:37123`) and the **6-digit Wi-Fi pairing code**.
3. In Termux, run `rejoiner` and open **4. Wireless Debugging Setup (No-Root Phone) → 1. Pair this phone** (or run `rejoiner adb pair 192.168.1.5:37123` directly).
4. Enter the 6-digit code when prompted.

### Step 4: Connect and assign your account
1. Close the pairing popup and look at the **main IP address & Port** shown on the Wireless debugging screen (the port is different from the pairing port).
2. In Termux, open `rejoiner` → **4. Wireless Debugging Setup → 2. Connect to Wireless Debugging**, enter that `IP:PORT`, and confirm assigning it to your saved account.
   - Or via commands:
     ```bash
     rejoiner setup
     rejoiner adb connect 192.168.1.5:41234
     rejoiner target device "Main Phone" 192.168.1.5:41234
     ```
3. Verify everything is green:
   ```bash
   rejoiner doctor
   ```

### Step 5: Start monitoring
```bash
rejoiner start
```
* Optional: run `termux-wake-lock` in Termux and set Termux battery usage to **Unrestricted** so Android does not kill it in the background.
* **After a phone reboot:** Android assigns a new Wireless Debugging port. You do **not** need to pair again — just turn Wireless Debugging on, run option **2. Connect** with the new `IP:PORT`, and start monitoring.

---

## Option 2 — Hoho Rejoiner Android APK (No PC, No Root, No Termux)

1. Install the **Hoho Rejoiner APK** (`com.hohohub.rejoiner`) on your phone and open it.
2. Under **YOUR ROBLOX TARGET**:
   - Keep **Android package** as `com.roblox.client` (or enter your cloned Roblox package).
   - Enter **either** a numeric **Place ID** (for example `2753915549`) **or** a Roblox share/private-server link (not both).
   - Leave **Use root to force-stop Roblox** unchecked.
   - Tap **Save settings**.
3. **Android 13–15 "Restricted settings" unlock (if greyed out):**
   - Open **Settings → Apps → Hoho Rejoiner**.
   - Tap the **3-dot menu (⋮)** in the top-right corner → tap **Allow restricted settings** and authenticate.
4. Return to Hoho Rejoiner and tap **Step 1 · Enable Accessibility**, then enable **Hoho Rejoiner**.
5. Return to the app and tap **Step 2 · Allow Unrestricted Battery** and **Step 3 · Allow Display Over Other Apps** so Android does not pause the service or block background relaunches.
6. Tap **Start monitoring** — the app immediately launches Roblox into your target experience, switches the button to **Stop monitoring**, and watches for disconnects or crashes automatically. (Use **Test rejoin now** anytime for a manual test launch.)
