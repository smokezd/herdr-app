#!/bin/bash
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin

[[ $EUID -eq 0 ]] || exit 77
/usr/bin/install -d -o root -g wheel -m 0700 /var/db/dev.herdr.lid-override

manage() {
    set -euo pipefail
    export LC_ALL=C
    local label=dev.herdr.lid-override
    local job="system/$label"
    local helper="/Library/PrivilegedHelperTools/$label"
    local plist="/Library/LaunchDaemons/$label.plist"
    local journal="/var/db/$label"

job_loaded() {
    local result
    if /bin/launchctl print "$job" >/dev/null 2>&1; then
        return 0
    else
        result=$?
    fi
    if [[ "$result" -eq 113 ]]; then return 1; fi
    echo "Could not check the lid helper with launchd (exit $result)." >&2
    exit "$result"
}

stop() {
    /bin/launchctl disable "$job"
    if job_loaded; then
        /bin/launchctl bootout --wait "$job"
    fi
    if [[ -f "$journal/restore" ]]; then
        /usr/bin/pmset -a disablesleep 0
        for _ in {1..10}; do
            if /usr/sbin/ioreg -rd1 -c IOPMrootDomain | /usr/bin/grep '"SleepDisabled" = No' >/dev/null; then
                /bin/rm "$journal/restore"
                return
            fi
            /bin/sleep 0.1
        done
        echo "macOS did not confirm that normal sleep was restored. Try Stop Helper again." >&2
        return 1
    fi
}

case "${1:-}" in
    stop) stop ;;
    remove)
        stop
        /bin/rm -f "$plist" "$helper"
        ;;
    start)
        uid="${2:-}"
        payload="${3:-}"
        digest="${4:-}"
        [[ "$uid" =~ ^[1-9][0-9]*$ && "$digest" =~ ^[a-f0-9]{64}$ && "$payload" == /* ]] || exit 64
        if job_loaded; then
            exit 0
        fi
        /usr/bin/install -d -o root -g wheel -m 0755 /Library/PrivilegedHelperTools
        scratch="$(/usr/bin/mktemp -d /var/root/herdr-lid.XXXXXXXX)"
        trap '/bin/rm -f "$scratch/helper" "$scratch/helper.plist"; /bin/rmdir "$scratch"' EXIT
        /usr/bin/install -o root -g wheel -m 0755 "$payload" "$scratch/helper"
        actual="$(/usr/bin/shasum -a 256 "$scratch/helper")"
        [[ "${actual%% *}" == "$digest" ]] || { echo "The bundled helper failed verification." >&2; exit 65; }
        cat > "$scratch/helper.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key><array><string>$helper</string><string>$uid</string></array>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>1</integer>
  <key>Sockets</key><dict><key>Listener</key><dict>
    <key>SockPathName</key><string>/var/run/$label.sock</string>
    <key>SockPathMode</key><integer>438</integer>
  </dict></dict>
</dict></plist>
PLIST
        /usr/bin/plutil -lint "$scratch/helper.plist" >/dev/null
        /usr/bin/install -o root -g wheel -m 0755 "$scratch/helper" "$helper"
        /usr/bin/install -o root -g wheel -m 0644 "$scratch/helper.plist" "$plist"
        /bin/launchctl enable "$job"
        /bin/launchctl bootstrap system "$plist"
        ;;
    *) exit 64 ;;
esac
}

# The daemon takes the same lock while changing the global sleep setting.
exec /usr/bin/lockf -k -t 15 /var/db/dev.herdr.lid-override/lifecycle.lock \
    /bin/bash -c "$(declare -f manage); manage \"\$@\"" herdr-lid "$@"
