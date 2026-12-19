# iDared 32bit changelog

iDared 32bit is based on [touchHLE](https://touchhle.org/). This file lists only iDared 32bit's own changes. The touchHLE changes it includes are in [CHANGELOG.md](CHANGELOG.md), which is touchHLE's own changelog, kept exactly as it is upstream.

## v1.6.1 (2026-12-19)

Usability:

- The quick options on iPhone and iPad are now grouped into those kept between games and those reset after each game. Analog sticks for tilt controls are always kept, and the scale hack and OpenGL ES 2.0 can be kept too.
- The game picker's page dots on iPhone and iPad are replaced by buttons for the first, previous, next and last page, with the page number between them.

Compatibility:

- Fixed some games that hung while starting.
- Various small fixes.

## v1.6.0 (2026-12-11)

Usability:

- The app picker on iPhone and iPad now has a search box for finding games by name.
- Text boxes that take several lines can now be typed into, and lists can now be scrolled when a drag starts on a button or other item.
- Some games now support pinching, rotating, dragging and tapping gestures.
- Fixed some games that stopped responding to taps, and the keyboard staying open after typing a name in some games.
- Fixed crashes and error messages in some games when pressing Home.
- Full-screen movies without controls now have an X button to skip them.

Compatibility:

- Games now show the time and date in the device's time zone, not GMT, and dates before 2001 and after 2037 now work.
- Games that ask for your location now act as if Location Services were off, instead of crashing.
- More controls are now drawn: pickers and date pickers (which can be scrolled and tapped), navigation bars with their titles and buttons, progress bars, info buttons, toolbar icons, text field borders and placeholders, and custom-coloured toolbars and segmented controls.
- Fixed missing, upside-down or leftover pictures, text and shapes in some games, including text that isn't in English. Bold and italic text now stays bold and italic in more games.
- Fixed some games getting stuck on a black screen or between screens.
- Added OpenGL ES features used by some 3D games.
- Started on OpenGL ES 2.0. Games that can only use it now get it automatically: they restart with it the first time and use it from then on. It can also be turned on for other games with `--allow-opengl-es-2` or "Experimental OpenGL ES 2.0" in the quick options.
- Fixed missing or choppy music and sound effects in some games, including games that mix their own audio.
- Movies that a game plays inside its own screen are now shown there, looping movies now loop, and movies can be paused and resumed. Fixed movies that kept playing after a game removed them or after returning to the app picker, and a crash when one movie follows another.
- Fixed crashes in many games: when starting, moving between screens, opening options, saving, starting a battle or when a sound finishes, and in games that read dates, use the iPhone's locale, go online or use local Wi-Fi or Bluetooth play.
- Various small fixes.

## v1.5.3 (2026-11-17)

Usability:

- Games that vibrate the phone now do, and rumble a connected controller too.
- On iOS, games' movies now play instead of being skipped.
- The on-screen Home button now has smooth edges.

Compatibility:

- Fixed a crash when starting some games made for iOS 4.
- Fixed wrongly sized or sideways graphics in some landscape games.
- Fixed a crash in some games when going back to an earlier screen.
- Fixed missing sound effects in some games.
- Fixed crashes when starting some games.
- Fixed sliders not being drawn or not working in some games.
- Fixed some games getting stuck on a blank screen after an animation.
- Fixed crashes in some games that release objects too many times.
- Fixed taps landing in the wrong place in some games.
- Fixed crashes in some games that slide or flip between screens.
- Fixed random crashes in some games that animate parts of their screens.
- Fixed buttons not showing or not responding in some games, and some games getting stuck while loading.
- Text shadows are now drawn.
- Fixed a black screen after leaving a game while its keyboard was showing.
- Games that need OpenGL ES 2.0, which isn't supported yet, now say so when they stop.
- Added tab bars, so games that use them can switch between their screens.
- Added action sheets, so games that use them can offer their choices.
- Added loading spinners, which some games show while loading.
- Web pages in games (help, about and credits screens) are now shown, with their colours and fonts.
- Games no longer quit when opening a link that no app on the device could open.
- Games that handle errors (such as having no network) with exceptions no longer crash.
- Text in the Verdana font is now drawn with a much closer substitute.
- Fixed crashes in some games' online screens, and the game turning sideways after closing them.
- Various small fixes.

## v1.5.2 (2026-11-07)

Usability:

- The app picker opens faster on iPhone and iPad: games' names and icons are remembered between runs.
- On iPhone and iPad, the app picker marks games that may be incompatible (because they crashed).

Compatibility:

- Fixed a crash when starting some games that use networking.
- Fixed a crash when starting some games.
- Fixed sideways, cut-off graphics in some landscape games.
- Fixed some games not closing when quit.
- Fixed crashes in some games when drawing.
- Fixed crashes in some games when saving.
- Fixed slowdowns in some games when they save data.
- Fixed slowdowns on iPhone and iPad in some games when they load graphics.

## v1.5.1 (2026-11-04)

Usability:

- Fixed missing icons for some games in the app picker.

Compatibility:

- Fixed crashes in some games that work with dates.
- Fixed some games freezing during animations.
- Fixed missing music in some games.
- Fixed some games crashing at random.
- Fixed a crash on iPhone and iPad when a game rotates the screen as it starts.
- Fixed a crash when starting some older games.
- Fixed stretched images in some games.
- Fixed missing text in some games.
- Scrolling lists no longer draw outside their area.
- Fixed crashes in some games when saving or opening files.
- Fixed missing toolbar buttons in some games.
- Views now resize their contents like on a device, fixing missing buttons in some games.
- Fixed crashes in some games when showing or closing a dialog.
- Fixed entering text, such as a player name, in some games.
- Shapes and gradients that games draw themselves are now shown, fixing a crash in some games.
- Fixed crashes in some games that do work in the background.
- Table views in games now show their rows, which can be tapped and edited, fixing crashes in some games' menus.
- Fixed a crash in some games that show clipped text.
- Fixed crashes in some games that encrypt data.
- Games that try to use the internet now see that it's offline, fixing crashes in some games.
- Fixed crashes in some games with ads.
- Fixed crashes in some games' menus, and when closing some games.
- Fade transitions between screens now work, fixing a crash in some games.
- Navigation bars in games are now drawn, with working buttons, so some games' settings and store screens no longer crash.
- Segmented controls in games are now drawn and can be tapped, fixing a crash in some games' settings screens.
- Various small fixes.

## v1.5.0 (2026-10-23)

Usability:

- When a game opens a web page, it now opens on iPhone and iPad too, and iDared 32bit returns to the app picker instead of closing.
- Toolbars in games look as they did on iPhone OS 3, with glossy bars and buttons, instead of plain white buttons.
- On iPhone and iPad, the app picker's header background can be blue, black, purple, pink, green, orange or teal, and its text yellow, white, gray, black, purple, orange or teal, chosen in Theme Options.
- The app picker's Quick Options button is now Settings: the same game options, plus a Theme Options page.
- Settings can choose whether games made for both iPhone and iPad run their iPhone or iPad version.
- Theme Options can hide the logo in the app picker's header, showing the name instead with a shorter header.
- Theme Options can also hide the names under the games' icons, and give the footer the header's background color.
- On iPhone and iPad, a wallpaper for the app picker can be chosen from Photos, in Theme Options.
- On iPhone and iPad, games added or removed with File Manager now show up in the app picker as soon as you come back to it.
- On iPhone and iPad, games can be imported with the new Import button in the app picker, or shared to iDared 32bit from other apps. The website link is now in Settings.
- On iPhone, iPad and Android, games (`.ipa` files) put in the main folder instead of `Games` are moved into `Games` when the app picker opens, or on iPhone and iPad when you come back to it.

Compatibility:

- Fixed a crash in some games when loading their text.
- Fixed missing music in some games that use 8-bit sound files.
- Fixed a crash in some games that use AIFF sound files.
- Fixed crashes in some games when starting their sound, and missing sound in some games.
- Fixed a crash in some games when deleting text.
- Fixed a crash on iPhone and iPad in some games after playing for a while.
- Alerts in games are now shown, and their buttons work, fixing a crash in some games.
- Fixed a crash in some games that watch for changes to their settings.
- Fixed some games that look through folders of files, such as their saves.
- Games now use the fonts they come with.
- Fixed menus and screens in some games that stopped partway through their animations, didn't show their buttons, or stayed black.
- Animated images in games now play.
- Fixed a black screen at start-up in some games.
- Various small fixes.

Other:

- On iPhone, iPad and Android, the license information now includes the full text of the GNU GPL, which the libgcc and libstdc++ libraries are licensed under.
- The license information now includes the license texts of the Rust libraries and other code that iDared 32bit uses.

## v1.4.3 (2026-10-18)

Usability:

- Fixed a black screen on iPhone and iPad when a game couldn't start. The app picker now shows why, and other games can still be started afterwards.
- On iPhone and iPad, when a game crashes, iDared 32bit goes back to the app picker and shows what went wrong, with an OK button.
- The app picker shows games' higher-resolution icons when they include them, so they look sharper on modern screens. Games with only a low-resolution icon have it scaled up more smoothly.
- Game icons are shown as they are, without an added glossy shine.
- On macOS, Windows, Android and Linux, the folders and files have the same simpler names as on iPhone and iPad: `Games`, `Saves`, `Options.txt`, `Wallpaper.png` and `Log.txt`. Existing ones are moved to the new names automatically. The Windows download includes an empty `Games` folder.
- The macOS app is called iDared 32bit, and keeps its data in an iDared 32bit folder in Application Support. The old touchHLE folder there is moved automatically.
- The app picker shows the status bar (the time and battery) again.

Compatibility:

- Fixed a crash in some games that show web pages.

Other:

- The folder of libraries that games use is now called `dylibs` instead of `touchHLE_dylibs`.

## v1.4.2 (2026-10-14)

Usability:

- The folders and files in the Files app have simpler names: `Games`, `Saves`, `Options.txt`, `Wallpaper.png` and `Log.txt`. Existing ones are moved to the new names automatically.
- Messages in the app and in `Log.txt` say iDared 32bit instead of touchHLE.
- `OPTIONS_HELP.txt` and the explanation at the top of `Options.txt` are rewritten to talk about iDared 32bit and games. Existing files are updated automatically, keeping your own options.

Other:

- The About screen asks you to contact iDared 32bit's support, not touchHLE, with questions, problems and compatibility results.
- On iPhone and iPad, the license information now includes the license notices of the libraries and fonts that games use inside the emulated device, and the written offer for the source code of the GPL-licensed libgcc and libstdc++ libraries. These were missing there.

## v1.4.1 (2026-10-12)

Compatibility:

- Fixed crashes and hangs when quitting some games.
- Fixed crashes, static and missing music in some games that stream music.
- Fixed a crash when resuming some games.

Usability:

- After a crash, you can go back to the app picker.

## v1.4.0 (2026-10-11)

Compatibility:

- Various audio fixes: games that stream compressed music through audio queues now play it, AAC, MP3 and ALAC files appear compressed to apps as on a device, more WAV formats are supported, and asking for an audio property that doesn't exist gives an error instead of a crash.
- Taps work in games that keep a hidden window on top of their screen, and image views and labels no longer block taps meant for what's behind them.
- Core Animation: `CAScrollLayer`, 3D layer transforms, `sublayers` and `contentsRect`, and no unneeded animations for layers moved every frame.
- Implemented `NSInputStream` and `NSOutputStream` for files, `NSSortDescriptor`, `class_getInstanceMethod()`, `glDiscardFramebufferEXT()`, `+[UIView setAnimationsEnabled:]` and 32-bit little-endian bitmap contexts.
- Fixed a crash when quitting some apps while they're loading.
- Fixed crashes in apps that read text files to the end.
- Various smaller fixes.

Usability:

- iPad support: iDared 32bit runs natively on iPad using the whole screen, and games made for both iPhone and iPad run their iPad version.
- The app picker fills the screen on modern iPhones and iPads, fits more apps on each page, and has sharp text and a wallpaper that's no longer stretched.
- The on-screen Home button is now an X, and stays visible when a game fills the screen.
- Fixed a crash on launch on older devices with less memory.
- The app picker shows apps' localized names, as on a device, fits slightly longer names, and ends names that don't fit with "…".
- On iOS, the app picker is now native, with a new look.

Other:

- Clearer errors for files that fail to open and for damaged or badly decrypted app binaries.

## v1.3.0 (2026-10-03)

Based on touchHLE v0.3.0. Its changes are in [CHANGELOG.md](CHANGELOG.md).

Compatibility:

- Without network access, sockets behave as on a device in airplane mode, so apps that try to connect carry on instead of hanging. The socket API also handles more options and flags, non-blocking sockets and connection timeouts.
- Threads: `NSThread` reports its real state and supports `cancel` and `exit`, and `pthread_exit()` and the pthread scheduling functions are implemented. A thread waiting with a timeout is no longer mistaken for a deadlock. (`NSThread` `isExecuting` by alborrajo.)
- Audio: voice processing audio units, the audio route property, and the length and seeking functions of `ExtAudioFile`.
- Games built with the Airplay SDK no longer fail their integrity check at startup.
- `printf()` and `NSLog()` support left-justified fields.
- Implemented `dladdr()`, `inet_aton()` (by kylon), `CC_SHA256` and its incremental functions, `-[UIWindow windowLevel]`, `-[NSFileHandle synchronizeFile]` and `-[NSProcessInfo processorCount]`, and more OpenGL ES and Core Graphics functions and parameters.
- More accurate `-[UIFont leading]` (by abnormalmaps).
- Apps that support portrait now start in portrait.
- App icons listed with `CFBundleIcons`, as iOS 5 apps do, are shown in the app picker.
- Various smaller fixes.

Usability:

- Return to the app picker with Esc on macOS and Windows, Back on Android, or by holding a controller's Back button. On iOS, there's an on-screen Home button beside the app. Apps are told they're quitting first.
- The app picker pages by swiping instead of with arrow buttons, and highlights the icon you press.

Other:

- The iOS app requires iOS 16 or later.
- The app's version is set only in `iphone/Config.xcconfig`, and `dev-scripts/prepare-release.sh` prepares a release.

## v1.2.23 (2026-09-29)

Compatibility:

- Fixed a black screen on iOS in games that bind their renderbuffer once and then present every frame.

Usability:

- The log from the previous run is now kept as `touchHLE_log.previous.txt`, so relaunching after a hang or black screen no longer loses the log of what went wrong.

Documentation:

- `CONTRIBUTING.md` is rewritten for iDared 32bit: contributions are ordinary pull requests on GitHub, to the iDared 32bit repository. The rules on copyright and reverse engineering are kept.
- `CODE_OF_CONDUCT.md` is iDared 32bit's own, replacing touchHLE's.
- touchHLE's GitHub issue templates are removed.
- `dev-docs/building.md` now covers building the iOS app with Xcode, including signing through `Local.xcconfig`, no longer lists Boost as a prerequisite, and has fixed links.
- The README links iDared 32bit's website and shows its icon. It links touchHLE for reference only, and states that touchHLE is not the place for iDared 32bit support or app compatibility reports.
- The README and the license notices state that iDared 32bit is not affiliated with or endorsed by the touchHLE or mGBA projects.
- iDared 32bit's own changes are listed in this file. `CHANGELOG.md` is touchHLE's changelog, unchanged.

Other:

- The startup banner shows iDared 32bit and its website.
- The Android package is now `org.alexmartin.idared32bit`, matching iOS.
- The iOS Xcode project no longer needs Boost, which only the old Dynarmic CPU backend used.
- Windows builds link again: the mGBA CPU core used GCC built-in functions that MSVC doesn't have.
- CI runs on pushes and pull requests to the `idared32bit` branch.

## v1.1.23 (2026-09-24)

The first iDared 32bit release, based on touchHLE's development version after v0.2.3 (its NEXT section in [CHANGELOG.md](CHANGELOG.md)).

Compatibility:

- Photo Album support: `UIImageWriteToSavedPhotosAlbum` saves to `DCIM/100APPLE` like real iOS.

Documentation:

- The README is rebranded for iDared 32bit, the iOS app, and the in-app copyright information starts with a notice that iDared 32bit is a fork of touchHLE.

Other:

- Replaced the Dynarmic-based JIT CPU emulation backend with an ARM interpreter derived from [mGBA](https://github.com/mgba-emu/mgba)'s, vendored in `vendor/mgba_arm/` and extended from ARMv4T to ARMv7-A, Thumb-2 included, with VFPv3 (flush-to-zero, rounding modes and short vectors included) and Advanced SIMD (NEON), plus the armv7s additions (VFPv4 fused multiply-add, half-precision conversions and integer divide). Fat binaries' armv7s slices are now preferred, then armv7, then armv6. mGBA is licensed under the MPL-2.0, like touchHLE.
- Replaced OpenAL Soft with a built-in software audio mixer that outputs through SDL's audio subsystem. touchHLE's guest-facing `OpenAL.framework` and its Audio Toolbox playback (Audio Queue, Audio Services, Audio Unit) are now backed by this mixer instead of the OpenAL Soft C library, so OpenAL Soft is no longer a dependency or a submodule (`vendor/openal-soft/`).
- Distributed binaries are licensed under the MPL-2.0.
