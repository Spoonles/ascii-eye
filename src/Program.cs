using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32;

[assembly: AssemblyTitle("ASCII Eye")]            // the name Task Manager shows
[assembly: AssemblyProduct("ASCII Eye")]
[assembly: AssemblyDescription("Live wallpaper: an eye made of characters that follows your cursor")]
[assembly: AssemblyCompany("ASCII Eye")]
[assembly: AssemblyVersion("1.4.0.0")]
[assembly: AssemblyFileVersion("1.4.0.0")]

static class Program
{
    const string AppName = "AsciiEye";
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    const string ControllerClass = "AsciiEyeController";
    const string WallClass = "AsciiEyeWallpaper";

    const int ActiveFps = 60;   // the cursor moves or the eye blinks
    const int IdleFps = 30;     // only the gradient changes

    static readonly Guid DisplayState = new Guid("6fe69556-704a-47a0-8f24-c28d936fda47"); // GUID_CONSOLE_DISPLAY_STATE

    static readonly List<Eye> eyes = new List<Eye>();
    static Native.WndProc controllerProc, wallProc;   // references keep the GC from collecting them
    static IntPtr instance, controller, trayIcon;
    static uint taskbarCreated;
    static bool paused, locked, displayOff, rebuild, reloaded, quit;

    [STAThread]
    static int Main(string[] args)
    {
        Native.OnlySystemDlls();
        string mode = args.Length > 0 ? args[0].ToLowerInvariant() : "";
        if (mode == "--install") return Install();
        if (mode == "--uninstall") return Uninstall();

        if (mode == "--background")          // wallpaper only, this is how startup runs it
        {
            bool first;
            using (new Mutex(true, @"Local\AsciiEye.SingleInstance", out first))
                if (first) Run();
            return 0;
        }

        // normal start: the settings window, plus the wallpaper if it is not running yet
        if (Native.FindWindow(ControllerClass, null) == IntPtr.Zero) Start("--background");
        bool only;
        using (new Mutex(true, @"Local\AsciiEye.Settings", out only))
        {
            if (only) { SettingsWindow.Open(); return 0; }
            uint pid;
            IntPtr open = OwnWindow(null, SettingsWindow.Caption, out pid);
            if (open == IntPtr.Zero) return 0;
            Native.ShowWindow(open, 9);
            Native.SetForegroundWindow(open);
        }
        return 0;
    }

    static void Start(string arguments)
    {
        Process.Start(new ProcessStartInfo(Assembly.GetExecutingAssembly().Location, arguments) { UseShellExecute = true });
    }

    public static void NotifyWallpaper()
    {
        IntPtr h = Native.FindWindow(ControllerClass, null);
        if (h != IntPtr.Zero) Native.PostMessage(h, Native.WM_RELOAD, IntPtr.Zero, IntPtr.Zero);
    }

    public static void OpenStartupApps()
    {
        string taskmgr = Path.Combine(Environment.SystemDirectory, "taskmgr.exe");
        try { Process.Start(new ProcessStartInfo(taskmgr, "/0 /startup") { UseShellExecute = true }); }
        catch (System.ComponentModel.Win32Exception) { }   // the user declined the UAC prompt
    }

    // ---------- install and startup ----------

    static string InstallDir
    {
        get
        {
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                                "Programs", AppName);
        }
    }

    static int Install()
    {
        CloseRunning();
        string self = Assembly.GetExecutingAssembly().Location;
        string target = Path.Combine(InstallDir, AppName + ".exe");
        Directory.CreateDirectory(InstallDir);
        if (!string.Equals(self, target, StringComparison.OrdinalIgnoreCase)) File.Copy(self, target, true);
        // .NET obeys this file even before Main and it can load foreign code, so a planted one is replaced with an empty one
        File.WriteAllText(target + ".config", "<configuration/>");

        // An ordinary startup entry. Task Manager stores its on/off switch separately,
        // so reinstalling does not override the user's choice.
        using (RegistryKey k = Registry.CurrentUser.CreateSubKey(RunKey))
            k.SetValue(AppName, "\"" + target + "\" --background");
        File.Delete(Path.Combine(Path.GetDirectoryName(ShortcutPath), "ASCII \u041E\u043A\u043E.lnk"));   // shortcut of version 1.0
        Shortcut(target);

        Process.Start(new ProcessStartInfo(target) { UseShellExecute = true });
        return 0;
    }

    static int Uninstall()
    {
        CloseRunning();
        using (RegistryKey k = Registry.CurrentUser.CreateSubKey(RunKey))
            k.DeleteValue(AppName, false);
        File.Delete(ShortcutPath);
        return 0;
    }

    static string ShortcutPath
    {
        get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "ASCII Eye.lnk"); }
    }

    /// <summary>Start menu shortcut, so the app can be found by search.</summary>
    static void Shortcut(string target)
    {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link = shell.CreateShortcut(ShortcutPath);
        link.TargetPath = target;
        link.Description = "An eye made of characters on your desktop";
        link.Save();
    }

    static void CloseRunning()
    {
        CloseWindow(null, SettingsWindow.Caption);
        CloseWindow(null, "ASCII \u041E\u043A\u043E \u2014 \u043D\u0430\u043B\u0430\u0448\u0442\u0443\u0432\u0430\u043D\u043D\u044F");   // window title of version 1.0
        CloseWindow(ControllerClass, null);
    }

    /// <summary>Finds a window of this very app: another program may use the same title.</summary>
    static IntPtr OwnWindow(string cls, string title, out uint pid)
    {
        IntPtr h = IntPtr.Zero;
        pid = 0;
        while ((h = Native.FindWindowEx(IntPtr.Zero, h, cls, title)) != IntPtr.Zero)
        {
            Native.GetWindowThreadProcessId(h, out pid);
            try
            {
                using (Process p = Process.GetProcessById((int)pid))
                    if (string.Equals(p.ProcessName, AppName, StringComparison.OrdinalIgnoreCase)) return h;
            }
            catch (ArgumentException) { }           // the process has just exited
            catch (InvalidOperationException) { }
        }
        return IntPtr.Zero;
    }

    static void CloseWindow(string cls, string title)
    {
        uint pid;
        IntPtr h = OwnWindow(cls, title, out pid);
        if (h == IntPtr.Zero) return;
        Native.PostMessage(h, Native.WM_CLOSE, IntPtr.Zero, IntPtr.Zero);
        try { using (Process p = Process.GetProcessById((int)pid)) p.WaitForExit(5000); }
        catch (ArgumentException) { }   // already exited
    }

    // ---------- main loop ----------

    static void Run()
    {
        instance = Native.GetModuleHandle(null);
        Native.EnableEfficiencyMode();

        controllerProc = ControllerProc;
        wallProc = WallProc;
        RegisterClass(ControllerClass, controllerProc);
        RegisterClass(WallClass, wallProc);
        taskbarCreated = Native.RegisterWindowMessage("TaskbarCreated");

        controller = Native.CreateWindowEx(0x80, ControllerClass, null, unchecked((int)0x80000000),
                                           0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, instance, IntPtr.Zero);
        Native.WTSRegisterSessionNotification(controller, 0);
        Guid display = DisplayState;
        Native.RegisterPowerSettingNotification(controller, ref display, 0);

        trayIcon = Native.LoadIcon(instance, new IntPtr(32512));
        AddTray();
        LoadSettings();
        Build();

        IntPtr timer = Native.CreateWaitableTimerEx(IntPtr.Zero, null, 2, 0x1F0003);
        if (timer == IntPtr.Zero) timer = Native.CreateWaitableTimerEx(IntPtr.Zero, null, 0, 0x1F0003);

        Stopwatch clock = Stopwatch.StartNew();
        double last = 0, next = 0, nextCoverCheck = 0;
        Native.MSG msg;

        while (!quit)
        {
            while (Native.PeekMessage(out msg, IntPtr.Zero, 0, 0, 1))
            {
                if (msg.message == Native.WM_QUIT) { quit = true; break; }
                Native.DispatchMessage(ref msg);
            }
            if (quit) break;

            double now = clock.Elapsed.TotalSeconds;
            if (now >= next || reloaded)
            {
                reloaded = false;
                if (rebuild) Build();

                bool stopped = paused || locked || displayOff || eyes.Count == 0;
                double delay = 1.0;
                if (!stopped)
                {
                    if (now >= nextCoverCheck)
                    {
                        Coverage.Update(eyes);
                        nextCoverCheck = now + 0.4;
                    }
                    Native.POINT cur;
                    bool haveCursor = Native.GetCursorPos(out cur);
                    float dt = (float)Math.Min(now - last, 0.1);
                    bool visible = false, active = false;
                    for (int i = 0; i < eyes.Count; i++)
                    {
                        if (eyes[i].Covered && !eyes[i].Stale) continue;   // a covered eye is drawn once after a change
                        visible = true;
                        active |= eyes[i].Frame(now, dt, cur, haveCursor);
                    }
                    delay = !visible ? 0.4 : active ? 1.0 / ActiveFps : 1.0 / IdleFps;
                }
                last = now;
                next = Math.Max(next + delay, now + delay * 0.5);
                if (next > now + delay) next = now + delay;
            }

            long due = -Math.Max(1, (long)((next - clock.Elapsed.TotalSeconds) * 1e7));
            Native.SetWaitableTimer(timer, ref due, 0, IntPtr.Zero, IntPtr.Zero, false);
            Native.MsgWaitForMultipleObjectsEx(1, ref timer, 0xFFFFFFFF, 0x04FF, 4);
        }

        Clear();
        Native.NOTIFYICONDATA n = TrayData();
        Native.Shell_NotifyIcon(2, ref n);
        Native.DestroyWindow(controller);
    }

    /// <summary>Returns true if the look has changed: the other look needs a different grid.</summary>
    static bool LoadSettings()
    {
        Settings s = Settings.Load();
        Lang.Use(s.Language);
        return Eye.Apply(s);
    }

    static void RegisterClass(string name, Native.WndProc proc)
    {
        Native.WNDCLASSEX c = new Native.WNDCLASSEX();
        c.cbSize = Marshal.SizeOf(typeof(Native.WNDCLASSEX));
        c.lpfnWndProc = proc;
        c.hInstance = instance;
        c.lpszClassName = name;
        Native.RegisterClassEx(ref c);
    }

    static void Clear()
    {
        foreach (Eye e in eyes)
        {
            e.Dispose();
            Native.DestroyWindow(e.Window);
        }
        eyes.Clear();
    }

    static void Build()
    {
        rebuild = false;
        Clear();
        IntPtr parent, above;
        if (!Desktop.Find(out parent, out above)) return;   // Explorer is not ready yet; TaskbarCreated will follow

        List<Native.RECT> monitors = new List<Native.RECT>(), works = new List<Native.RECT>();
        Native.EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero,
            delegate(IntPtr m, IntPtr dc, ref Native.RECT r, IntPtr l) {
                Native.MONITORINFO mi = new Native.MONITORINFO();
                mi.cbSize = Marshal.SizeOf(typeof(Native.MONITORINFO));
                works.Add(Native.GetMonitorInfo(m, ref mi) ? mi.rcWork : r);
                monitors.Add(r);
                return true;
            }, IntPtr.Zero);

        for (int i = 0; i < monitors.Count; i++)
        {
            Native.RECT r = monitors[i];
            Native.POINT p; p.x = r.left; p.y = r.top;
            Native.ScreenToClient(parent, ref p);
            // WS_EX_LAYERED is required: on Windows 11 24H2+ Progman has no GDI surface of its own
            IntPtr h = Native.CreateWindowEx(0x80000 | 0x08000000, WallClass, null, 0x40000000 | 0x04000000,
                p.x, p.y, r.right - r.left, r.bottom - r.top, parent, IntPtr.Zero, instance, IntPtr.Zero);
            if (h == IntPtr.Zero) continue;
            Native.SetLayeredWindowAttributes(h, 0, 255, 2);
            Eye eye = Eye.Create(h, r, works[i], 0);
            if (eye == null) { Native.DestroyWindow(h); continue; }
            eyes.Add(eye);
            Native.SetWindowPos(h, above, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
        }
        GC.Collect();       // rare: drops the big tables of the previous eyes
    }

    static IntPtr WallProc(IntPtr h, uint m, IntPtr w, IntPtr l)
    {
        if (m == Native.WM_PAINT)
        {
            Native.PAINTSTRUCT ps;
            IntPtr dc = Native.BeginPaint(h, out ps);
            foreach (Eye e in eyes) if (e.Window == h) e.PaintAll(dc);
            Native.EndPaint(h, ref ps);
            return IntPtr.Zero;
        }
        if (m == Native.WM_ERASEBKGND) return new IntPtr(1);
        return Native.DefWindowProc(h, m, w, l);
    }

    static IntPtr ControllerProc(IntPtr h, uint m, IntPtr w, IntPtr l)
    {
        if (m == taskbarCreated && m != 0) { AddTray(); rebuild = true; return IntPtr.Zero; }
        switch (m)
        {
            case Native.WM_DISPLAYCHANGE: rebuild = true; break;
            case Native.WM_CLOSE:
                quit = true; return IntPtr.Zero;
            case Native.WM_ENDSESSION:
                if (w != IntPtr.Zero) quit = true;
                return IntPtr.Zero;
            case Native.WM_WTSSESSION_CHANGE:
                if (w.ToInt64() == 7) locked = true;
                if (w.ToInt64() == 8) locked = false;
                break;
            case Native.WM_POWERBROADCAST:
                Guid setting;
                int value;
                if (w.ToInt64() == 0x8013 && Native.ReadPowerSetting(l, out setting, out value) && setting == DisplayState) displayOff = value == 0;
                return new IntPtr(1);
            case Native.WM_RELOAD:
                reloaded = true;            // shown at once, without waiting for the next frame
                if (LoadSettings()) { rebuild = true; return IntPtr.Zero; }
                foreach (Eye e in eyes) e.Invalidate();
                return IntPtr.Zero;
            case Native.WM_TRAY:
                long ev = l.ToInt64() & 0xFFFF;
                if (ev == 0x0202) Start("");
                if (ev == 0x0205) ShowMenu();
                return IntPtr.Zero;
        }
        return Native.DefWindowProc(h, m, w, l);
    }

    // ---------- tray icon ----------

    static Native.NOTIFYICONDATA TrayData()
    {
        Native.NOTIFYICONDATA n = new Native.NOTIFYICONDATA();
        n.cbSize = Marshal.SizeOf(typeof(Native.NOTIFYICONDATA));
        n.hWnd = controller;
        n.uID = 1;
        n.uFlags = 1 | 2 | 4;
        n.uCallbackMessage = Native.WM_TRAY;
        n.hIcon = trayIcon;
        n.szTip = "ASCII Eye";
        return n;
    }

    static void AddTray()
    {
        Native.NOTIFYICONDATA n = TrayData();
        Native.Shell_NotifyIcon(0, ref n);
    }

    static void ShowMenu()
    {
        IntPtr menu = Native.CreatePopupMenu();
        Native.AppendMenu(menu, 0, 4, Lang.T("settings"));
        Native.AppendMenu(menu, 0, 1, Lang.T(paused ? "resume" : "pause"));
        Native.AppendMenu(menu, 0, 2, Lang.T("startup"));
        Native.AppendMenu(menu, 0x800, 0, null);
        Native.AppendMenu(menu, 0, 3, Lang.T("exit"));
        Native.POINT p;
        Native.GetCursorPos(out p);
        Native.SetForegroundWindow(controller);
        int cmd = Native.TrackPopupMenu(menu, 0x0100 | 0x0020, p.x, p.y, 0, controller, IntPtr.Zero);
        Native.DestroyMenu(menu);
        if (cmd == 1) paused = !paused;
        if (cmd == 3) quit = true;
        if (cmd == 2) OpenStartupApps();
        if (cmd == 4) Start("");
    }
}

/// <summary>Finds the place between the wallpaper and the desktop icons.</summary>
static class Desktop
{
    public static bool Find(out IntPtr parent, out IntPtr above)
    {
        parent = above = IntPtr.Zero;
        IntPtr progman = Native.FindWindow("Progman", null);
        if (progman == IntPtr.Zero) return false;

        IntPtr res;
        Native.SendMessageTimeout(progman, 0x052C, new IntPtr(0xD), new IntPtr(1), 0, 1000, out res);

        // Windows 11 24H2+: the icons stay inside Progman
        IntPtr view = Native.FindWindowEx(progman, IntPtr.Zero, "SHELLDLL_DefView", null);
        if (view != IntPtr.Zero) { parent = progman; above = view; return true; }

        // Older versions: draw in a separate WorkerW behind the icons
        IntPtr found = IntPtr.Zero;
        Native.EnumWindows(delegate(IntPtr h, IntPtr l)
        {
            if (Native.FindWindowEx(h, IntPtr.Zero, "SHELLDLL_DefView", null) == IntPtr.Zero) return true;
            found = Native.FindWindowEx(IntPtr.Zero, h, "WorkerW", null);
            return false;
        }, IntPtr.Zero);
        parent = found;
        return found != IntPtr.Zero;
    }
}

/// <summary>Finds monitors fully covered by a window (game, maximized browser); they are not drawn.</summary>
static class Coverage
{
    static List<Eye> targets;
    static int remaining;
    static readonly Native.EnumWindowsProc visit = Visit;

    public static void Update(List<Eye> eyes)
    {
        targets = eyes;
        remaining = eyes.Count;
        foreach (Eye e in eyes) e.Covered = false;
        Native.EnumWindows(visit, IntPtr.Zero);
    }

    static bool Visit(IntPtr h, IntPtr l)
    {
        if (!Native.IsWindowVisible(h) || Native.IsIconic(h)) return true;
        Native.RECT r;
        Native.GetWindowRect(h, out r);
        for (int i = 0; i < targets.Count; i++)
        {
            Eye e = targets[i];
            if (e.Covered || r.left > e.Work.left || r.right < e.Work.right ||
                r.top > e.Work.top || r.bottom < e.Work.bottom) continue;
            if (!Opaque(h)) return true;
            e.Covered = true;
            if (--remaining == 0) return false;
        }
        return true;
    }

    static bool Opaque(IntPtr h)
    {
        int ex = Native.GetWindowLong(h, -20);
        if ((ex & 0x20) != 0 || (ex & 0x200080) == 0x200080) return false;  // transparent overlays and Progman itself
        if (h == Native.GetShellWindow()) return false;
        int cloaked;
        if (Native.DwmGetWindowAttribute(h, 14, out cloaked, 4) == 0 && cloaked != 0) return false;
        if ((ex & 0x80000) != 0)
        {
            uint key, flags; byte alpha;
            if (!Native.GetLayeredWindowAttributes(h, out key, out alpha, out flags)) return false;
            if ((flags & 1) != 0 || ((flags & 2) != 0 && alpha < 255)) return false;
        }
        return true;
    }
}
