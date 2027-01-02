# ASCII Eye

A live wallpaper for Windows: an eye made of text characters that follows your cursor and blinks.

This program was made with the help of AI (Claude).

![The eye follows the cursor, reacts to clicks and falls asleep](preview.gif)

*The three eyes follow the cursor, react to clicks and fall asleep. The reaction to clicks is off at first: turn it on in the settings.*

![Classic look](preview.png)
![Realistic look](preview-realistic.png)
![Galaxy look](preview-galaxy.png)

- Three eyes: classic, realistic and galaxy. Point at a name in the list to see that eye in the preview.
- Every eye keeps its own colors.
- The iris, the white, the eyelids and the eyelashes each have their own color or gradient.
- Three gradient modes: all colors at once, one by one, or still.
- Livelier eye: it blinks, falls asleep when the mouse rests, looks around, and its pupil changes size. It can also react to clicks: it squints, trembles or gets scared and looks away. Every part has its own switch.
- Change the size of the eye, its place on the screen, the background color and how often it blinks.
- Style code: copy your eye as a short text, send it to a friend, and they paste it to get the same eye.
- 10 ready colors, 6 ready gradients, a palette, and your own saved colors and gradients. You can give your gradients names.
- A question mark next to a setting explains what it does.
- 40 interface languages, English by default. One of them is Pirate Speak, arr!
- Light on the system: only changed characters are redrawn, and nothing is drawn while a window covers the screen, the PC is locked or the display is off.
- No network access, no telemetry, no administrator rights.

![Settings window](window.png)

## Install

You need 64-bit Windows 10 or 11.

**Ready program:** download `AsciiEye.exe` from Releases, double-click it, choose a folder if you do not like the suggested one, and press **Install**.
You can also press **Run without installing** to try it first; then it keeps its settings next to the file and does not start with Windows.

The program has no digital signature, so Windows may show a warning: press **More info**, then **Run anyway**. If you do not want to trust a ready file, build it yourself.

**From source:** you need [Rust](https://rustup.rs). The finished file is `target\release\AsciiEye.exe`.

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

The app is copied to `%LOCALAPPDATA%\Programs\AsciiEye` or to an `AsciiEye` folder in the place you chose, gets a Start menu shortcut and starts with Windows. Only folders on the computer's own drives work, because the program has to be there when Windows starts. A folder outside your user folder is closed to other users of the computer. `C:\Program Files` does not work: the program never asks for administrator rights.
Turn startup on or off in Task Manager → Startup apps, like for any other program.
Click the tray icon to open the settings; right-click it to pause or exit.

To remove the app, open Windows Settings → Apps → Installed apps, find ASCII Eye and press Uninstall. Your settings are deleted too.

To update, download the new version and press **Install** again; your settings stay. To move the app, do the same and choose another folder.

The reaction to clicks is off by default. When it is on, the program checks only whether the left or the right mouse button was pressed. It never reads the keyboard.

## Ideas and bugs

Have an idea or found a bug? Write it in Issues, every comment is welcome.

## Translations

Every file in [lang](lang) is one language. To fix a translation, edit the text after `=`.
To add a language, copy `lang/en.txt` to `lang/<code>.txt`, translate it and run `build.ps1`; the app finds it by itself.
Use `dir=rtl` for right-to-left languages. A missing line falls back to English.

The translations have not been checked by native speakers yet, so corrections are welcome.

## Source

Since version 2.1 the program is written in Rust. Version 1.5 and older were written in C#: that code is in the history and under the tag `v1.5`.

| File | What it does |
| --- | --- |
| `src/eye.rs` | Draws every frame: gaze, lids, characters, gradients |
| `src/art.rs` | Shapes and painters of the detailed eyes |
| `src/settings.rs` | Reads and writes `settings.ini` |
| `src/window.rs`, `src/name_dialog.rs` | Settings window and names of gradients |
| `src/style_code.rs`, `src/clipboard.rs` | Style codes, copy and paste |
| `common` | Desktop window, tray icon, controls, palette, languages, installation |
| `resgen` | Adds the icon and the version to the finished file |

The only libraries are [windows-sys](https://github.com/microsoft/windows-rs) and windows-targets by Microsoft (MIT or Apache-2.0). Cargo downloads them when you build the program.

See also [ASCII AI](https://github.com/Spoonles/ascii-ai), a wallpaper with AI logos made of characters.

## License

[MIT](LICENSE)
