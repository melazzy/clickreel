# Clickreel

An auto clicker for Windows, Mac and Android. **[Download the latest version](https://github.com/melazzy/clickreel/releases/latest)**

- **Click, double click, or click and hold**, for a set time or until you stop it
- **Click different places in order.** Each step has its own hold time, repeats and wait
- **Drag, scroll and press keys**, or keep a key down while other steps run (computers only)
- **Record** what you do and play it back
- **Start** with a shortcut, after a wait, or at a set time
- **Stop** with a shortcut, or after a number of clicks, loops or an amount of time
- **Random variation** in timing, hold time and position
- **Profiles** you can name, copy, and move between devices as files

Some online games ban auto clickers. Check a game's rules first.

## Windows

Open `Clickreel.exe`. There is nothing to install. If Windows says it protected your PC, choose
**More info**, then **Run anyway**. That appears because the app isn't signed with a paid certificate.

If a game runs as administrator, Clickreel has to as well: right-click it and choose **Run as administrator**.

## Mac

1. Open `Clickreel-mac.dmg` and drag Clickreel into Applications.
2. Open it. The first time, macOS blocks it because it isn't signed with a paid Apple account. Go to
   **System Settings > Privacy & Security**, scroll down and choose **Open Anyway**.
3. Click **Open settings** in Clickreel and turn it on under **Accessibility**. It can't click without this.

After an update, remove Clickreel from that list and add it again. On a MacBook, hold **fn** to press the F keys.

## Android

Needs Android 8 or newer.

1. Install `Clickreel.apk`. Opening it on the phone often ends in **App blocked to protect your device**: in many
   countries Google Play Protect blocks any app that uses Accessibility when it is installed from a browser, a messaging
   app or a file manager. Clickreel can't tap without Accessibility, so install it from a computer instead:
   - On the phone, go to **Settings > About phone** (on Samsung, then **Software information**) and tap **Build number**
     seven times. In the new **Developer options**, turn on **USB debugging**. On Samsung, also turn off
     **Security and privacy > Auto Blocker**.
   - On the computer, unzip Google's [Platform-Tools](https://developer.android.com/tools/releases/platform-tools), put
     `Clickreel.apk` in that folder, and open a terminal there.
   - Connect the phone by USB, run `adb install Clickreel.apk` (`.\adb` in Windows PowerShell, `./adb` on a Mac), and
     allow the computer on the phone when asked.
   - Afterwards, turn USB debugging off and Auto Blocker back on.
2. In Clickreel, tap **Open Accessibility settings** and turn Clickreel on.
   If it's greyed out, open **App info**, tap **⋮** and choose **Allow restricted settings**, then try again.
3. Tap **Show the controls** and open your game. Add numbered markers with **Tap** and **Swipe**, drag them into
   place, and tap one to change its hold time, repeats and wait. Then press **Start**. Tap the handle at the top of the
   controls to fold them down to just **Start**.

**Volume down** stops it at any time. Touching the screen yourself interrupts whatever tap is in progress;
that is how Android works. Markers keep their place on the screen, so set them up with the phone turned the way you'll play.

## Shortcuts on computers

| Key | Does |
| --- | --- |
| F6 | Start and stop |
| F7 | Start and finish recording |
| F8 | Mark the pointer's position: adds a step in Sequence, sets the spot in Quick |

They work in any app, and you can change them in Settings. Settings can also make F6 run only while it's held down.

## Building

Every push builds and tests all three on GitHub: open the run under **Actions** and download from **Artifacts**.
Pushing a tag such as `v1.0.0` also publishes a release with the three files.

- **Windows or Mac:** install [Rust](https://rustup.rs), then `cd desktop && cargo run --release`.
  `desktop/macos/bundle.sh` makes the Mac app and disk image.
- **Android:** `cd android && ./gradlew assembleRelease`. Without a key of your own, the APK is signed with that
  machine's debug key, and Android won't install it over one built on another machine. Export your profiles and uninstall
  first, or set `CLICKREEL_KEYSTORE`, `CLICKREEL_KEYSTORE_PASSWORD` and `CLICKREEL_KEY_ALIAS` to sign with your own.

`desktop/src/engine.rs` and `android/.../Runner.kt` do the clicking. The profile file is described in
[docs/profile-format.md](docs/profile-format.md).
