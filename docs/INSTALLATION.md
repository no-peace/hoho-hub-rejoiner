# Installation and upgrades

## Requirements

- Android device with Termux installed.
- Internet access for package installation and source download.
- At least 700 MB free storage is recommended for a release build.
- The Termux Rust package and native build tools, installed by the installer when needed.

Install Termux and its add-ons from the same distribution source. Do not mix APK signatures from different distribution channels.

## Install

Open Termux and run:

```sh
pkg update
pkg install git
git clone https://github.com/no-peace/hoho-hub-rejoiner.git
cd hoho-hub-rejoiner
bash install.sh
```

The installer checks the environment and architecture, confirms the operation, installs build dependencies through `pkg`, fetches the selected Git ref, compiles a release executable, verifies its version output, and only then swaps the installed binary. If no configuration exists, it offers to launch the first-time setup wizard after installation.

The default source ref is `main`. To install a different branch or tag:

```sh
HOHO_REJOINER_REF=branch-name bash install.sh
```

The installer uses Termux's packaged Rust toolchain. It does not invoke the upstream `rustup` installer. After installing the executable, it runs the device doctor to initialize application directories and save a diagnostic report.

## First run

```sh
rejoiner doctor
rejoiner setup
rejoiner validate
rejoiner start
```

After setup, `rejoiner start` opens the saved-profile picker. Choose the public or private game profile you want Rejoiner to launch and monitor. Use `rejoiner start --target "Profile name"` to skip the picker, or `rejoiner start --all` to monitor every enabled profile. Monitoring runs in the foreground. Press Ctrl+C to stop. From a second Termux session, `rejoiner stop` sends an authenticated shutdown request.

## Optional shell alias

The installer may offer to create a shell alias. This is optional because `$PREFIX/bin` is already on PATH. No shell startup file is changed unless the user explicitly opts in. The installer checks common commands, shell built-ins, aliases, and functions, backs up the selected startup file, and modifies only its managed alias block.

Rerun the installer to change the managed alias. Inspect the resulting shortcut after reloading the shell.

## Upgrade

Run `bash install.sh` again from the checkout. The new executable is built and checked before replacement. The previous binary is backed up under `$PREFIX/share/hoho-rejoiner/`.

`rejoiner update` performs a read-only version check and displays the installer-based upgrade command. It does not replace files by itself.

## Uninstall

```sh
bash uninstall.sh
```

The uninstaller attempts a graceful stop, removes the installed executable and managed alias block, and preserves configuration, logs, and diagnostic reports unless the user separately confirms permanent data deletion.

## Android background behavior

Foreground operation is the supported default. Android and OEM battery managers may stop background processes. Battery-unrestricted settings and a Termux wake lock may improve reliability but cannot guarantee continuous operation. Termux:Boot is optional and not required for normal use.
