# 03 · From one HTTP update request to two directory renames

[Overview](README.md) · [Windows installation](02-windows.md) · [flup design](04-design.md)

The main path pairs the .NET SDK with native Windows Update.exe in preview 1.3.39-g8d2844f. Section 6 compares the Rust SDK's independent update decisions. For package formats see chapter [01](01-pack.md).

## 1. Distinguish three versions

| Symbol | Source | Decision |
|---|---|---|
| I | Installed sq.version | Which installation is running and whether it needs upgrading |
| L | Highest parseable Full in packages | Patch base, request localVersion and pending restart |
| T | Highest Full in the current feed | Available target |

Suppose I=1.0.0, L=1.0.2 and T=1.0.3. A user running 1.0.0 may already have downloaded 1.0.2. Patching can start at 1.0.2. Clearing the cache leaves I unchanged but removes L, requiring Full. `UpdatePendingRestart` tests L>I, so automatic activation on this condition misses downloads for downgrades and same-version channel changes. [UpdateManager.cs L36–49](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L36-L49) · [VelopackLocator.cs L139–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L139-L172) · [UpdateManager.cs L140–213](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L140-L213)

The preview adds `CurrentReleaseNotesMarkdown` and `CurrentReleaseNotesHtml` from the installed sq.version for I. Current notes remain available offline even when L or T is ahead. They can be empty if omitted. Rust provides `get_current_release_notes_markdown` and `get_current_release_notes_html`. [C# properties](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L49-L62) · [Manifest reader](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/WindowsVelopackLocator.cs#L85-L126) · [Rust methods](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L263-L275)

## 2. Check for updates and select packages

```text
UpdateManager(urlOrPath, options)
  → CreateSimpleSource(urlOrPath)
  → CheckForUpdatesAsync()
  → Source.GetReleaseFeed(log, appId, channel, stagedUserId, latestLocalFull)
  → Select highest Full
  → CreateDeltaUpdateStrategy(...) or select Full directly
  → UpdateInfo(TargetFullRelease, IsDowngrade, BaseRelease?, DeltasToTarget)
```

- URLs use SimpleWebSource and filesystem paths use SimpleFileSource. Channel precedence is ExplicitChannel, installed manifest, then OS short name. Defaults disallow downgrades and cap patches at 10. [UpdateManager.cs L73–125](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L73-L125) · [UpdateManager.cs L547–557](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L547-L557)
- Static HTTP requests fetch `releases.{channel}.json` with available arch, os and rid values. Only when L exists do they include id and localVersion. This source omits stagedUserId from the query despite accepting it through the interface. Asset FileName accepts an HTTP URL or relative path. The actual call resolves legacy RELEASES references in comments. [SimpleWebSource.cs L39–87](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Sources/SimpleWebSource.cs#L39-L87) · [CoreUtil.cs L11–25](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/CoreUtil.cs#L11-L25)
- Local discovery scans `*.nupkg`, warns on individual parse failures and takes the first Full in descending version order. This step performs no remote asset verification. `.betaId` persists the staged rollout ID locally. [VelopackLocator.cs L139–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L139-L172) · [VelopackLocator.cs L189–208](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocator.cs#L189-L208)

| Input | .NET result |
|---|---|
| No Full, even with Delta | No update |
| T>I | Evaluate Delta strategy |
| T<I and downgrades allowed | Mark downgrade and choose Full |
| Downgrades allowed, nondefault channel, equal by CompareByVersion | Same Full downgrade path |
| Otherwise | No update |

[UpdateManager.cs L140–182](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L140-L182) selects the highest value by Type and Version with no additional grouping by PackageId or architecture. Partition a static site by product and architecture, then by channel feed. `ExplicitChannel` selects the request source. The installed manifest determines the subsequent default.

**Delta candidates** require L and a Delta for T. Gather all entries satisfying `L < Delta.Version ≤ T`. Download applies count and size constraints and sorts by version. Without an explicit source digest, the last patch alone cannot prove continuity. With L=1.0.0 and only the 1.0.3 Delta retained, changes from 1.0.1 and 1.0.2 may be missing. Patch process success alone cannot establish the correct file set. [UpdateManager.cs L188–213](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L188-L213) · [UpdateManager.cs L270–298](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L270-L298) · [UpdateManager.cs L379–391](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L391)

## 3. Side effects of DownloadUpdatesAsync

1. Validate UpdateInfo and Target, acquire the exclusive file lock in P and derive `completeFile` and `completeFile + ".partial"`. If the complete file exists, return before the try/finally block **without rechecking the remote digest**. [UpdateManager.cs L248–272](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L248-L272)
2. Given a base and at least one Delta, choose Full if `count > limit` or `sum(size) > Full.Size`. Equality passes. The default limit is 10. A negative value disables Delta use. [UpdateManager.cs L270–292](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L270-L292)
3. Sort Deltas by target version and download using up to four parallel partitions by default, verifying each file. Equal patch weights divide the first 70% of progress independently of byte size. Invoke the existing Update.exe with `patch --old <L> --output <partial> [--root <R>] --delta <d1> --delta <d2> ...`. Kill on a five-minute timeout. Timeout and nonzero exit throw. Exceptions usually fall back to Full with a special case for unit tests. [UpdateManager.cs L379–452](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L379-L452) · [EnumerableExtensions.cs L135–150](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/EnumerableExtensions.cs#L135-L150) · [update.rs L229–259](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/update.rs#L229-L259)
4. Full download removes any stale partial, downloads, checks size and SHA256 (or SHA1 if absent) and moves to the final name. Delta verifies each patch and moves the reconstructed result on success. **The published archive hash may differ from a local repack.** See [two reconstruction paths on identical inputs](06-lab.md). [UpdateManager.cs L276–300](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L276-L300) · [UpdateManager.cs L494–520](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L494-L520)
5. On Windows, unless cancelled, finally attempts to extract the new updater from the completed package and overwrite UpdateExePath. Failure is logged. CleanPackagesExcept then tries removing other nupkg and partial files. Even failed downloads may reach cleanup. While waiting for restart the root updater may already be new, current may still be old and the old Full may be gone. [UpdateManager.cs L301–327](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L301-L327) · [UpdateManager.cs L457–488](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L457-L488)

This imposes a compatibility requirement in both directions. The old Update must understand new Deltas for patching. The new Update must understand the old SDK's apply arguments and old sq.version. Changes to both protocols require a transition release or an explicit Full path.

**Consistent local paths in the preview.** For FileName `releases/1.0.1/Probe-full.nupkg`, .NET now uses GetLocalPackagePath for download and apply, yielding `P\Probe-full.nupkg`. Rust uses local_package_path for Full, base, Delta and apply. Windows takes the last component and replaces illegal filename characters with underscores. Remote directories can contain objects that collide locally. Prefer content digests for flup cache keys. [C# paths](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Locators/VelopackLocatorExtensions.cs#L15-L18) · [Filename extraction](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/Util/PathUtil.cs#L65-L83) · [Rust paths](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L700-L705) · [Platform rules](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/misc.rs#L122-L154)

## 4. Who decides when to switch?

| User experience | Code path | Caller responsibility |
|---|---|---|
| Automatic install at next launch | VelopackApp.Run defaults to autoApply=true. If L>I without RESTART, request apply and exit. | Call Run early to avoid flashing UI |
| Restart now | ApplyUpdatesAndRestart | Save first. The SDK exits immediately after spawning Update. |
| Exit now | ApplyUpdatesAndExit | silent=true with no restart. Account for silent dependency policy. |
| Wait for normal exit | WaitExitThenApplyUpdates | Starts only the waiter. The app must exit within a bounded time. |

[VelopackApp.cs L31–38](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L31-L38) · [VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286) · [UpdateManager.cs L337–369](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateManager.cs#L337-L369)

For I=1.0.0 and T=1.0.1 the SDK constructs an argument list equivalent to this example with symbolic paths.

```text
R\Update.exe apply --package "P\FlupProbe-1.0.1-full.nupkg"
    --waitPid 1234 --rootDir "R" --packageDir "P" -- "report 01.txt"
```

Pass `--norestart` to suppress restart. The silent flag can precede the subcommand. The SDK includes package only if the file exists at argument construction. Without it the native updater searches P for the highest Full. A specified target missing at that check can therefore lead to candidate discovery. [UpdateExe.cs L54–103](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/UpdateExe.cs#L54-L103) · [apply.rs L24–69](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply.rs#L24-L69)

At startup the SDK reads and clears FIRSTRUN and RESTART to prevent inheritance. It decides automatic apply before callbacks that allow continued startup. If launch continues, cleanup keeps Full packages for the installed and highest local versions. **Automatic apply reads local packages only.** Application code initiates network checks. [VelopackApp.cs L227–286](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-csharp/VelopackApp.cs#L227-L286)

## 5. Windows apply order and failure windows

```mermaid
sequenceDiagram
  participant A as Application
  participant U as Update.exe
  participant P as packages
  participant C as current
  A->>U: apply + waitPid
  A-->>U: Exit or end of wait
  U->>P: Locate Full and read new manifest
  U->>U: Check access, elevate, lock and check dependencies
  U->>P: Extract into temp_new
  U->>C: Run obsolete hook and stop remaining processes
  U->>C: rename current → temp_old
  Note over P,C: current is absent here
  U->>P: rename temp_new → current
  alt Replacement succeeds
    U->>C: Register uninstall and run updated hook
    U->>P: Clean old tree, repair links and sync tools
  else Second rename fails
    U->>P: Try renaming temp_old back to current
    Note over U,P: Keep backup if restore fails and return error
  end
  opt restart
    U->>A: Launch via returned locator
  end
```

1. `operation_wait` waits at most 60 seconds for the PID or parent. It logs Err and continues. Windows WaitTimeout is a result and this caller keeps going. The SDK wait limit gives no guarantee of cancellation. [util_common.rs L14–26](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L14-L26) · [process_win.rs L466–498](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/process_win.rs#L466-L498)
2. Start with the old locator. Open the package and read its manifest, attempting deletion on failure to prevent a launch loop. Build a locator from old paths and new metadata. If the root is unwritable and the process lacks elevation, spawn an elevated copy using `apply --norestart --package ... --rootDir ... --packageDir ...`. The parent waits up to 10 minutes and handles restart under the original options. Lock only after the elevation decision to avoid blocking a child behind its waiting parent. [apply_windows_impl.rs L58–136](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L58-L136)
3. Check new dependencies and generate two random temporary names under P. Extract into temp_new, attempting package deletion on failure. Run the obsolete hook before trying to stop root processes. Native code enumerates PIDs, queries image paths, selects those under the root and excludes itself. External processes holding file handles can escape this selection. [apply_windows_impl.rs L130–172](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L130-L172) · [util_windows.rs L35–101](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_windows.rs#L35-L101)
4. Rename current to temp_old with up to 10 retries. Rename temp_new to current with up to 30 retries. On final failure try restoring temp_old to current with up to 10 retries. Each interval is one second. `retry_io_ex` makes an initial attempt before its loop. [util_common.rs L28–52](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_common.rs#L28-L52) · [apply_windows_impl.rs L33–56](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L33-L56)
5. Update uninstall registration outside portable mode. Use the new locator for the updated hook. Remove temporary directories before correcting shortcuts to reduce Shell tracking of the renamed tree. If running Update.exe from elsewhere, try copying it to the default root. Then extract any packaged Stubs. Failure to resolve the running updater path here produces a warning and successful return, leaving the switch in place. [apply_windows_impl.rs L174–245](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L174-L245)
6. With restart requested, the outer handler uses the new locator after success or tries the old one on failure or missing package. Both set RESTART. Successful spawn confirms process creation only. Application health remains unknown. [apply.rs L35–70](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply.rs#L35-L70) · [util_windows.rs L104–118](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/shared/util_windows.rs#L104-L118)

| Failure | Disk state | Visible handling in 1.3.39-g8d2844f |
|---|---|---|
| Package open, parse or extraction fails | Old current remains | Applicable branches try deleting the bad package. Outer restart remains possible. |
| First rename fails | Old current usually remains | Report error after retries and clean temporary files |
| Second rename fails, restore succeeds | Old version back at current | Report update error, clean new tree and optionally relaunch old version |
| Both second rename and restore fail | Old tree in temp_old, current possibly missing | Log backup path, clean new tree, keep old tree for repair. Old locator launch may fail. |
| Process killed between calls | Missing current, possible temporary trees | No final cleanup or durable step log to guide selection |
| Second rename succeeds, new app fails on launch | New current active | Old tree may already be deleted. No health gate for automatic recovery. |
| Registry or link update fails | New current may already be active | Several paths warn and continue. Shell can lag behind disk. |

See [apply_windows_impl.rs L22–56](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L22-L56) · [apply_windows_impl.rs L248–251](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L248-L251). The preview's `remove_temp_dirs(action.is_ok(), ...)` removes the old backup only on success. **Attempted restoration after a failed second rename** is a key fix over the earlier baseline. Four [upstream Windows tests](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/bins/src/commands/apply_windows_impl.rs#L270-L340) passed locally, covering success, missing new directory, locked file in the new tree and backup preservation after failure. Termination between calls, power loss and application health are separate cases. Compare [Setup's whole-root recovery](02-windows.md) before making rollback guarantees.

## 6. Comparing the .NET and Rust SDKs

| Difference | .NET | Rust |
|---|---|---|
| Target selection | LINQ chooses highest Full | Parses semver individually and distinguishes RemoteIsEmpty from NoUpdateAvailable |
| Maximum Deltas | Checks count and size on download | Configuration maps zero to 10, but this version's download code attempts a nonempty chain without equivalent count and size checks |
| Download | Parallel Delta partitions | Download, verify and rename sequentially, then append each patch argument |
| Cleanup | finally | Gather old paths first and clean after completion |
| Integration | VelopackApp.Run | App startup also handles automatic apply and restart flags |

Rust maps each Delta's internal progress to its share of 0–70% and reports 100% after patch success. Forwarding threads run without a join, so earlier events may arrive late. UIs can filter by operation and phase. [Progress range](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L509-L550) · [Forwarding thread](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L722-L744)

Compare [manager.rs L208–227](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L208-L227) · [manager.rs L305–408](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L305-L408) · [manager.rs L417–551](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/manager.rs#L417-L551) · [app.rs L125–203](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/lib-rust/src/app.rs#L125-L203). A shared decision implementation behind a stable SDK protocol would keep flup download plans consistent across languages for a given feed.
