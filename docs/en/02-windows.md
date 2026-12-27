# 02 · Windows execution paths from Setup to uninstall

[Overview](README.md) · [Build and artifacts](01-pack.md) · [SDK and updates](03-update.md)

This chapter follows the Windows EXE path in Velopack preview 1.3.39-g8d2844f and mentions MSI where it changes control flow. R denotes the installation root. P denotes the package directory selected by the locator. Examples come from the [local experiments](06-lab.md). We distinguish source observations from measured results.

## 1. Which process launches which?

```mermaid
sequenceDiagram
  participant S as Setup.exe
  participant D as Install directory
  participant W as Windows Shell
  participant A as Main app
  participant U as Update.exe
  S->>S: Map self and read embedded Full nuspec
  S->>S: Check dependencies, space, OS, CPU and overwrite
  S->>D: Write Update, optional Stub, package and current
  S->>W: Create requested shortcuts
  S->>A: --veloapp-install 1.0.1
  A-->>S: Exit promptly
  S->>W: Register uninstall under HKCU
  opt Interactive installation
    S->>A: VELOPACK_FIRSTRUN=true
  end
  W->>A: New shortcuts target the main app in current
  Note over U,A: Root Stub can also invoke Update.exe start
  A->>U: apply --waitPid ... --package ...
  U->>D: Extract to temporary directory and switch current
  U->>A: VELOPACK_RESTART=true if restarting
```

By default three PE binaries handle installation and maintenance. Setup runs once, Update stays outside the application tree and Stub forwards launch arguments. The SDK in the main app handles fast hooks and update checks. All four components may have different versions. Protocol changes must accommodate older callers. Entry points are in [setup.rs L100–206](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L100-L206) · [stub.rs L19–54](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/stub.rs#L19-L54) · [update.rs L20–73](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L20-L73) · [VelopackApp.cs L172–252](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L172-L252).

### xdialog 4.1.2 selection between Fluent and Win32 TaskDialog

On Windows 10 and 11, Setup and Update **prefer custom-drawn Fluent dialogs** through xdialog 4.1.2. Two fallback mechanisms operate at different levels. Direct2D can render Fluent in software without hardware acceleration. Failure to establish the event loop, window or first frame can switch the dialog backend to Win32 TaskDialog.

**Where does DX11 fit?** The label “DX11 TaskDialog” suggests a call to `D3D11CreateDevice` or a Feature Level 11 check. This version creates an `ID2D1HwndRenderTarget` and obtains an `ID2D1DeviceContext`. xdialog draws layout and controls in the style of WinUI 3 ContentDialog and uses DirectWrite for text. The system `TaskDialogIndirect` call belongs to another backend. A separate DX11 requirement in flup could exclude working software rendering. [Drawing interfaces](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/mod.rs#L1-L45) · [Window target](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L1-L55) · [Microsoft on HWND render targets](https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1factory-createhwndrendertarget%28constd2d1_render_target_properties_constd2d1_hwnd_render_target_properties_id2d1hwndrendertarget%29)

| Condition | Backend | What follows |
|---|---|---|
| Windows 10/11, default Auto, hardware available | Custom Fluent on a default Direct2D target | System theme and accent |
| Auto over Remote Desktop, in a VM or without acceleration | Still tries Fluent, allowing Direct2D software rendering | Native dialog if initialization or first display fails |
| Auto cannot establish an event loop | Install Win32 TaskDialogManager | Application thread continues |
| Auto fails on text system, window, surface or first frame | Preserve the request and callback and forward to Win32 | New messages and progress dialogs use Win32 for the session |
| Before Windows 10 or version query fails, Auto | Direct Win32 | Skip Fluent |
| Explicit Fluent | Custom drawing with automatic fallback disabled | Window creation errors reach the caller |
| MSI EarlyBootstrap | Call init_win32_direct | This custom action uses Win32 directly. Other MSI UI can have a separate implementation. |

**From entry to first frame**

1. The preview moves from xdialog 3.1.9 to 4.1.2. `Cargo.toml` enables `win32-direct` and `Cargo.lock` pins the resolved version. The feature exposes direct calls. Setup and Update still use `XDialogBuilder::new().run_result(real_main)`. Defaults are Auto and SystemDefault. The main thread serves the event loop while a worker runs application logic. [Dependency](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/Cargo.toml#L70-L76) · [Lockfile](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/Cargo.lock#L5998-L6002) · [Setup](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L60-L70) · [Update](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L135-L145) · [Builder](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/builder.rs#L3-L48)
2. `resolve_here` uses a cached OS major version from `RtlGetVersion`. Version 10 or later selects `(Fluent, true)` under Auto. The boolean permits fallback. Explicit Fluent sets it to false. Check the diagnostic variable `XDIALOG_BACKEND` for machine-specific differences. [OS version](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/platform_win.rs#L97-L110) · [Routing and event loop failure](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/mod.rs#L32-L120)
3. `Runtime::show → try_show` handles the window and first frame. The request stays intact until opening succeeds. Under Auto, an error or caught panic during construction switches the session to Win32 and resubmits the request. After display, `present_retrying` handles device loss by dropping resources, rebuilding the render target and trying once more. The first-display fallback guarantee has limited scope. [First-frame contract](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L1-L19) · [Backend switch](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L299-L345) · [Device recreation](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/draw/d2d/window.rs#L45-L81)
4. The Win32 backend creates a separate thread for the dialog and resolves Common Controls v6 `TaskDialogIndirect`, activating a v6 context as needed. Its errors must also reach the caller. [TaskDialog manager](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L1-L46) · [Activation and lookup](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L232-L272) · [System call](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/win32.rs#L350-L397)

**Which windows use this path?**

- `l18n` maps title, main instruction, body, icon and buttons to `XDialogOptions`. Messages use `show_message` and progress uses `show_progress_ex`. Silent progress and failed progress-window creation both yield Noop. A missing progress window alone tells us little about installation success. [Message API](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/dialogs.rs#L24-L57) · [Progress API](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/progress.rs#L67-L101)
- Without a splash image Setup uses xdialog progress. With one it calls `SplashWindow::run`. MSI `EarlyBootstrap` initializes Win32 directly inside the WiX DLL. The preview reconstructs an ICO from icon group 1 and RT_ICON resources in Setup or Update itself for common dialogs. [Progress routing](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/splash.rs#L53-L82) · [MSI entry](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/wix-dll/src/lib.rs#L51-L60) · [App icon](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/app_icon.rs#L8-L79)
- Custom controls read the system palette. Without it, dark mode uses blue L2 `#4CC2FF` on a `#202020` base and light mode uses D1 `#0067C0`. The interactive handbook uses the same dark defaults and simulates routing in the browser without probing the local graphics device. [Fluent palette](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L18-L24) · [Selection and blending](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/tokens.rs#L78-L138)

**Recommendation for flup.** Model messages, confirmations and progress with a common request. Resubmit only the UI request on backend changes. Never replay the installation transaction. Preserve button callbacks and progress until the first frame is confirmed. Reuse the request ID to prevent double confirmation. Log backend, failure stage, error code and whether the first frame appeared. [Upstream fault injection](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/tests/fallback.rs#L1-L80)

## 2. From the PE to the package

1. `main → real_main → main_inner` runs inside the dialog infrastructure. Normal return maps to exit code 0 and errors to 1. `--silent` suppresses dialogs. Options also include `--verbose`, `--log` and `--installto`. After `--` the preview explicitly parses app arguments as OsString. Debug builds add options. Setup first checks Windows 7 SP1 separately from the application's minimum version. [setup.rs L60–188](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L60-L188)
2. `header_offset_and_length` reads the static offset and length. A release build opens and maps its running EXE and passes the specified range to `load_bundle_from_memory`, avoiding a second ZIP on disk. The fields isolate the payload before the signature. “Bundle signature” here means the magic marker. [setup.rs L19–58](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L19-L58) · [setup.rs L189–210](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L189-L210) · [bundle.rs L39–90](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L39-L90)
3. Setup can read a channel tag from the PE certificate table. It uses the fifth PE32/PE32+ data directory entry and walks certificates by length with eight-byte alignment. This metadata read establishes no publisher trust. Installation attempts to patch **the on-disk** `current\sq.version` before hooks and first launch. Failure produces a warning. The copied Full retains its original bytes. [setup.rs L211–299](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/setup.rs#L211-L299) · [install.rs L215–231](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L215-L231)
4. `BundleZip.read_manifest` takes identity and entry from the nuspec. It requires a nonempty ID, version other than 0.0.0 and, on Windows, nonempty mainExe. Title defaults to ID. Inspect `id/version/title/authors/mainExe`, `machineArchitecture`, `osMinVersion`, `runtimeDependencies`, `channel` and `shortcutLocations/shortcutAumid`. Keep root identity, display title and actual executable filename distinct. [bundle.rs L201–219](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L201-L219) · [bundle.rs L443–525](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L443-L525)

## 3. Why installation check order matters

| Order | Source behavior | Observable outcome |
|---|---|---|
| 1 | Handle runtime dependencies first | System components may already be installed when a later disk check fails |
| 2 | Create the supplied directory or `LocalAppData\{id}` | Failure can leave an empty directory |
| 3 | Compare `compressed + extracted + 50,000,000` bytes with total free space from `GetDiskFreeSpaceExW` | Low-space rejection requires a successful API call. The estimate excludes some filesystem costs. |
| 4 | Check app minimum OS, then CPU | Missing values skip their respective checks |
| 5 | A nonempty directory without `.dead` triggers overwrite handling and installed-version detection | Cancellation returns Ok. Exit status alone cannot prove installation. |
| 6 | On approval, stop processes under the root, rename the whole root, recreate it empty, build the locator and lock | The lock starts after the rename, leaving earlier steps outside its scope |

See [util_common.rs L65–73](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L65-L73) for directory emptiness and [install.rs L16–128](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L16-L128) · [bundle.rs L79–93](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L79-L93) for the checks. An x86 host accepts x86. An x64 host accepts x86 and x64. ARM64 accepts x86 and ARM64 plus x64 if the Windows 11 predicate succeeds. Unknown host or target architectures pass this function. Read version conversion alongside the comparison flags. The helper sets a build value and condition but omits `VER_BUILDNUMBER` from the type flags. [util.rs L258–327](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L258-L327) · [util.rs L341–370](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L341-L370)

The preview adds Windows 7 import compatibility to bundled x86/x64 installers and maintenance tools. Application runtime compatibility needs its own check. [Compatibility scope](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/win7-shims/src/lib.rs#L1-L25)

### Runtime installation falls outside app rollback

- Trim the comma-separated tokens. Resolve WebView2, predefined .NET Framework versions, VC++ and parseable modern .NET identifiers. Unmatched tokens drop out of detection. Each type implements `is_installed / get_download_url / get_exe_name / install`. Framework reads registry Release, VC++ queries installed programs and modern .NET scans architecture- and runtime-specific directories for matching major/minor with a sufficient build. [runtimes.rs L109–165](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L109-L165) · [runtimes.rs L197–246](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L197-L246) · [runtimes.rs L459–484](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L459-L484) · [runtimes.rs L559–622](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L559-L622)
- Prompt once for missing components, then download and run them individually. A matching filename in the user's Downloads folder skips the download. Generic installers use `/norestart` plus `/q` for silent mode or `/passive /showrmui` interactively. Default results are success for 0 and 1638, reboot for 3010 and errors for 1602, 1618 and 5100. Individual runtimes can override these rules. [prerequisite.rs L12–74](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/prerequisite.rs#L12-L74) · [runtimes.rs L83–107](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/runtimes.rs#L83-L107)
- Cancellation or a reboot requirement can yield `Ok(false)`. Setup converts this to `Ok(())` while apply reports an error. Automated deployments should recheck installed state. For flup use separate reboot, cancellation and failure codes, revalidate a private dependency cache and leave the active version untouched on failure. [install.rs L28–36](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L28-L36) · [apply_windows_impl.rs L124–141](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L124-L141)

## 4. Where Full files land

```text
%LOCALAPPDATA%\FlupProbe\                 R
  FlupProbe.exe                           root Stub from FlupProbe_ExecutionStub.exe
  Update.exe                              from lib/app/Squirrel.exe
  current\
    Probe.exe                             manifest mainExe
    Probe.dll, Velopack.dll, other app resources
    sq.version                            installed XML
  packages\                               P by default
    FlupProbe-1.0.1-full.nupkg            original embedded package
    .velopack_lock                        handle indicates ownership
    .betaId                               created by SDK as needed
    VelopackTemp\tmp_<random>\            apply staging and backup
```

- [locator.rs L194–239](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L194-L239) · [locator.rs L337–389](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L337-L389) centralize paths. `get_ideal_local_nupkg_path` rebuilds the local package filename from ID and version. By default packages and current are siblings. A normal switch leaves the root containing Update.exe in place.
- `install_impl` extracts the entry ending in Squirrel.exe separately as Update.exe. It processes all Stubs by suffix, removes `_ExecutionStub` and places them at the root, warning on extraction failure. It creates P, copies the complete original package and extracts the app. Progress reports 5, 10, extraction mapped to 10–90, then 100. **Uninstall registration follows 100.** [install.rs L189–257](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L189-L257) · [bundle.rs L273–298](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L273-L298)
- For older packages Windows first writes the nuspec to `sq.version`. Generic extraction strips `lib/<one directory>/` and skips directories, selected updater and Stubs. Modern `lib/app/sq.version` also passes through normal extraction. Link descriptors wait until targets exist. [bundle.rs L300–395](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L300-L395)
- After extraction Setup checks the main executable, creates shortcuts, runs the install hook and registers uninstall. Interactive installation launches the app with original arguments and a first-run environment flag. Silent installs still run the install hook. [install.rs L225–256](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L225-L256)

The preview's `--noStub` leaves Update.exe and the app entry in place. Extraction now distinguishes a missing nuspec from a failed sq.version write, preserving the original error for denied access or a busy file. [Optional launcher](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L106-L119) · [Write errors](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/bundle.rs#L313-L325)

### Rollback limits during overwrite

The old root moves aside via `with_extension(random_string(16))`. After `install_impl` succeeds, Setup tries to delete the old root. On error, if a backup exists, it attempts to stop new processes, remove the new root and rename the old one back. It ignores recovery errors. Early returns while recreating the directory or locking between rename and `install_impl` escape this handler. A fresh installation has no old root. Registry entries, shortcuts and third-party runtimes have no shared undo transaction. Termination skips end-of-function recovery. [install.rs L103–168](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L103-L168)

## 5. Location, locks and write access

| Caller | Discovery | Pitfall |
|---|---|---|
| .NET app | Check Update.exe one level up and adjacent sq.version. Also handle legacy app-version and nesting under current. | A publish directory normally lacks installation identity. AssemblyVersion cannot identify the installation. |
| Native Update | Locate via its own path, explicit root or app context | rootDir and packageDir can differ. Preserve explicit arguments across elevation. |
| Normal update | Use P under writable R, otherwise packages and Update.exe can fall back to per-user LocalAppData | P and R can span volumes, so renaming staging from P into R can fail |
| Portable / MSI | Root markers `.portable` and `.msi-installed` | Portable skips some Shell integration. MSI owns its uninstall path. |

See [WindowsVelopackLocator.cs L59–162](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L59-L162) · [locator.rs L133–184](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L133-L184) · [locator.rs L380–472](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L380-L472) · [update.rs L166–187](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L166-L187). Check `%LOCALAPPDATA%\velopack\velopack_{id}.log` by default and the generic log before identity resolution. Native logging also has a temp fallback. [logging.rs L56–80](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/logging.rs#L56-L80) · [WindowsVelopackLocator.cs L164–176](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L164-L176)

.NET downloads open `P\.velopack_lock` with `FileShare.None` and take a file lock. Rust opens it exclusively using `share_mode(0)`. Handle lifetime determines ownership. The file can persist while idle. Download, installation and apply have separate scopes with a gap between download and apply. Ordinary launch and uninstall require separate analysis. [UpdateManager.cs L533–545](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L533-L545) · [LockFile.cs L118–135](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/LockFile.cs#L118-L135) · [lockfile.rs L110–131](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/lockfile.rs#L110-L131) · [locator.rs L349–356](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/locator.rs#L349-L356)

## 6. Shell, application and maintenance tools

### Two launch paths

1. A new lnk targets `R\current\<mainExe>` for both executable and icon, uses current as working directory and sets AppUserModelID. New locations come from `next_locations - prev_locations` to respect user deletions. The updater scans existing links, repairs broken targets, synchronizes icons and AUMIDs and selects rename candidates on title changes. [shortcuts.rs L81–184](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/shortcuts.rs#L81-L184) · [shortcuts.rs L196–242](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/shortcuts.rs#L196-L242)
2. With Stub, users can run `R\<PackTitle or PackId>.exe`. The launcher [prefers PackTitle and falls back to PackId](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/vpk/Velopack.Packaging.Windows/Commands/WindowsPackCommandRunner.cs#L409-L414). Stub finds adjacent Update.exe, forwards `start -- <original arguments>`, permits foreground activation and exits. Update tries discovery, can read the local Full manifest on failure and migrates legacy app-* directories with PostOnly hooks. For a normal installation it spawns the main or explicit executable with current as cwd. [stub.rs L19–54](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/stub.rs#L19-L54) · [start_windows_impl.rs L61–133](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/start_windows_impl.rs#L61-L133) · [start_windows_impl.rs L136–174](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/start_windows_impl.rs#L136-L174)

The [official Windows guide](https://docs.velopack.io/packaging/operating-systems/windows) describes a stable root entry. Check the actual lnk target when a shortcut bypasses Stub. For recovery on every managed launch, flup should point all managed entries at its stable Launcher.

### Hooks run short-lived application processes

| Event | Arguments or environment | Version and timeout | Failure or effect |
|---|---|---|---|
| Install | `--veloapp-install <v>` | New, 30 seconds | Warn and continue |
| Before update | `--veloapp-obsolete <v>` | Old, 15 seconds | Caller ignores result |
| After update | `--veloapp-updated <v>` | New, 15 seconds | Caller ignores result |
| Uninstall | `--veloapp-uninstall <v>` | Old, native caller passes 60 seconds | Continue cleanup |
| First run | `VELOPACK_FIRSTRUN=true` | Normal process | SDK handles flag and continues startup |
| Restart after update | `VELOPACK_RESTART=true` | Normal process | Suppress this automatic apply, including restart attempts after failure |

`run_hook` uses the main executable with current as working directory. Exit code 0 means success. Timeout triggers attempted termination. After successful spawn and waiting, it also cleans up lingering processes under the root. Avoid starting long-lived background processes from callbacks. The SDK matches arguments, parses the version, invokes the callback and exits. Call it before single-instance locks, UI or databases. The C# uninstall timeout comment differs from the native argument. [util.rs L19–62](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/util.rs#L19-L62) · [install.rs L244–255](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/install.rs#L244-L255) · [apply_windows_impl.rs L162–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L162-L172) · [apply_windows_impl.rs L184–189](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L184-L189) · [uninstall.rs L18–28](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/uninstall.rs#L18-L28) · [VelopackApp.cs L153–222](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L153-L222) · [VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)

### Uninstall registration and deletion order

`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<id>` holds DisplayName, DisplayVersion, DisplayIcon, InstallDate, InstallLocation, Publisher, EstimatedSize, Language, NoModify and NoRepair. The command quotes the Update path and appends `--uninstall` plus `--silent` for quiet removal. Preview EXE and MSI registration updates preserve full SemVer with prerelease and build metadata. An ID change triggers attempted removal of the prior entry. Existing MSI registration gets a display version update only. [registry.rs L7–108](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/registry.rs#L7-L108)

`Update.exe uninstall` or compatibility alias → locate → redirect MSI users to msiexec and refuse → otherwise stop processes → uninstall hook → remove associated shortcuts → try clearing root and `%TEMP%\velopack_<id>` → remove registration → close progress → start delayed self-deletion if needed. The preview uses cmd with loopback ping for roughly three seconds, redirecting stdin, stdout and stderr to the null device to avoid console dependence. Several failures are logged or ignored. Success can leave files behind. [update.rs L313–318](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L313-L318) · [uninstall.rs L6–52](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/uninstall.rs#L6-L52) · [self_delete.rs L8–30](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/windows/self_delete.rs#L8-L30)

Keep app data outside the installation root. For flup verify manifest ownership, paths and reparse points before each removal. Have a trusted helper outside the root wait on handles for self-deletion and avoid inserting dynamic paths into shell commands.
