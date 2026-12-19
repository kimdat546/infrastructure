# infra-agent parser fixtures

- `macos/` except `pmset-therm-limited.txt`: real output captured on the owner's Apple Silicon Mac
  (macOS 26, 2026-12-19) with `LC_ALL=C`. In `netstat-ibn.txt` hardware addresses are replaced with
  `00:00:5e:00:53:xx` and IP networks/addresses with `192.0.2.0/24` documentation values; counters
  are unchanged. No host names or serial numbers are present.
- `macos/pmset-therm-limited.txt`: synthetic, in the documented `pmset -g therm` format after a
  thermal event (not observed on this Mac).
- `linux/`: synthetic files in the kernel formats of `/proc/pressure/*`, `/proc/loadavg`,
  `/proc/meminfo`, and `label millidegrees` pairs produced by the agent's sysfs walk
  (`/sys/class/hwmon/*/temp*_input`, `/sys/class/thermal/thermal_zone*/temp`). Not captured from a host.
