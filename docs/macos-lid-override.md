# Personal macOS lid-close override

Open **Settings → Alerts** and click **Start Helper**. macOS asks for administrator authorization. The helper runs as a system LaunchDaemon and accepts only renew or release requests from the installing user. **Stop Helper** disables the service across reboots and restores sleep if the helper owns the override.

For a Terminal fallback, run `bash scripts/install-macos-lid-helper` from this checkout as the logged-in user. Use `--stop` to stop it without removing its files.

Enable both keep-awake toggles under **Settings → Alerts**. The lid override is separately off by default. While it is active, macOS can skip its emergency sleep path. Keep an awake MacBook ventilated.

The helper restores sleep at 30% on battery, at serious thermal pressure, or if it cannot read power state. Following a battery cutoff, reconnect power to allow another hold. A hold expires five seconds after the last renewal. The helper keeps a recovery record across its own restarts. After restoring sleep, it asks macOS to sleep an already-closed MacBook when macOS reports that the lid normally causes sleep.

**Herdr → Agent Keep Awake → Reset Sleep Now** releases Herdr's hold. If a separate process already disabled system sleep before Herdr requested it, Herdr leaves that setting under the other process's control. Use `bash scripts/install-macos-lid-helper --remove` to stop and remove the helper. Removal restores sleep if the helper has an outstanding recovery record.
