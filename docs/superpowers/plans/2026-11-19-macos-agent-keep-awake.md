# macOS Agent Keep-Awake Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Let an opt-in Herdr app keep a Mac awake during local agent work and restore normal sleep on manual reset or when work ends.

**Architecture:** A process-wide controller consumes current local terminal status from the app's Core feed. A macOS backend owns the sleep assertions and reports whether lid-close protection is available.

**Tech Stack:** Rust, GPUI, Core's existing terminal events, macOS IOKit.

**Spec:** [App-owned keep-awake design](../specs/2026-11-19-macos-agent-keep-awake-design.md).

## Global Constraints

- Personal branch in `herdr-app`. Existing `hc` protocol and installed data remain compatible.
- Off by default. Manual reset releases protection for the current work and keeps the opt-in preference.
- Docked and undocked use, including battery and no external display, is the goal. Keep macOS emergency sleep protections and screen locking.
- Keep application tests on a scratch home and core session. Any physical lid test needs a person to close and reopen the lid on the target Mac.

## Review Focus

- A restored terminal with no program or a remote mirror must never hold local sleep.
- Reset during overlapping work must persist through duplicate events and must clear after the count reaches zero.
- Losing the feed must stop renewals. A new snapshot is authoritative when the feed returns.
- Quit, forced exit, and loss of a helper must restore sleep within the documented cleanup interval.
- An unplug during an undocked run must neither drop verified protection nor leave protection shown when it is unavailable.

## Task 1. Local activity and reset

**Files:** `src/hc.rs`, new `src/macos/keep_awake.rs`.

**Interfaces:** Add `EventLines::has_local_work(&self) -> bool`. The controller takes `Option<bool>` for live work and treats `None` as an unavailable feed. Its reset and resume actions affect only the current hold.

- [x] Add an `EventLines` test with local `t1`, a remote `box/t1`, a named child, and a retained terminal with no live program. Verify only live local `working` records return true. Run `cargo test --locked local_work` and confirm the new test fails before implementing the predicate.
- [x] Add controller tests using an in-memory hold. Verify off by default, one acquisition for duplicate and overlapping reports, release on the last working record, reset through repeated working events, explicit resume, reset clearing at zero, and release when the source becomes unavailable. Run `cargo test --locked keep_awake` before and after implementation.
- [x] Include the verified activity and control logic in the idle-sleep milestone commit.

## Task 2. App preference and supported idle assertion

**Files:** `src/main.rs`, `src/window.rs`, `src/settings.rs`, `src/macos.rs`, `src/macos/keep_awake.rs`, `src/commands.rs`, `defaults/AGENTS.md`, `src/SKILL.md`.

**Interfaces:** Add `Person::keep_awake_while_agents_work: bool` with default `false`. Add macOS commands `app.reset_sleep` and `app.resume_keep_awake`. Use a process-global controller initialized at GPUI startup and dropped on quit.

- [x] Add coverage that reading an old settings file defaults to false and that the two actions dispatch to the controller. Verify the tests fail before adding the setting and commands.
- [x] Use the existing app terminal subscription to feed current snapshots and disconnects into the process-global controller. Wire enablement, reset, resume and quit. Use `kIOPMAssertionTypePreventUserIdleSystemSleep` and release via IOKit. Keep layout changes outside the hold lifecycle. Document the setting, actions, and idle-only status.
- [x] Run `cargo test --locked` on macOS. In a scratch app and core session, verify one Herdr assertion with `pmset -g assertions` during work and zero after reset, end of work, opt-out or quit. Commit this milestone with verified idle-sleep coverage.

## Task 3. Undocked lid-close support

**Files:** `src/macos/keep_awake.rs` and a narrowly scoped macOS platform component only if a verified candidate needs one.

**Interfaces:** The controller requests idle protection and receives either idle-only or verified lid-close capability from the backend. Backend failure publishes idle-only status and preserves reset.

- [ ] Start with a bounded hardware experiment. Verify baseline lid sleep undocked on battery, compare workload heartbeat and power logs while testing a lid-specific mechanism, and verify normal sleep resumes when that mechanism ends. Repeat docked and during unplug. Check release on forced exit and confirm that macOS can still perform emergency sleep using OS semantics and supported diagnostics.
- [ ] Use Apple XNU source to rule out the system-wide sleep kill switch if its setting bypasses emergency checks. The private clamshell selector sets powerd's shared state bit. It qualifies only if there is a reliable, bounded release mechanism that does not clear another owner's hold. A successful setter return alone proves neither lid behavior nor cleanup. [XNU sleep checks](https://github.com/apple-oss-distributions/xnu/blob/f6217f891ac0bb64f3d375211650a4c1ff8ca1ea/iokit/Kernel/IOPMrootDomain.cpp#L7666-L7721) · [XNU clamshell selector](https://github.com/apple-oss-distributions/xnu/blob/f6217f891ac0bb64f3d375211650a4c1ff8ca1ea/iokit/Kernel/RootDomainUserClient.cpp#L525-L529)
- [ ] For a qualifying mechanism, add tests for release on reset, app and backend failure, concurrent claims, and power-source changes. Make those tests fail before the backend implementation and pass after it. Record only verified Mac configurations and retain the idle-only status on unsupported ones.
- [ ] Run `cargo test --locked`, the documentation check, and the scratch and physical acceptance cases before committing. If no mechanism meets the constraints, report the concrete gap and keep the verified idle-only behavior.


## Local implementation result

The idle-sleep milestone uses its own app-lifetime subscription on the existing Core connection. The desktop app stays alive when hidden and may stay alive after its last window is removed. The menu controls are app-wide. Command-line controls use the existing window request path. The controller renews a 35-second IOKit assertion from subscription activity, including Core's 15-second heartbeat.

The full macOS suite and an isolated app/Core smoke passed. The smoke observed the Mac power assertion across preference changes, overlapping agents, reset, resume, completion, quit, a suspended app exceeding the timeout, heartbeat recovery, forced exit, Core restart, and removal of the last app window. The Rust tests used a scratch temp directory because macOS denied an existing screenshot fixture's write under the default temp folder.

Undocked lid-close support remains open. Apple's power daemon checks a private entitlement for an assertion that applies on lid close. The private selector writes a bit shared with powerd and provides no per-client release. The system-wide sleep switch precedes emergency sleep checks in XNU. The implemented fallback uses the process-owned idle assertion. [Apple power daemon entitlement check](https://github.com/apple-oss-distributions/PowerManagement/blob/d415e45501842834a280930c3eed9186544a67f0/pmconfigd/PMAssertions.c#L2571-L2578)
