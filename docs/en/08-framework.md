# 08 · From the xdialog event loop to an installer UI

This chapter follows the Windows Fluent path in xdialog 4.1.2. Sections 1–5 describe upstream code, 6 reports local measurements and 7–9 propose a flup design. See [07](07-fluent.md) for drawing and [02](02-windows.md) for fallback. **Recreating a dialog must never replay an installation action.**

## 1. Thread ownership, wakeups and results

`XDialogBuilder::run_result` runs application main on a worker and keeps the original thread for the window loop. OnceLock installs a single handler. A second registration cannot replace it. Worker exit sends ExitEventLoop. Keep one builder across pages. An existing winit loop can use `winit-host` to forward events and combine deadlines. [mod.rs L77-141](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/mod.rs#L77-L141) · [channel.rs L16-43](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/channel.rs#L16-L43) · [host.rs L1-26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/host.rs#L1-L26)

- `InboxHandler::send` enqueues an mpsc request before coalescing wakeups with `wake_pending.swap(true)`. `begin_drain` clears the flag before draining so concurrent arrivals can wake the loop again. Each progress message still occupies a queue entry. Runtime shutdown closes windows and the inbox and rejects pending opens to release waiters. [channel.rs L51-122](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/channel.rs#L51-L122) · [runtime.rs L151-200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L151-L200) · [runtime.rs L580-586](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L580-L586)

- `show_message` allocates an ID and a one-shot reply. Poll, wait or await the proxy. An already available answer is returned immediately. Blocking the UI thread for a pending answer yields `BlockingCallOnUiThread`. Timeout tries to store TimeoutElapsed and request closure. Dropping the proxy also closes it. Silent mode is a distinct result and grants no consent. [message.rs L121-211](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/message.rs#L121-L211) · [lib.rs L48-84](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/lib.rs#L48-L84)

- Progress opened from another thread waits for opened. Send SetProgressValue, SetProgressText or SetProgressIndeterminate by ID. On the UI thread the call returns before opened, so a proxy cannot prove visibility. A callback receives a non-owning proxy. True keeps the window, false or panic closes it. Signal cancellation and return without joining the downloader. [progress.rs L110-179](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/progress.rs#L110-L179) · [dialog.rs L451-489](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L451-L489)

## 2. From a hidden window to first presentation

1. Runtime tracks dialog IDs separately from WindowId. Resolve the text system, initial monitor scale and height budget. Normalize newlines in DialogContent and start progress at zero. Measure before creating a hidden non-resizable window. Windows combines a custom client area with system shadows and corners. [runtime.rs L351-449](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L351-L449) · [dialog.rs L54-85](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L54-L85)

2. Put WindowId in retired so a late Destroyed after a failed open cannot leak to the host. Set the title bar theme and attach AccessKit and WindowSurface before showing. Use the actual scale and client size, requesting correction if needed. Call `frame()` immediately after `set_visible(true)` because presenting to a hidden window may do nothing. [runtime.rs L445-482](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L445-L482) · [dialog.rs L268-278](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L268-L278)

3. Only after first present does the runtime take the callback, register the window and acknowledge opened. Earlier construction failures can transfer the intact request to Win32 in Auto. Later presentation errors trigger resource recreation and a warning if still unsuccessful. Do not assume a backend switch or a failed installation. `finish` sends a result only while the result slot is empty. [runtime.rs L299-338](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L299-L338) · [runtime.rs L592-609](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L592-L609) · [dialog.rs L482-492](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L482-L492)

## 3. Frame scheduling and idle time

`run_pass(sizing)` projects content into DialogView, reuses shape and hit buffers and calls theme.ui once for desired size, part bounds, drawing commands, hits and button order. Interaction state survives the pass. Queue a size correction only when the largest scaled dimension change exceeds half a physical pixel, avoiding oscillation at fractional DPI. [dialog.rs L239-323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L239-L323)

- Skip presentation only on a **self-scheduled** frame after a successful present when size, scale, clear color and display list match. External repaint requests still matter. Recompute hits and scheduling. Unchanged text short-circuits set_text. An appearance change resets tweens to avoid mixing palettes. [dialog.rs L307-323](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L307-L323) · [dialog.rs L521-558](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L521-L558)

- The baseline is 16,667 µs. Normal motion uses the slower of baseline and monitor cadence. Smooth motion follows the monitor when known. On a 144 Hz display the intervals are about 16.67 and 6.94 ms, on 30 Hz both are 33.33 ms. The monitor query is cached for one second. Keep the earlier deadline as anchor if less than one interval late, otherwise restart at now. [clock.rs L1-13](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/clock.rs#L1-L13) · [clock.rs L72-123](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/clock.rs#L72-L123) · [runtime.rs L618-630](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L618-L630)

- about_to_wait drains messages and accessibility actions before checking every window. Request redraw for due frames and choose the nearest future deadline or Wait. Skip occluded and zero-sized windows. Redraw when revealed. Animation uses time, so tests can inject a frozen clock. [runtime.rs L151-200](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L151-L200) · [runtime.rs L227-247](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L227-L247) · [event_loop.rs L114-124](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/event_loop.rs#L114-L124)

## 4. One activation path for pointer, touch and keyboard

- WinitInput keeps a pointer, Shift state and a single touch ID per window. Divide pixel wheel deltas by scale and convert lines to 40 logical pixels. Canceled touch releases far outside the window, then clears the pointer. A primary press outside widgets can drag the borderless window on Windows. [input.rs L67-155](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/input.rs#L67-L155) · [runtime.rs L227-263](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/runtime.rs#L227-L263)

- On press, scan the last hit list backwards and store the topmost ID. Release activates only that same ID while inside. Losing focus cancels the press. Dragging out and releasing does nothing. A release can arrive before the next frame, so hover color cannot decide a click. [dialog.rs L332-408](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L332-L408)

- Tab and Shift+Tab wrap in visual order. Horizontal arrows stop at the ends. Enter ignores repeat and uses focus before the default. Space commits on release only if focus is unchanged. Escape returns WindowClosed without a button index. Up/down scroll 40, paging scrolls 90% of client height. Home/End send a large delta constrained by layout. [mod.rs L66-74](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/fluent/mod.rs#L66-L74) · [keyboard.rs L74-146](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/keyboard.rs#L74-L146)

**Integration trap.** The helper sends `[no, yes]` and accepts ButtonPressed(1). The Velopack confirmation wrapper sends `[ok_label, cancel_label]` and accepts index 0. Fluent messages emphasize the last API button by default. Bind action IDs per request. Default, leftmost and affirmative are independent properties. [message.rs L71-88](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/message.rs#L71-L88) · [dialogs.rs L99-110](https://github.com/velopack/velopack/blob/8d2844f324a69bd848719ef465b1ae12c5060524/src/l18n/src/dialogs.rs#L99-L110)

## 5. The accessibility tree is another rendering output

Root node 1 is AlertDialog or Dialog. Its name comes from title or the heading if blank. The description joins heading and body. IDs 2–5 denote heading, icon, body and progress. Buttons use `100 + API index` in display order. Focus defaults to the root when no valid button has focus. Multiply bounds by ppp. Determinate progress exposes a rounded 0–100 value and percentage text. Indeterminate progress omits numeric values. [a11y.rs L30-130](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/a11y.rs#L30-L130)

AccessKit actions queue a wakeup. Click and Focus converge on activate and keyboard.focus on the UI thread. Build trees only for active assistive technology and skip identical updates. Stock icon labels Information, Warning and Error are English literals. A locale switch cannot translate them. Provide localized semantics in flup, repeat essential warnings in body text and test with a screen reader. [a11y.rs L142-254](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/a11y.rs#L142-L254) · [dialog.rs L439-473](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/dialog.rs#L439-L473)

## 6. Measurements from 48 offscreen frames

Use the controls at the top of [07](07-fluent.md). Real `OffscreenDialog` instances render through the shared Dialog path into WIC on Windows. Four locales × two scales × six states, dark theme without a system palette. Open at t=0, enqueue input, sample 0.02 and 0.52 seconds and save the latter. The fixture excludes the non-client area, shadows, actual monitor changes and screen reader output. [offscreen.rs L52-116](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/offscreen.rs#L52-L116) · [offscreen.rs L135-182](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/offscreen.rs#L135-L182)

| Locale | Pixels at 100% | Pixels at 150% | Left primary button in logical units |
|---|---|---|---|
| zh-CN | 386 × 200 | 579 × 300 | 24, 144, 165, 32 |
| zh-TW | 404 × 200 | 606 × 300 | 24, 144, 174, 32 |
| ja | 544 × 206 | 816 × 309 | 24, 150, 244, 32 |
| en | 534 × 200 | 801 × 300 | 24, 144, 239, 32 |

Japanese body text wraps to two lines. Its height of 38 exceeds the 32-unit icon row by 6. The simplified Chinese left edge at 150% is 36 physical pixels for 24 logical units. The probe asserts API index 1 is leftmost, initial Enter returns 1, Tab then Enter returns 0 and releasing the primary button inside returns 1. The tree reports 64% for 0.64. Results depend on copy, fonts and OS. Run this command from the repository root. Private test hooks are for validation only.

```powershell
cargo run --locked --manifest-path lab/fluent/Cargo.toml
```

## 7. What flup can reuse and what it must own

**Choose by interaction complexity.** Wrap the public xdialog API for prompts, errors and progress with changing text. A path editor, license checkbox, component picker, inline validation or navigation needs a persistent window. Use WinUI 3 controls or your own renderer. `winit-host` integrates event loops but exposes no custom FluentTheme, Ui or Widget API. Keep `__test` out of production and never use captured bitmaps as controls. [lib.rs L8-44](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/lib.rs#L8-L44) · [host.rs L1-26](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/host.rs#L1-L26) · [theme.rs L199-244](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/theme.rs#L199-L244)

Use six explicit contracts. The worker must know cancellation policy, current phase and recovery steps even if rendering disappears.

```text
Engine       execute(command, tx) -> Result + ordered events
Coordinator  reduce(state, event) -> (state, effects)
ViewModel    project(state, locale, capabilities) -> immutable page
Layout       measure(page, fonts, scale, viewport) -> geometry + hits + semantics
Presenter    present(scene, surface) -> shown | transient | unavailable
Host         poll(deadline) -> input | dpi | resize | a11y | close
```

- Engine owns files, locks, verification and persistence. Coordinator is the sole writer of flow state and turns Start, Cancel and Retry into versioned commands. ViewModel stores action IDs, resource keys and arguments. Never infer an action from translated labels. Share stable node IDs and geometry across drawing, input and accessibility.

- Host owns Windows lifetime and focus. Prefer a platform text control for editable fields. Test IME composition and candidate placement, clipboard, selection, screen readers, shortcuts and high contrast. The xdialog key set covers navigation and activation, so it cannot implement a text editor alone. [input.rs L10-24](https://github.com/velopack/xdialog/blob/e7772b0101097112b38e54de378bcdd580d3bca2/src/backends/gui/input.rs#L10-L24)

## 8. Page transitions, cancellation and fallback

Separate durable transaction data from transient view data. InstallerSnapshot holds tx, generation, seq, phase, completed, total, canCancel, errorCode and allowedActions. ViewState holds scroll, hover, draft input and language. Pointer focus does not need to survive recovery.

```text
Welcome → Options → Preflight → Staging → Switching → AwaitReady → Complete
                       ↓           ↓          ↓             ↓
                     Blocked    Canceling    Repair       Rollback
```

1. Welcome and Options edit a draft. Next validates and freezes the target. Preflight checks architecture, space, dependencies and permissions. Blocked allows edits or retries without touching the existing app. If consent or deletion fields cannot be rendered, stop and provide an accessible alternative.

2. Staging may replace older progress snapshots. Start with ten updates per second per phase. Errors, prompts and terminal outcomes are lossless. Hide percentages when total is unknown. Only a phase change resets progress. Reject stale sequence numbers and regressing byte counts within a phase.

3. Close, Escape and Cancel all request cancellation. Disable repeats, show Canceling and wait for worker cleanup before Canceled. In a race with Switching the worker can reply TooLate and the UI resumes observation. Disable cancellation during activation or database commit. Never cancel by killing the process.

4. AwaitReady can still roll back. Show success only after persisting stable. A shell-only failure means usable with repair pending. Retry integration separately. If no verified fallback exists, offer repair and redacted logs. Reconnect by reading a snapshot then subscribing from seq + 1.

5. Carry `(tx, generation, pageEpoch, actionId, requestId)`. Execute a requestId once. Recreating a window increments pageEpoch to reject late clicks. First-frame failure can fall back to a native prompt. Never silently accept missing form options. Fallback consumes the same snapshot and never reissues the install command.

## 9. Contributor acceptance tests

- **Logic.** Replay cancellation and switching in both orders. Require one terminal result. Replay old progress, callbacks and simultaneous pointer and keyboard activation. No second install may start. Translation changes projection only, never action IDs.

- **Offscreen.** Compare frames, button bounds, focus IDs, outcomes and semantic trees at 100%, 125%, 150% and 200%. Include wrapping, mixed scripts, long paths, zero progress and errors. Compare semantics and geometry before pixels on matching fonts. The current probe covers 100% and 150%.

- **System.** In a VM test cross-monitor DPI, keyboard-only operation, Narrator, theme changes, high contrast, RDP, software rendering, failed device creation, device loss and UI reconnection. Log tx, sequence, backend, fallback reason and first-frame time. Browser screenshots cannot verify these cases.
