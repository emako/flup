# 04 · Proposed Windows installer architecture for flup

[Overview](README.md) · [Upstream update path](03-update.md) · [Execution and recovery](05-runtime.md) · [Experiments](06-lab.md)

This chapter and the next propose a first specification for review. The formats below are specific to this design. The workspace started empty, with no constraints on language, ABI, client operating systems or legacy package support. The following defaults give us a concrete starting point for review.

## 1. Design decisions and costs

| Decision | Rationale | Cost and conditions for review |
|---|---|---|
| Windows 10/11, local NTFS, current user | Writable paths and the same privilege level for normal installation and use | Program Files, domain policies and shared installations need a separate machine-wide design |
| Validate x64 first, isolate artifacts by architecture | Exercise the whole lifecycle on one Windows machine | ARM64 needs native tools, detection, signing and hardware validation. Keep distribution explicit. |
| Own ZIP, manifest and feed | Avoid historical NuGet, Squirrel and cross-platform protocols | Existing Velopack feeds and users require a migration adapter |
| Root Launcher and immutable version directories | Keep recovery outside the app trees and avoid renaming or overwriting loaded binaries | Physical app paths can change. Direct Shell, protocol and startup entries through Launcher. |
| Full first, Delta as a transport optimization | Address identity, trusted publication and recovery first | More bytes downloaded. Measure real release sequences before enabling patches. |
| Native maintenance tools and thin SDK | Install and repair even when the app's .NET, WebView or Electron runtime cannot start | Maintain a small stable launch ABI and signed release pipeline |
| Explicit health acknowledgment | CreateProcess alone cannot prove main-window or data access works | Integrate a small startup protocol. Apps without integration require manual confirmation. |

**Suggested stack.** Use Rust with the windows crate for native components. The builder can share the Rust workspace or use a .NET CLI. Start with a C# SDK sample and keep the core language-neutral. Teams experienced with C++ or .NET NativeAOT can substitute either if the tools start independently on clean machines and honor the protocol. No resident service, driver, scheduled task or global PATH change is required.

## 2. Processes and repository modules

```mermaid
flowchart LR
  subgraph Build[Publisher]
    App[Published directory] --> Pack[flup pack]
    Pack --> F[Signed file manifest and Full]
    F --> S[Single-file Setup.exe]
    F --> Pub[flup publish]
    Pub --> Store[Static HTTPS feed]
  end
  subgraph User[Client]
    S --> E[Maintenance engine]
    L[Stable Launcher] --> A[Confirmed app]
    A --> SDK[Thin SDK]
    SDK --> W[Maintenance process]
    W --> E
    Store --> W
    E --> V[Separate version trees]
    E --> R[Two state slots and installation record]
    L --> R
    E --> H[Shortcuts and uninstall entry]
    H --> L
  end
```

| Module | Public contract | Boundaries |
|---|---|---|
| format | Bounded decoding, identity, paths, hashes, Setup locator header, version ordering | No network, process launch or registry writes |
| trust | VerifyManifest, VerifyFeed, VerifyPe return verified objects callers cannot fabricate | JSON parsing alone establishes no trust |
| pack | Published tree → signed PE → manifest → Full → Setup → upload plan | No bases from other products or architectures, no client state |
| source | GetFeed and FetchObject provide streams and progress | Cannot choose destination paths or commands |
| planner | Verified feed + local snapshot + policy → target, download plan and rejection reasons | Pure function with table-driven tests and no disk changes |
| storage | Private staging, file validation, sealing, two-slot state, garbage collection by retention set | A high version directory name gives no commit authority |
| engine | Serialize install, stage, apply, repair and uninstall | Accept validated product references and object digests only |
| win32 | Known Folders, handles, NTFS, processes, COM, registry, signatures | Preserve Win32 error values for engine |
| setup / worker | Host embedded installation and standalone maintenance respectively with the same engine | UI subscribes to events and submits explicit decisions |
| launcher | Fixed ABI, state reading, entry verification, interruption detection, recovery or launch | No downloads, Delta or complex UI. Normal launch works offline. |
| sdk | Startup handshake, progress subscription, exit negotiation and update requests | Cannot write version pointers or unpack app files directly |

**Dialog backend.** A Rust first release can follow [Velopack's xdialog 4.1.2 routing](02-windows.md). Run XDialogBuilder on the main thread of Setup and Worker. Business logic sends message, confirmation, progress and close requests. On Windows 10/11 Auto first tries Fluent via Direct2D and DirectWrite with software rendering allowed. Event loop, window or first-frame failure switches to Win32 TaskDialog. Supply no-op progress in silent mode. Return an explicit status when confirmation is unavailable. Creation failure must never authorize overwrite or deletion. Test software rendering, session fallback after first-frame failure, user cancellation and silent operation without UI.

The minimum dependency direction is `setup/worker → engine → planner/storage/source/win32 → format`. Launcher links only state reading, minimal verification and process wrappers. Build and test both sets of binaries separately, especially an old Launcher reading startup records written by a new Worker.

## 3. Identity and directories

- Use lowercase ASCII productId matching `[a-z][a-z0-9-]{0,62}`. Keep it independent of title and executable name. Reject reserved Windows device names. Apply the same restrictions to publisherId and bind it to a trusted root policy. The default installation identity is the tuple (current SID, publisherId, productId, instanceId), with instanceId defaulting to `main`. Upgrade, repair and uninstall share it.
- Use channel and arch for asset selection. Require explicit confirmation for channel changes on one instance by default. Give a side-by-side beta a distinct instanceId, directories, lock, AUMID, uninstall key and data. Require explicit architecture migration in v1. Use SemVer 2.0 ordering and display prerelease labels. Block silent replacement with different content at equal precedence. Increment the version for reissues.
- Keep local state generation, remote release sequence, user-facing version and object SHA-256 separate. Rollback increases generation and preserves the highest trusted remote sequence. Use all 64 lowercase hexadecimal digits for content addressing. Examples abbreviate digests.

```text
LocalAppData\Flup\
  locks\<installKey>.lock                    exclusive handle outside root, survives uninstall
  cleanup\<transactionId>\                   temporary cleaner and removal receipt
  apps\<publisherId>\<productId>\<instanceId>\
    Launcher.exe                             stable entry with product icon
    installation.json                        initial identity, root version and instance
    state\state.0   state\state.1             selection records with generations
    state\trust\...                           accepted sequence and trust policy version
    state\transactions\<tx>.json              progress and repair hints, no launch authority
    state\shell.json                          links, values and user deletion preferences
    state\quarantine\...                      failed releases and retry policy
    engines\<engineDigest>\Worker.exe         versioned helper
    versions\<manifestDigest>\
      manifest.json   manifest.p7s
      app\Probe.exe   app\...                read-only by contract, no runtime writes
    stage\<tx>\...                            same volume as versions, incomplete trees cannot launch
    cache\<objectDigest>.partial              cache only
    cache\<objectDigest>.full
    logs\...
LocalAppData\<publisherId>\<productId>\<instanceId>\Data\   app data with independent lifetime
```

Derive installKey from SHA-256 of the length-prefixed tuple. Derive directories from Known Folders and locally validated identifiers. Store references as IDs and digests and reject remote absolute paths. Reuse only matching directory entries with identical digests. To repair a damaged tree under the same digest, stop old processes, quarantine the damaged directory and seal a new copy. If isolation fails, preserve evidence and report contention. Never overwrite a running tree in place.

## 4. Artifacts and wire protocol v1

### 4.1 Full

Use regular ZIP with Store or Deflate and strict UTF-8 paths. Version 1 may require ZIP32. Fail explicitly in CI on overflow and never truncate. The only managed entries are `manifest.json`, `manifest.p7s`, `app/**` and `engine/Worker.exe`. Setup supplies Launcher. App updates cannot replace it. Verify Worker from Full and store it separately under engines. The following example uses placeholder strings in angle brackets and is unsuitable for signing as written.

```json
{
  "schema": 1,
  "kind": "flup-manifest",
  "publisherId": "acme",
  "productId": "probe",
  "version": "1.0.1",
  "arch": "x64",
  "channel": "stable",
  "minWindowsBuild": 19045,
  "minLauncherAbi": 1,
  "engineAbi": 1,
  "entry": "app/Probe.exe",
  "health": "ipc-v1",
  "dataRead": [3, 4],
  "dataWrite": 3,
  "shell": {"title": "Probe", "startMenu": true, "desktop": false},
  "files": [
    {"path": "app/Probe.exe", "size": 151552, "sha256": "<64hex>"},
    {"path": "engine/Worker.exe", "size": 5208576, "sha256": "<64hex>"}
  ]
}
```

- files lists all runtime files in ascending order by normalized UTF-8 path bytes. Exclude the manifest and signature themselves to avoid self-reference. entry must be a listed regular PE under app. Use a fixed Worker mapping and cross-check actual PE architecture against the release target. Build and size values are illustrative.
- manifestDigest is SHA-256 of the original manifest.json bytes. Compute a separate objectDigest for Full. Reject missing or extra entries, size mismatches and path conflicts against the signed list during extraction. Runtime verification covers app files, external Worker and the original manifest and signature in the version tree.
- Require UTF-8 without BOM, unique keys, bounded integers, valid enums and known mandatory features. **Sign the original bytes.** Verify before any reserialization. Fix field order, timestamp source, ZIP entry order and compression settings for reproducibility. Signature timestamps can change final bytes. Retain the actual published originals.

### 4.2 Single-file Setup

Reserve a dedicated `.flup` data section in the compiled PE. After resource edits locate the section, append Full, fill in the record and sign the outer file. Read the ZIP bounds from this record. This layout is incompatible with Velopack's header.

| Record offset | Width | Little-endian field |
|---|---:|---|
| 0 | 8 | ASCII `FLUPPKG1` |
| 8 | 2 | headerVersion = 1 |
| 10 | 2 | headerSize = 96 |
| 12 | 4 | flags = 0, reject unknown bits |
| 16 | 8 | payloadOffset, absolute file offset, u64 |
| 24 | 8 | payloadLength, u64 |
| 32 | 32 | Raw SHA-256 bytes of Full |
| 64 | 32 | Raw SHA-256 bytes of manifest.json |

Read in order. Check PE signature and section table bounds → unique valid .flup section → header version, size and reserved bits → payload after raw PE data and disjoint from the certificate table → `offset ≤ fileSize && length > 0 && length ≤ fileSize - offset` → bounded streaming hash → manifest signature and product match → extraction by entry. Verify PE and content signatures separately. Header digests alone cannot authenticate origin. Require an unsigned template before signing. Afterwards reread the record, compare against standalone Full and verify the PE publisher. Exclude added certificates and alignment padding from the ZIP stream.

### 4.3 Feed and publication

Provide one endpoint per publisher/product/channel/arch, for example HTTPS path `/acme/probe/stable/x64/feed.json`. Carry signature and content in a single response to prevent mismatched CDN cache generations. Use an outer envelope `{"payload":"<base64>","cms":"<base64>"}`. The decoded signed payload could look like this.

```json
{
  "schema": 1,
  "kind": "flup-feed",
  "publisherId": "acme",
  "productId": "probe",
  "channel": "stable",
  "arch": "x64",
  "sequence": 52,
  "expiresUtc": "2027-01-10T00:00:00Z",
  "releases": [{
    "version": "1.0.1",
    "manifest": "<target-manifest-digest>",
    "full": {"sha256": "<full-digest>", "size": 2864085},
    "deltas": [{
      "from": "<source-manifest-digest>",
      "to": "<target-manifest-digest>",
      "sha256": "<delta-digest>",
      "size": 3742
    }],
    "rolloutBasisPoints": 10000
  }]
}
```

| Step | Constraints and failure behavior |
|---|---|
| Build | Freeze product, architecture and channel. Validate app entry and Worker. Sign all PEs after final edits. Generate and sign the manifest. Build Full once for Setup and CDN. |
| Preflight | Read back in a clean directory, verify signatures, recompute hashes, generate and replay every Delta and compare target files. Optionally install in a VM. |
| Upload | Clients construct `/objects/sha256/<digest>`. Prevent mutable aliases from overwriting digest identities. Upload objects first and verify by reading them back. |
| Publish | Replace the signed feed conditionally against the previous ETag. On conflict fetch again, recompute and re-sign. Cache feeds briefly and digest objects long-term. Publish references only to available objects. |
| Rollout | Map a random local installation ID and target digest stably to 0–9999 and compare with basis points. Keep installation ID local by default. Withdraw via a signed feed with higher sequence. Prefer a newer fix for already installed bad versions. |
| Retention | Trace references from valid feeds, staged releases, recent fallback points and offline windows. Delete after a grace period. Keep the target Full available as an alternative. |

### 4.4 Trust model

Plan for network, mirror and cache substitution, publishing mistakes, stale responses, corruption and unintended path escapes. A process controlling the same user can modify Launcher, locks and state. This model cannot defend against full control of the user account. Never reuse these writable locations as privileged installation sources.

1. Bootstrap with a signed Setup from trusted distribution. Embed the application's release policy, allowed public key IDs and source base. For Windows PE use [WinVerifyTrust](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust), accept only zero and separately match expected publisher policy. Self-checks cannot rescue a wholly replaced launcher.
2. Use purpose-specific detached CMS signatures for manifest and feed. Verify original content through established APIs such as [CryptVerifyDetachedMessageSignature](https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-cryptverifydetachedmessagesignature), then authorize the certificate, public key, purpose, algorithm and product scope. A bundled signer needs independent authorization. Specify online revocation, timestamp and offline policies. If a new package cannot be verified, keep the confirmed local version active.
3. Before updating verify signatures, kind, schema, identity, architecture, expiration and persisted sequence. Accept equal sequences only for identical payload digests. Persist each feed's highest sequence before executing a new plan. Recover damaged trust records instead of defaulting to zero. Recheck authorization for downloads, manual switches and local rollback. Expiration blocks new plans while leaving existing offline launch available.
4. Preload current and backup public keys before v1 and keep root keys offline. Deploy dual trust first, measure adoption, then switch signers. Repair clients lacking a safe root-policy update path via newly signed Setup. For stronger requirements adopt the full metadata, threshold and rotation model of the [TUF specification](https://theupdateframework.github.io/specification/latest/). This single-feed proposal provides a narrower set of guarantees.
5. Allow configured HTTPS sources and controlled redirects only. Reverify cache hits. Before first launch ensure the target contains no extra loadable code. Run app hooks at normal process privilege and reject arbitrary installation scripts or elevation commands in packages.

## 5. Input limits and Windows paths

Share one validator across pack and client. See [Windows file naming](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file) and [reparse points](https://learn.microsoft.com/en-us/windows/win32/fileio/reparse-points).

- Require relative UTF-8 paths separated by `/` and NFC in v1. Reject drive letters, rooted paths, UNC, device namespaces, backslashes, colons, empty or dot segments, trailing spaces or dots, control characters and reserved names even with extensions. Check case-insensitive collisions, file/directory prefix conflicts, duplicate ZIP entries and reserved root names. Create targets exclusively.
- Extract into a fresh private directory. Reject ZIP links, device files and reparse points. Open each actual directory and check final handles against the chosen root and volume to guard against redirection between validation and writing. String prefix checks alone are insufficient. Block ZIP access to root Launcher and state.
- Suggested product limits are 4 MiB feed response, 8 MiB manifest, 50,000 files, 2 GiB per file and 8 GiB expanded in total, subject to ZIP32 encoding limits. Count bytes during streaming extraction and stop on declared or aggregate overflow. Verify CRC and digests. Check all additions, allocations and offset calculations for overflow.
- Budget by volume. When cache and stage share one, additional space equals remaining download + expanded new tree + peak patch scratch space + helper copies + margin. Count existing space only once. Preserve the old tree until confirmation and handle write failures after the space check.
- Test long paths through Setup, extraction, Worker, Launcher, Shell and the app. In v1 flag projected overflow during packaging using the longest expected installation root. Avoid truncation.

## 6. Optional Delta evolution

Start with Full download → verify transfer length and digest → verify manifest → materialize the tree. A later phase can introduce directed edges between manifestDigest values.

1. Allow only same-product, same-architecture, same-channel edges with strictly increasing versions. Verify source file digests against the confirmed original set first. Use explicit `copy / replace / patch` operations with exactly one per target path. Omit deleted paths from the new tree. Include algorithm version, source digest and output limit. Forbid in-place edits and hard links into the old tree.
2. Each edge carries the next signed manifest and required data. Verify the downloaded Delta object, build the intermediate tree from the next manifest and compare every entry before proceeding. Produce only managed files at paths from the signed target. Verify files independently of the patch tool exit code.
3. Starting from the verified current digest, minimize total transfer over at most three hops. Initially require sufficient disk and total download below 70% of Full. Calibrate against real data. For a 100 MiB Full with A→B at 12 MiB, B→C at 17 and A→C at 35, choose 29 with enough space, 35 if B cannot be verified and 100 without A.
4. For missing edges, damaged bases, unavailable algorithms or reconstruction failure, quarantine this transaction's intermediate trees and fall back once at most to the same trusted target Full. Stop directly on cancellation. Reject feed or target manifest trust failures. Log network bytes saved, CPU time and peak memory and disk use separately to evaluate ongoing Delta maintenance.
