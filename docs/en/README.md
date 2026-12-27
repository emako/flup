## Five findings that shape flup

| Velopack 1.3.39-g8d2844f | Design implications |
|---|---|
| On Windows 10 and 11, xdialog 4.1.2 prefers Fluent with Direct2D and allows software rendering. Startup or first-frame failure can select Win32 TaskDialog. | Replace the presenter without restarting installation. |
| Setup embeds the same Full package and puts maintenance tools outside the application tree. | Build the payload once for installation and updates. |
| Download can replace Update.exe before the running application exits. | Version the worker and application together and support the previous protocol. |
| A failed second rename attempts restoration and retains the backup if restoration fails. Process termination still interrupts the sequence. | Keep a verified previous tree while the new version starts. |
| The 13 restored files matched but the native ZIP was 14 bytes shorter. | Verify transport bytes separately from the signed file inventory. |

### Suggested implementation order

Build a signed Full and Setup once. Upload immutable objects before publishing the feed. Install A with a stable launcher. Stage B and negotiate shutdown. Persist trial, wait for Ready and commit stable only after compatibility checks. If interrupted, verify both slots and launch the confirmed compatible version or enter repair.

The proposed first target is per-user installation on Windows 10/11, x64, local NTFS. Machine scope, ARM64, migration and binary compatibility need separate decisions. Chapters 04, 05 and the design sections of 08 are proposals.

## Evidence and limits

- Based on the [preview release](https://github.com/velopack/velopack/releases/tag/1.3.39-g8d2844f), [vpk](https://www.nuget.org/packages/vpk/1.3.39-g8d2844f), [SDK](https://www.nuget.org/packages/Velopack/1.3.39-g8d2844f), [pinned source](https://github.com/velopack/velopack/tree/8d2844f324a69bd848719ef465b1ae12c5060524) and [Windows guide](https://docs.velopack.io/packaging/operating-systems/windows). Preserve the [MIT notice](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/LICENSE) when required and check bundled dependencies.
- [Package fixtures](../../lab/repro.ps1), [inspection script](../../lab/inspect_vp.py) and [recovery model](../../lab/recovery_test.py) run without installing the test product. The frame inspector shows 48 Windows offscreen renders. Review [07](07-fluent.md) and [08](08-framework.md) before changing UI contracts.
- Real product installation, upgrades, removal, signing, UAC, contention, power loss, migrations, MSI and ARM64 still need system testing.
