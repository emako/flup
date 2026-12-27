# 05 · flup execution protocol, recovery and acceptance tests

[Overview](README.md) · [Formats and trust](04-design.md) · [Reproducing the experiments](06-lab.md)

This chapter proposes a design. R is the instance installation root, A the confirmed old tree and B the new tree. Only the maintenance process holding the exclusive instance lock may switch applications. On inconsistent state Launcher calls a verified recovery tool. It performs no patching, installation scripts or network checks itself.

## 1. CLI and SDK responsibilities

These commands sketch an interface. The repository has no flup executable yet.

```text
flup pack --config .\probe.toml --input .\publish --output .\dist --version 1.0.1
flup inspect --setup .\dist\Probe-Setup.exe --verify
flup publish --plan .\dist\publish.json --if-match <etag>
Probe-Setup.exe [--quiet] [--no-launch] [--repair] [--log <path>]
Launcher.exe -- <application arguments...>
Launcher.exe --maintenance check|stage|apply|repair|uninstall|status [--quiet]
Worker.exe --protocol 1 --instance main --operation apply --transaction <guid>
```

- Launcher invokes Worker from the confirmed engine path. Arguments reference local transactions only. Reject arbitrary executable paths, command fragments and external deletion targets. Automation reads machine-readable status and UI uses the same event stream. Reject unknown options. Never interpret arguments after `--` as maintenance commands.
- `Check() → Offer?` returns release, version, estimated bytes, selection rationale and restart requirement. `Stage(offerId) → Ticket` supports cancellable download and preliminary verification. `Apply(ticket, restart, args) → Handoff` acknowledges only that maintenance has taken over. Read the final result via `Status(tx)` or a subscription. SDK clients must await that result before reporting success.
- Bind Ticket to at least installKey, expectedGeneration, feed sequence and digest, target manifestDigest, expiration and a random tx. Ticket is a lookup key. Worker reloads trusted local metadata to validate the target and returns StalePlan on changed state. An arbitrary CLI digest carries no release authorization.
- Use stable local IPC. Restrict a per-instance named pipe to the current SID and reject remote connections. Frame UTF-8 JSON with a little-endian u32 length, 64 KiB maximum per frame and protocol, tx, requestId and type fields. Each request has one queryable terminal state. Progress events may be dropped. Redact raw arguments, one-time tickets and download credentials in logs.
- Coordinate exit via an open process handle or verify PID, creation time, image path and user when obtaining one. The app saves and exits only after Worker replies `Accepted`. The app can report `Busy`. Defer by default on timeout. Release database locks needed by the app before waiting. Keep waiting one-directional. The app must exit without waiting for Worker to finish.

### Launch sequence

```mermaid
sequenceDiagram
  participant A as App A
  participant W as Worker
  participant D as NTFS state
  participant B as App B
  A->>W: Apply(ticket, restart)
  W->>D: Lock, reread generation and verify B
  W-->>A: Accepted, retain process handle
  A->>A: Save data and exit
  W->>W: Confirm old processes and background components exited
  W->>D: Write trial(B, previous=A) and flush
  W->>B: Start preparation with a dedicated pipe
  B-->>W: Ready(tx, manifest, dataSchema)
  alt Ready and data compatible
    W->>D: Write stable(B, previous=A) and flush
    W-->>B: Commit, allow normal writes and UI
    W->>W: Repair Shell and clean by retention set
  else Launch failure or timeout
    W->>W: Confirm B exited and quarantine failed release
    W->>D: Write stable(A) at higher generation
    W->>A: Restart old version per user policy
  end
```

## 2. Two state slots and invariants

Before mutations open the lock file outside the root via [CreateFileW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew) with `OPEN_ALWAYS` and share mode 0. On contention wait a bounded time or return Busy. Installation, activation, recovery, self-update, removal and garbage collection share this lock. Launcher briefly holds it for version selection and child creation. During a trial Worker starts B directly to avoid reentering Launcher and waiting on its own lock. Normal launches can queue via IPC or display update status during long transactions.

The lock serializes writers. Durable records determine outcomes after a writer exits unexpectedly.

```json
{
  "schema": 1,
  "installKey": "<installation-key>",
  "generation": 42,
  "phase": "trial",
  "tx": "<uuid>",
  "active": {"tree": "<B>", "engine": "<W2>"},
  "previous": {"tree": "<A>", "engine": "<W1>"},
  "launchAbi": 1,
  "dataSchema": 3
}
```

- Production records use an envelope with fixed magic, length and SHA-256 over the original record bytes. Use a strictly increasing u64 generation and reject overflow. Slot number equals generation mod 2. The experiment models the same selection rule using a simplified JSON envelope.
- Write **the other slot** each time, keeping the highest valid slot intact. Call [FlushFileBuffers](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers), close, reread and compare with expected content. A failed operation may still have changed disk state. Reread both slots before deciding. On flush failure withhold external acknowledgment even if the contents look valid, until persistence succeeds on retry or repair takes over.
- The record digest detects truncation or corruption. A separately signed manifest and trusted policy authenticate executables. Records reference only verified releases for this instance. Never resolve an arbitrary absolute path outside R or a user-entered version directly into an executable.
- `stable` permits normal launch. `trial` identifies a candidate only the exclusive maintainer may start. `removing` records accepted removal and bars all app launches. A first-install trial has empty previous. On failure report incomplete installation and avoid guessing a version from disk.
- Retain the latest confirmed tree, its immediate fallback and all versions in use. Before another trial verify that both generations can read each other's data. Track app, engine, data format and Shell together by generation. Never combine independently selected highest-numbered Worker and app versions.
- Windows provides no single transaction across these file writes, directory renames, registry and app database. Persist tree files and manifest before committing the selection record. After restart, a missing or invalid referenced tree allows only a verified, data-compatible fallback. Test power-loss ordering on target storage.

### Crash recovery algorithm

```text
recover()   // Exclusive lock held, previous writer no longer holds it
  If a confirmed external removal receipt exists → continue uninstall and block launch
  Decode both slots and check length, digest, instance, generation, slot, phase and protocol
  Future protocol or semantic conflict → preserve evidence and require compatible repair
  No usable record → distinguish blank first install from damage requiring repair
  s = structurally valid record with highest generation
  if s.phase == removing → continue uninstall
  if s.phase == stable and verify(s.active) and canReadData(s.active)
      Reconcile Shell and unfinished events, then return s.active
  Confirm remaining candidate processes have stopped writing app data, otherwise Busy
  if verify(s.previous) and canReadData(s.previous)
      Quarantine s.active and write stable(previous) at a higher generation
      Reconcile Shell and return previous
  Keep stopped and return RepairRequired
```

Verify manifest signature, installation identity, engine, entry point and required files. Start with full verification for simplicity. If cold starts of large apps cost too much, measure before designing cache invalidation. A `.complete` marker alone is insufficient. Avoid arbitrary historical trees when a record is damaged. If all records are corrupt, require trusted Setup or an authenticated replacement package for repair and preserve app data.

### Recovery after an interrupted commit

| Point | Slot 1 | Slot 0 | Next process selects |
|---|---|---|---|
| Initial | g1 stable A | Empty | A |
| B sealed, trial half-written | g1 stable A | Invalid | A |
| B in trial or just sent Ready | g1 stable A | g2 trial B, previous A | A |
| Writing g3 after truncating g1 | Invalid | g2 trial B, previous A | A via the reference in g2 |
| Commit durable before notification to B | g3 stable B, previous A | g2 trial B | B, relaunch completes the handoff |
| B files damaged | g3 stable B, previous A | g2 trial B | Verify A and data, return to A and write g4 |
| Both slots damaged | Invalid | Invalid | Stop automatic launch and repair |

Until commit, B may perform only read-only or disposable preparation. If Worker disconnects after Ready, B must stop waiting and exit without enabling writes. On recovery Worker first waits for residual children to exit so A and B never write the same database concurrently. If the latest stable slot persisted but acknowledgment was lost, Launcher starts B from that record without replaying commands with side effects. See the [child process experiment](06-lab.md).

## 3. Operation paths

### First installation and overwrite

1. Setup performs a self-check and read-only preflight of architecture, OS, space, dependencies and identity. For v1 prefer self-contained apps or runtime detection with a clear missing-dependency error. Later a signed dependency catalog can specify publisher, hash, detector and fixed arguments. Third-party installation remains separate from the product transaction.
2. Lock the installation and reread state. Refuse overwrite of a nonempty root without matching identity and ownership evidence. For matching identity, repair the same version, upgrade to a newer one and require separate downgrade policy. Finish any external pending uninstall receipt first. Preserve identity through rebranding.
3. On first install write initial installation metadata and verified Launcher. Materialize Full into private stage, verify and seal the tree and engine. Establish recoverable state. Until a version is confirmed only trusted Setup may take over repair.
4. For interactive first install, trial launch, confirm, write stable state and register Shell in that order. With no launch requested or enterprise silent installation, default to file checks and declared headless self-tests only. Write `stable` with `health=unprobed` and record health on first normal launch. Guide first-launch failures to repair since there may be no prior version. For silent upgrades **with an existing version**, prefer deferring activation to next launch.
5. Preserve the app and pending repair record on any Shell failure. Expose app usability and outstanding integration repair separately in status. Keep app data out of the installation root.

### Download and staging

```text
check → verify feed → filter identity/arch/os/rollout → plan
stage → reserve tx → fetch .partial → verify object → seal cache
      → extract private stage → validate target tree → persist ticket
apply → lock → revalidate generation & authorization → quiesce → trial → stable
```

- Avoid holding the installation lock through slow downloads. Use short download leases and isolate temporary files by tx. Reacquire the lock before publishing into cache or stage. Check instance existence, absence of removal, unchanged generation and current target authorization. Uninstall can revoke all leases. Discard callbacks without a lease.
- Resume via Range and If-Range only with matching strong ETag and total length. Rewrite from the start on 200. Validate range start and total length on 206. Always recompute the whole digest. Use bounded backoff for network errors and stop immediately on signature failure. Cancellation cleans only this tx and protects other transactions' base packages.
- Apply must reverify the on-disk candidate. Recheck space, data compatibility and withdrawal policy before switching. Protocol v1 rejects a missing requested package without searching for the highest version.
- With `restart=false`, retain A and persist an authorized Ticket for next launch. Once Launcher takes the lock, hand off to Worker for trial. For an expired or revoked ticket, launch A and check again. Avoid a visible launch of B while restart is disabled.

### Process coordination and health checks

- Ask all registered windows, tray and background components via IPC to prepare for exit. Each may report unsaved work. Wait with [WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject) on real handles and distinguish signal, timeout and error. Start with a configurable 60-second limit. Defer on timeout and avoid terminating processes globally by image name.
- When multiple app instances or login sessions share one user root, lock and registration scope must cover all relevant processes. Exclusive lock ownership alone tells us nothing about app exit. Prevent old workers and trial processes from modifying the same data concurrently. Defer old-tree cleanup if external programs still hold files.
- Use [CreateProcessW](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw) with an explicit absolute lpApplicationName, separate working directory and properly escaped mutable command line. Inherit only allowlisted handles. Pass a controlled pipe handle and tx to the trial child. Authenticate the responding process. An ordinary CLI argument cannot authorize commit. Test empty strings, Chinese text, quotes, trailing backslashes, long paths and file-association arguments.
- Suggested readiness requires successful DLL and runtime loading, readable required resources, supported data schema and critical UI or service initialization. Start with 30 seconds and let slow apps declare a limit. Keep optional network services outside offline readiness. Withhold confirmation on timeout, abnormal exit, version mismatch or protocol error. Record failed target digest and reason. Disable automatic retry of that digest by default.
- In v1 automatic fallback covers **pre-confirmation** failures by default. Handle later crashes through manual recovery or a newer release. Any future consecutive-crash rollback needs rules for observation window, normal exit, user closure and data reversibility.

### Data migration

If A reads and writes 3 while B reads 3 and 4 but still writes 3, automatic rollback is safe with respect to these schemas. If B writes 4 and A cannot read it, postpone irreversible migration, provide a verified snapshot with rehearsed restoration or explicitly disable automatic rollback. Avoid destructive migration before Ready. Use a separate copy for migration tests during preparation. Commit database version markers and schema changes together in a database transaction. Snapshot restoration can overwrite newer user data and requires explicit approval. Code rollback only selects an application version.

### Worker self-update and Launcher compatibility

Worker W1 uses the old protocol to download and verify a Full containing W2. Before switching, W1 extracts it, checks W2 signature and compatibility and starts W2 for a side-effect-free self-test. Version 1 allows only formats W1 understands and can commit. The record pairs B/W2 and A/W1. W1 exits after completing the operation. The next maintenance run uses W2. Identical engine filenames can live under distinct digest directories. W1 never overwrites itself while running.

For a change beyond the old protocol, first ship a transitional Worker in the old format, then deliver the new format on the next update. When Launcher ABI is insufficient, require a new Setup before making either state slot unreadable to the old Launcher. Update Launcher through a separately signed Setup once handles are free. Retain the old file, verify replacement and only then permit app updates requiring the new ABI. Even with [ReplaceFileW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-replacefilew) for a single file, inspect return values and leftovers. Cross-directory and registry consistency need separate handling.

### Shell and uninstall

1. Use [IShellLinkW](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ishelllinkw) and IPersistFile to create user shortcuts pointing at Launcher under R. Set a stable [AppUserModelID](https://learn.microsoft.com/en-us/windows/win32/shell/appids) through the property store and match it in the app process. Launcher sets actual cwd. Forward file associations and startup through Launcher only on opt-in.
2. Add links only on first installation or explicit new intent. Track created locations and target fingerprints. Respect user deletions, edits and third-party links sharing the name. Register `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\<installKey>`. Quote Launcher correctly and separate normal and silent commands. Derive DisplayVersion, DisplayIcon and EstimatedSize from confirmed state.
3. Use the same maintenance entry for removal. Confirm instance and data choices, lock, revoke download leases and coordinate exit. Prepare a trusted cleaner outside the root. Persist removal intent and a removing record to block concurrent launch. Once written, the external receipt takes precedence until root cleanup completes.
4. The cleaner reacquires the lock, verifies receipt, identity and actual root path and waits for Worker and Launcher exit. Remove only owned files and registrations. Never follow links into other trees. Preserve and report unknown files. Retry locked remnants within limits and keep a working removal retry entry or signed Setup repair path. Remove uninstall registration and receipt only after successful cleanup. Later maintenance can reclaim the cleaner. Repeated uninstall must be safe.
5. Keep Data by default. Process explicit data deletion separately after checking instance and actual directory. Exclude shared runtimes, other instances and other users' files.

## 4. Diagnostics and product acceptance

Use stable public result codes alongside internal errors, phase, Win32 code and retry eligibility. Each JSONL event should include UTC, tx, installKey, process role, phase, generation, source and target versions, duration, byte count and result. Limit log size and retention. Redact paths and user identity according to support needs.

| Proposed exit code | Meaning | Automation response |
|---:|---|---|
| 0 | Requested operation complete | Use status to distinguish staged, active and uninstalled |
| 10 / 11 | Cancelled / unsaved work or contention | Avoid overwrite and await explicit retry |
| 12 | Expired ticket or stale plan | Check again |
| 20 / 21 | Incompatible / dependency missing | Report platform or runtime requirements |
| 22 / 23 | Insufficient space / download failed | Clean cache or retry by policy |
| 30 / 31 | Trust or integrity failure / invalid path or package | Stop this target and retain safe diagnostics |
| 40 / 41 | Trial failed and recovered / no fallback, repair required | Launch A or direct user to trusted Setup respectively |
| 42 / 43 | Integration needs repair / uninstall remnants | Continue reconciliation for the matching tx |
| 3010 | Dependency requires system reboot | Defer app commit and recheck after reboot |

### Implementation milestones

| Phase | Minimum deliverable | Evidence required before merge |
|---|---|---|
| M0 | format, planner, trust policy and pure state selection | Shared reference fixtures reject wrong architecture, invalid order, duplicate keys and illegal paths |
| M1 | pack, inspect, Full, Setup, Launcher, HKCU and uninstall | Offline install and launch on a clean VM, silent operation, safe reinstall preserving user files and repeatable uninstall |
| M2 | Signed feed, static source, download, locks, trial, rollback and status | Upgrade A to B, launch A offline, recover interruptions without a launch gap and avoid loops on corrupt B |
| M3 | Worker self-update, repair, diagnostics bundle, staged rollout and CI publishing | Reversible W1→W2, failed publication exposes no missing objects and old Launcher rejects incompatible formats |
| M4 | Delta based on measured gains and ARM64 | Compare complete file sets on both version paths, select architecture on hardware and leave A unaffected by Delta fallback |
| Separate project | MSI and machine-wide installation | Independent ownership, elevation and policy review. Never run administrator code directly from ordinary user-writable cache. |

### Test matrix

| Scenario | Fault injection | Required assertion |
|---|---|---|
| Directory switch | Exit Worker before and after each write, flush, rename, launch and confirmation | Select only complete authorized versions, otherwise repair |
| Power loss | Force VM power off, reboot and cut power again | Inspect both slots, trees, app data, receipts and logs. Verify repeatable recovery. |
| Concurrency | Simultaneous launches, two SDKs, Setup racing uninstall, download completion during uninstall | One writer. Late transactions cannot revive a removed instance. |
| Contention | Open old DLL, external lock, antivirus scan, app refuses exit | Spare unrelated apps and protect the only fallback |
| Network | Offline, loss, truncation, changed ETag, 404, expired feed | Bounded retries, no partial activation and old version remains usable |
| Identity and signatures | Wrong product, architecture or signer, expired signing policy, replayed feed | Reject before execution or root writes with clear reasons |
| Archive | Duplicate, escape, reparse point, trailing dot or space, size limits exceeded | Zero writes outside bounds. Clean only this transaction on failure. |
| Data | Trial timeout, crash before Ready, lost post-commit message, incompatible database | Only authorized version writes. Block incompatible rollback. |
| Shell | Delete desktop link, rename title, collide with third-party link, deny HKCU writes | Preserve user edits and allow retry |
| Lifecycle | Silent install, repair over existing app, Chinese and quoted arguments, repeated uninstall | No unexpected UI, preserve arguments and keep Data by default |
| Delta | Missing edge, damaged source, extra or absent output files, patch tool error | At most one Full fallback to the same target and none on cancellation |
| Publishing | Two CI jobs, partial uploads, stale client cache after feed switch | Every visible feed can retrieve every referenced object |

This matrix describes future acceptance work. Chapter [06](06-lab.md) documents the experiments run so far. Full Windows integration coverage remains outstanding.
