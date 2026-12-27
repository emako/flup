# 06 · Two reproducible Windows experiments

[Overview](README.md) · [Upstream formats](01-pack.md) · [Upstream updates](03-update.md) · [flup recovery algorithm](05-runtime.md)

## 1. Build two real Velopack releases from scratch

The recorded environment used Windows x64, local NTFS, .NET SDK 11.0.100 targeting net8.0, Python 3.12 and NuGet packages vpk and Velopack pinned to preview 1.3.39-g8d2844f. Run the following from the project root in PowerShell. You need an SDK that can restore .NET 8 targeting packs, Python 3.10+ and NuGet access or a local cache.

```powershell
.\lab\repro.ps1
```

The [script](../../lab/repro.ps1) creates a GUID-named directory under %TEMP%, prints its location and installs vpk locally via `dotnet tool install ... --tool-path`. It leaves artifacts for inspection. It runs the packager and bundled Update.exe **patch** only. It skips running Setup, installing Probe, publishing, signing configuration, shortcuts and uninstall registration. Use `-Vpk` to point to vpk.exe in an equivalent tool-path installation of this exact version. The script depends on its vendor layout.

### Controlled inputs

1. Create a minimal app whose entry only calls `Velopack.VelopackApp.Build().Run()`. Publish a framework-dependent win-x64 build. Deliberately use different names for packId FlupProbe and entry Probe.exe.
2. Add a seeded 262,144-byte binary named `\u6D4B\u8BD5 data.bin` (shown with Unicode escapes) and gone.txt. Pack 1.0.0. Keep the output directory and compiled binaries, change the first byte, delete gone.txt, add added.txt and pack 1.0.1.
3. Apply the same Delta to the same 1.0.0 Full with both `vpk delta patch` and the client `Update.exe patch`. Write two separate results and leave the original Full untouched.
4. The [inspector](../../lab/inspect_vp.py) reads size and SHA-256 from releases.win.json, locates the Setup header and compares embedded bytes. It compares extracted digests by ZIP path, checks duplicates, manifest copies, additions and removals and prints compressed-size differences. Its scope is the script's small trusted fixtures. Production PE and ZIP parsing needs additional validation.
5. Repack the same version in a separate nostub directory with `--noStub --releaseNotes notes.md`. Check that Full omits `_ExecutionStub.exe` and retains Squirrel.exe. Verify the portable archive lacks root FlupProbe.exe but contains Update.exe and current/Probe.exe. Confirm both Markdown and HTML in sq.version contain the test heading. All checks passed.

### Measurements from a complete run

| Object | Bytes | Result |
|---|---:|---|
| FlupProbe-1.0.0-full.nupkg | 3,291,011 | Size and SHA-256 match feed |
| FlupProbe-1.0.1-full.nupkg | 3,291,013 | Matches feed, 13 files |
| FlupProbe-1.0.1-delta.nupkg | 3,778 | Matches feed |
| FlupProbe-win-Setup.exe | 11,723,653 | Header starts at 5,303,968, Full at 8,432,640 |
| rebuilt.nupkg | 3,291,013 | vpk reconstruction matched all 13 entries and the whole ZIP in this run |
| native.nupkg | 3,290,999 | Update.exe reconstruction matched all 13 entries but differed as a ZIP |

Original Full SHA-256 was `e35333b8e0a8daa6d27d1ce5e7359f9cdf709479e91d9ff75d358faf7c16e4f3`. Native reconstruction yielded `dea8741145aba756183bee02efa5bb8f46be3bd2de510cdb4f10b9f910fd8962`. Another temporary directory produced a 3,291,014-byte Full with a native result again 14 bytes shorter. **Avoid hard-coding sizes or hashes across environments.**

#### Where did the 14 bytes go?

| Entry | Original compressed bytes | Native rebuilt compressed bytes | Difference |
|---|---:|---:|---:|
| Squirrel.exe | 2,596,718 | 2,596,704 | 14 |

Only the compressed size of Squirrel.exe changed. Its extracted contents matched exactly. The 14-byte difference is specific to this sample. Test archive equality and file-tree equality separately. Authenticate the target manifest before verifying the rebuilt tree.

#### Other observations

- Unsigned Setup satisfied `8,432,640 + 3,291,013 = 11,723,653`. The embedded range matched standalone Full byte for byte. Signing can invalidate this equality.
- `\u6D4B\u8BD5 data.bin.zsdiff` measured 52 bytes and sq.version.zsdiff measured 26. Unchanged entries like Probe.dll had empty .diff and .shasum files. added.txt appeared unchanged. gone.txt vanished from the target list and the native log explicitly reported deletion. The fixture changed one byte in random data and a little metadata. Its compression ratio has limited predictive value for real apps.
- The updated output directory held two Full packages, one Delta, current Setup and Portable, assets.win.json, releases.win.json and RELEASES. The assets manifest listed four outputs from this build. The releases JSON listed both Full packages and one Delta. Legacy RELEASES listed both Full packages.
- Native patch produced only a locally usable Full. Installed shortcuts, registry, elevation, dependency downloads, forced exit and removal were covered by [source analysis](02-windows.md) alone. The experiment skipped these operations.

**Preview upstream test checks**

The following filters ran in the pinned Velopack worktree with Rust 1.96.0 on Windows x64. Four directory replacement and backup tests, two Setup argument tests, three Rust filename tests and one Delta progress test passed. These unit tests left installed products untouched.

```powershell
cargo test --locked -p velopack_bins --features windows --lib apply_windows_impl::tests
cargo test --locked -p velopack_bins --features windows --bin setup exe_args
cargo test --locked -p velopack --lib get_safe_filename
cargo test --locked -p velopack --lib scale_progress
```

The following commands also passed in a pinned [xdialog 4.1.2](https://github.com/velopack/xdialog/tree/e7772b0101097112b38e54de378bcdd580d3bca2) crate copy. The first injects failure during custom dialog creation and uses a TaskDialog stand-in to check the first request, later message and progress routing and explicit Fluent's lack of automatic fallback. The second exercises Direct2D drawing, resizing and target recreation on an offscreen HWND. Visual behavior on real machines without graphics hardware and on Windows 7 remains untested.

```powershell
cargo test --locked --features "win32-direct,_test-hooks" --test fallback
cargo test --locked --features "win32-direct,_test-hooks" --lib draws_resizes_and_recreates
```

## 2. Test flup version selection independently

```powershell
python .\lab\recovery_test.py
```

The [recovery experiment](../../lab/recovery_test.py) uses only the standard library. Each test creates and cleans a private temporary directory. The child exits via `os._exit(77)` at a specified checkpoint. The parent reads records twice to check selection and repeatability. A small payload represents files. Ready is a simulated checkpoint.

| Failure point | Cases | Expected result |
|---|---:|---|
| After stage creation, writing and sealing | 3 | Old version |
| Trial open, half-write and flush | 3 | Old version |
| Simulated launch and receipt of Ready | 2 | Old version |
| Stable open and half-write | 2 | Old version via previous in trial |
| Stable flush and Shell update | 2 | New version |
| Post-commit tree corruption, damaged state checksum, gap between renames | 3 | Verify fallback, repair and absent current conditions |

**15/15 passed.** Twelve child process exit cases exercised state-write boundaries. The other three used ordinary filesystem assertions. The last simulated only the first directory rename and left actual Velopack installations untouched.

The model omits a production Launcher, signature policy, lock contention, real health IPC, rollback record rewriting, database migration, Shell reconciliation and uninstall. Process exit cannot reproduce sudden power loss. See the full [chapter 05 test matrix](05-runtime.md).
