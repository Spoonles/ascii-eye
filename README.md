# ASCII Eye

A live wallpaper for Windows: an eye made of text characters that follows your cursor and blinks.

This program was made with the help of AI (Claude).

![The eye follows the cursor](preview.gif)

![Classic look](preview.png)
![Realistic look](preview-realistic.png)
![Galaxy look](preview-galaxy.png)

- Three eyes: classic, realistic and galaxy. Point at a name in the list to see that eye in the preview.
- Every eye keeps its own colors.
- The iris, the white, the eyelids and the eyelashes each have their own color or gradient.
- Three gradient modes: all colors at once, one by one, or still.
- 10 ready colors, 6 ready gradients, a palette, and your own saved colors and gradients.
- A question mark next to a setting explains what it does.
- 40 interface languages, English by default. One of them is Pirate Speak, arr!
- Light on the system: only changed characters are redrawn, and nothing is drawn while a window covers the screen, the PC is locked or the display is off.
- No network access, no telemetry, no administrator rights, no third-party packages.

![Settings window](window.png)

## Install

You need 64-bit Windows 10 or 11.

**Ready program:** download the zip from Releases, unpack it into a new empty folder and run this command in that folder:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

The program has no digital signature, so Windows may show a warning. If you do not want to trust a ready file, build it yourself.

**From source:** the C# compiler that ships with Windows is enough, there is nothing else to download.

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

The app is copied to `%LOCALAPPDATA%\Programs\AsciiEye`, gets a Start menu shortcut and starts with Windows.
Turn startup on or off in Task Manager → Startup apps, like for any other program.
Click the tray icon to open the settings; right-click it to pause or exit.

To remove the app, run `uninstall.ps1`.

## Ideas and bugs

Have an idea or found a bug? Write it in Issues, every comment is welcome.

## Translations

Every file in [lang](lang) is one language. To fix a translation, edit the text after `=`.
To add a language, copy `lang/en.txt` to `lang/<code>.txt`, translate it and run `build.ps1`; the app finds it by itself.
Use `dir=rtl` for right-to-left languages. A missing line falls back to English.

The translations have not been checked by native speakers yet, so corrections are welcome.

## Source

| File | What it does |
| --- | --- |
| `src/Program.cs` | Start, install, main loop, tray icon, place behind the desktop icons |
| `src/Eye.cs` | Draws every frame: gaze, lids, characters, gradients |
| `src/Art.cs` | Shapes and painters of the detailed eyes |
| `src/Settings.cs` | Reads and writes `settings.ini` |
| `src/SettingsWindow.cs`, `src/Theme.cs`, `src/ColorPicker.cs` | Settings window and palette |
| `src/Lang.cs` | Interface texts |
| `src/Native.cs` | Win32 API declarations |

## License

[MIT](LICENSE)
