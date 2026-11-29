# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0] - 2026-11-27

### Added

- Plugged-in receivers and base stations, and Bluetooth devices that connect or
  disconnect, are noticed through macOS hotplug and Bluetooth connection notifications
  instead of a re-scan every 6–10 s (a plugged-in receiver could take over a minute to
  appear in 0.4). A re-scan every 5 minutes remains as a safety net.
- Opening battbar again while it runs (Spotlight, Applications) collapses it to one
  icon and says so — the way back when the menu bar has no room for all devices.
- macOS 27: battbar notices that the menu bar has no room for the expanded item (macOS
  27 no longer reports a hidden item; battbar widens its item by 1 pt and back, twice,
  and looks where it goes) and collapses to one icon, as on earlier versions. Nothing
  happens while the menu bar is not shown (full screen, lock screen, sleep).
- Each device's section in the menu says its type and status in words ("G502 X PLUS —
  mouse, 68%"), since macOS 27 shows no icons in menus.
- Release candidates know their full version (e.g. `0.5.0-rc.1`): shown at the bottom
  of the menu, by `battbar --version` and in `battbar dump`. A candidate offers the
  final release as an update once it is out (before, both counted as `0.5.0`).
- Issue templates ask for the device, how it is connected, the Mac and macOS version
  and the diagnostics files, with a short guide in
  [ADDING_A_DEVICE.md](docs/ADDING_A_DEVICE.md#how-to-collect-diagnostics); a new
  "Works with my device" template. SUPPORTED_DEVICES shows where a device was verified
  or that users reported it.

### Fixed

- A Bluetooth LE keyboard that was switched off could keep showing its last value for
  up to 5 minutes (from cached `system_profiler` output); now only devices the system
  reports as connected are shown. battbar no longer keeps a Bluetooth LE connection of
  its own after reading.
- With all devices shown in the menu bar, a full-screen video or game made battbar
  collapse to one icon and post "Not enough space" (macOS hides the whole menu bar
  then); a hidden menu bar no longer counts as missing space (macOS 26 and 27).
- The first-run question (Launch at Login, with the update checkbox) was stretched to
  almost twice its normal width by the checkbox's long title; the title is short now
  ("Check for updates daily") and what the check sends is said in the text.
- Memory grew by about 1 MB each time a receiver or base station was plugged in again
  (objects of the system's HID library were never released on battbar's HID thread).
- A mouse or keyboard behind a just-plugged receiver, a mouse waking up, and a headset
  reaching a just-plugged base station could wait for the next minute poll: the
  2 s check asks the receiver about its disconnected devices, the base station's own
  headset reports (on/off, charging, Bluetooth) are read as they arrive, and the first
  message of a device that was off line or asleep starts a poll.

### Removed

- The `system_profiler` fallback for Bluetooth LE batteries: CoreBluetooth (Battery
  Service, HID++ over GATT) covers the same devices, without the 5-minute cache.

### Changed

- Fewer wake-ups while idle (between polls about 1.8 instead of 9 per second on the
  reference Mac): hotplug by notifications, and the remaining periodic timers allow
  macOS to coalesce them.

## [0.4.0] - 2026-11-21

### Changed

- One menu bar item instead of one per device. **Expanded** shows every device side by
  side in it (icon and percentage, with the same `~`, ⚡︎ and dimming as before);
  **Collapsed** shows one icon — battbar's glyph while all devices are fine, the lowest
  device's icon and percentage once one is at or below the low-battery threshold. The
  item stays black or white like the rest of the menu bar. Switch with
  *Expand / Collapse in Menu Bar* in the menu or under Settings → Menu Bar.
- New installations start collapsed; installations updated from 0.3 start expanded,
  so the menu bar looks as before. The saved positions of the old per-device icons are
  removed; ⌘-drag places the new item and battbar remembers where.
- One menu with a section per device (battery, components, connection, sources); each
  device's actions (Move, Hide, Merge With, Split, Unlink, Batteries, Voltage
  Calibration) are in the submenu of its name.
- Devices are ordered by type (keyboard, mouse, headset, others); *Move Left / Right*
  in a device's submenu changes the order, Settings → Menu Bar resets it.
- Not enough room for the expanded item (macOS hides it): battbar switches to
  Collapsed and says so in a notification. It expands again only when you choose
  Expand; until that fits, the menu shows "Not enough space last time".

### Fixed

- battbar woke up about 50 times a second in the background: the thread that talks to
  HID devices checked for work every 20 ms. It now sleeps until macOS or a request
  wakes it (measured: ~45 → ~5.5 context switches per second for the whole app).
- After *Merge With*, *Split* or *Unlink* the device disappeared from the menu bar for
  up to a minute: the regrouped device has a new ID, and the check that holds back
  newly appearing devices treated it as new. Devices made only of sources that were
  already shown now stay visible.

### Added

- `battbar-app --probe-menu-bar [--width N]`: a diagnostic that shows a test menu bar
  item and logs whether macOS shows or hides it (notch, long app menus, external
  displays).

## [0.3.0] - 2026-11-20

### Added

- Voltage calibration per device: a keyboard or mouse that reports only its voltage
  on the receiver but a reliable percentage of its own on Bluetooth no longer jumps
  between the two. While both are available, battbar learns which voltage the device
  firmware calls which percentage and uses that on the receiver. Shown under the
  device's **Voltage Calibration** menu, with Reset. Devices whose Bluetooth
  percentage is known to be wrong (G915, see Fixed) are never calibrated from it.
- Optional update check, **off by default**: Settings → *Check for Updates* (also
  offered once on first start). When on, battbar asks GitHub once a day for the latest
  release — the only network request battbar makes; it sends no device data or
  identifiers (README → Privacy lists exactly what is sent). A newer version shows
  *Update available: vX.Y.Z* in the menu (the `brew upgrade` command for Homebrew
  installs, otherwise the release page) and one notification per version.
- README: *Updating* section for Homebrew and the disk image.

### Changed

- New app icon and menu bar glyph: a bat — battbar — with echolocation arcs, in the
  same white and periwinkle palette.
- Development builds use their own HID++ software ID, so they can run next to an
  installed release without mixing up replies over Bluetooth.
- Privacy statement: battbar is no longer "no network access" but "no telemetry, one
  opt-in request" (the update check above); a test fails if any other code uses the
  network.

### Fixed

- Classic Bluetooth headsets (e.g. Arctis Nova Pro on Bluetooth without the base
  station) showed "Battery not reported" in the app while `battbar probe` showed the
  value: macOS's IOBluetooth gives a process the battery values only during its first
  seconds, then 0. The app now reads them on every poll in a short-lived helper process
  (the bundled `battbar` CLI).
- G915 on Bluetooth always showed 100 %: its BLE Battery Service does not follow the
  charge (still 100 % while G HUB shows 91 %). The device database now flags it, so the
  value comes from the keyboard's voltage as on the receiver; voltage calibration no
  longer learns from it (samples learned by 0.3.0-rc.1 are dropped).
- A SteelSeries headset with a learned Bluetooth link could disappear on Bluetooth
  (base station unplugged): its device ID depended on which connections were present,
  so a hidden ID from an earlier state could hide it. Linked and manually merged
  devices now keep one ID. Devices hidden under the old IDs may need to be hidden
  again.

## [0.2.0] - 2026-11-19

### Added

- Launch at Login: asked once on first start ("Not Now" is final; the switch stays in
  Settings). The switch shows the state macOS has registered and never turns itself
  back on; approval and "not found" cases explain what to do and open System Settings →
  Login Items. The question is postponed while macOS runs the app from a translocated
  copy.
- Disk image (`battbar-<version>.dmg`) with the usual drag-to-Applications window,
  signed like the app; the `.zip` stays for Homebrew.
- When opened straight from a download (App Translocation), battbar explains once how to
  move it to the Applications folder (*Show in Finder* selects the downloaded copy),
  keeps *Move battbar to Applications…* in its menu, and does not register Launch at
  Login for the temporary copy.
- Experimental support for voltage-only AA/AAA devices (HID++ 0x1001): estimates from
  alkaline or NiMH per-cell curves (published datasheets, always shown with `~`),
  chosen per device under **Batteries** (default alkaline). Device database fields
  `chemistry` and `cells`.
- Low-battery alerts say "replace the batteries" for replaceable cells, "charge it" for
  rechargeable devices, and stay neutral when that is unknown.

- App icon (and a matching menu bar glyph when no device is shown), built from SVG by
  `scripts/build-icon.sh`.

### Fixed

- Crash when switching "Use headsetcontrol for Other Headsets" (present in 0.1.0).

### Changed

- Development builds keep their settings in `~/.config/battbar-dev/`.
- hidapi runs on one long-lived service thread that services its run loop; settings
  changes no longer rebuild provider threads.
- `battbar dump` and `battbar record` never write to devices (HID++ 1.0 SET_REGISTER is
  refused) and include the HID++ 1.0 battery registers 0x07 / 0x0D (read only).
- Cask: quits battbar and removes its login item on uninstall; `zap` also removes the
  settings and the menu bar item positions.
- "Show Bluetooth Devices Without Battery" is now "Show Devices Without Battery Value".

### Changed

- Installation docs and cask caveats explain Homebrew Tap Trust: install by the fully
  qualified name, which trusts only the battbar cask.
- Cask uses `depends_on macos: :ventura` (the string comparison form is deprecated).

## [0.1.0] - 2026-11-19

### Added

- Menu bar app with one icon per device: type icon, percentage (`~` for coarse or
  estimated values), charging mark, dimmed icon when asleep or disconnected.
- Logitech HID++ 2.0 over Lightspeed / Unifying receivers, USB cable and Bluetooth LE
  (vendor GATT service); Bolt receivers untested.
- SteelSeries Arctis Nova Pro Wireless through its base station, including the spare
  battery in the base; other SteelSeries headsets through the optional
  `headsetcontrol` fallback.
- Battery that macOS knows for Bluetooth devices: BLE Battery Service and classic
  Bluetooth audio, including left/right/case components.
- One device across connections: receiver ↔ Bluetooth keyboards by HID++ unit ID,
  headsets on a base station and Bluetooth (remembered link, can be unlinked).
- Values while charging and for ~10 minutes after are shown as estimates (`~`), since
  the charge voltage inflates firmware readings.
- Low-battery notifications (default 15 %, once per discharge cycle, none while
  charging or settling, 10 % hysteresis), optional
  spare-battery notification, launch at login, hide/merge/split devices.
- `battbar` command line: `probe`, `dump`, `record`, `probe --replay`.
- Device database in `devices/*.toml` with user overrides in
  `~/.config/battbar/devices/`.
- Privacy: identifiers in the settings are keyed hashes (HMAC-SHA256 with a random
  per-installation key); `battbar dump` never includes the settings; `battbar record`
  replaces every HID++ unit ID found in the recorded frames with a pseudonym.

### Known limitations

- **Non-rechargeable batteries (AA/AAA)** are not supported yet. A device that reports
  only a voltage far below any Li-ion level (below about 3.3 V over HID++ 0x1001) is
  shown as "Non-rechargeable battery — not supported yet", without a percentage and
  without low-battery alerts — never as 0 %. Devices whose firmware reports a
  percentage (e.g. Pebble Keys 2 K380s over HID++ 0x1004) already show it. Full support
  (battery chemistry, alkaline/NiMH curves) is planned for 0.2.0.
- **HID++ 1.0 devices** behind a receiver are listed without a battery value.
- **Bolt receivers** are untested.

[Unreleased]: https://github.com/StanislavTugarev/battbar/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/StanislavTugarev/battbar/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/StanislavTugarev/battbar/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/StanislavTugarev/battbar/releases/tag/v0.1.0
