# Keep a Mac awake while Herdr agents work

## Behavior

- Off by default. Opt in on each Mac through an app preference. Explain any administrator setup the user needs for undocked lid closure.
- While the app is running, keep the Mac awake while any live terminal hosted locally reports `working` in its root status or a named child record. This includes sub-agent terminals and terminals outside the visible layout. Remote agents and terminal records without a live program do not count.
- Support docked and undocked use, including on battery without an external display. Display timeout and screen lock continue independently. Keep macOS emergency sleep protections.
- Release on the last working agent leaving that state, app quit, or disabling the preference. Re-evaluate after reconnect and release expired claims when the app cannot verify activity. App and helper failures must have bounded cleanup.
- **Reset sleep now** releases Herdr's hold and suppresses automatic reacquisition until the working count returns to zero or the user explicitly resumes. The opt-in preference survives reset. Preserve Apple menu Sleep where the mechanism permits it. Any limit to manual Sleep must be disclosed before the user enables the override.
- Show when Herdr has only idle-sleep protection so the user can tell whether closing the undocked lid may interrupt the run.

## Approaches

- **App-owned policy with a macOS backend (selected).** Use the live terminal snapshot and status events already received from `hc`. Keep the hold process-wide and independent of visible layouts and windows while the app runs. This keeps the feature in `herdr-app` and uses the current core protocol. The tradeoff is that quitting the app ends protection even if an agent keeps running.
- **Layout mod.** The terminal API supplies the data, but mods start when their block first shows, and layout switches can tear down copies. This leaves gaps unless users ensure a mod is present and started in every layout.
- **Core-owned policy.** The terminal runtime can protect work even after app quit. It would move implementation and release work to the separate `herdr-core` project. The app is the selected owner.

## Implementation boundary

Use the app's existing event feed in `hc::EventLines`. It already applies status changes and retains named records. Derive local work from live terminal records before layout ownership or display status is applied. Use a single controller per app process. Keep OS calls behind a small macOS module and share only the local work decision and controls with the app. Use existing settings, with a macOS menu action proposed for manual reset. Document the setting and action in the shipped guides if adopted.

Research and verify the closed-lid behavior on physical hardware before committing to a backend. A public assertion covers idle sleep. If undocked behavior requires a system-wide override, require an explicitly installed helper, expiring claims, and recovery of the prior setting on reset and failure. Support overlapping app instances without restoring sleep while another valid claim remains. The first hardware check must establish that emergency sleep can still occur. [Apple idle assertion documentation](https://developer.apple.com/documentation/iokit/kiopmassertiontypepreventuseridlesystemsleep) · [Apple closed-lid setup](https://support.apple.com/en-us/102501)

The app changes its own process lifecycle and machine sleep behavior. It receives status even when no mod is watching. The current mod lifecycle cannot reliably cover inactivity across layouts or app shutdown. Under the repository's app-core rule, discuss this native change, setting, and command with Can and wait for approval before implementing.

## Verification

- With an isolated app home and core session, cover two local agents, a remote agent, a named child, exit and clear, stale reports, status feed reconnect, layout changes, and manual reset while an agent still works.
- On a physical MacBook, confirm work progresses with the lid closed while docked and undocked on battery, including an unplug during work. Verify screen lock, release after work stops, manual reset, quit, and recovery after app or helper loss.
- Keep regular sleep with the preference off. Confirm the app still accepts terminal status from supported released cores.
