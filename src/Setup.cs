using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Windows.Forms;
using Microsoft.Win32;

/// <summary>Installs the program for the current user and removes it. No administrator rights are needed.</summary>
static class Setup
{
    const string AppName = "AsciiEye", Title = "ASCII Eye";
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\" + AppName;   // the list of apps in Windows settings

    static string Self { get { return Assembly.GetExecutingAssembly().Location; } }

    static string DefaultDir
    {
        get
        {
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                                "Programs", AppName);
        }
    }

    /// <summary>The folder with the installed program, or the usual one if it is not installed yet.</summary>
    static string InstallDir
    {
        get
        {
            using (RegistryKey k = Registry.CurrentUser.OpenSubKey(UninstallKey))
            {
                string dir = k == null ? null : k.GetValue("InstallLocation") as string;
                // only a folder on a local drive that really holds the program
                if (dir != null && dir.Length > 3 && dir[1] == ':' && dir[2] == '\\' && File.Exists(dir + "\\" + AppName + ".exe")) return dir;
            }
            return DefaultDir;
        }
    }

    static string ExeIn(string dir) { return Path.Combine(dir, AppName + ".exe"); }

    static bool Same(string a, string b) { return string.Equals(a, b, StringComparison.OrdinalIgnoreCase); }

    static string ShortcutPath
    {
        get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), Title + ".lnk"); }
    }

    /// <summary>This very file is the installed one.</summary>
    public static bool Installed { get { return Same(Self, ExeIn(InstallDir)); } }

    /// <summary>The program always gets a folder of its own, so that removing it cannot touch other files. Null if the place does not fit.</summary>
    static string OwnFolder(string chosen)
    {
        try
        {
            string dir = Path.GetFullPath(chosen).TrimEnd('\\');
            if (!Same(Path.GetFileName(dir), AppName)) dir += "\\" + AppName;
            return new DriveInfo(dir).DriveType == DriveType.Fixed ? dir : null;    // a network or USB drive may be missing at startup
        }
        catch (ArgumentException) { return null; }
        catch (NotSupportedException) { return null; }
        catch (PathTooLongException) { return null; }
    }

    /// <summary>Puts the new program into the folder under a temporary name. Nothing that already works is touched before this succeeds.</summary>
    static bool Unpack(string dir)
    {
        bool created = false;
        try
        {
            if (!Directory.Exists(dir)) { Directory.CreateDirectory(dir); created = true; }
            else if (!Same(dir, DefaultDir) && !File.Exists(ExeIn(dir)) && Directory.GetFileSystemEntries(dir).Length > 0) return false;   // somebody else's files
            if (!Same(dir, DefaultDir)) Protect(dir);
            File.Delete(ExeIn(dir) + ".new");       // overwriting would keep the permissions of a planted file
            // written anew instead of copied: the mark "downloaded from the internet" would make Windows ask at every start
            File.WriteAllBytes(ExeIn(dir) + ".new", File.ReadAllBytes(Self));
            return true;
        }
        catch (Exception ex)
        {
            if (!(ex is IOException || ex is UnauthorizedAccessException || ex is InvalidOperationException)) throw;
            try
            {
                File.Delete(ExeIn(dir) + ".new");
                if (created) Directory.Delete(dir);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return false;
        }
    }

    /// <summary>
    /// Outside the user's own folders Windows lets every user of the computer change files, and this program starts by itself.
    /// So only this user, the administrators and the system get access.
    /// </summary>
    static void Protect(string dir)
    {
        if (new DriveInfo(dir).DriveFormat == "FAT32" || new DriveInfo(dir).DriveFormat == "exFAT") return;     // no permissions there
        DirectorySecurity s = new DirectorySecurity();
        s.SetAccessRuleProtection(true, false);
        SecurityIdentifier user;
        using (WindowsIdentity me = WindowsIdentity.GetCurrent()) user = me.User;
        foreach (SecurityIdentifier who in new[] { user, new SecurityIdentifier(WellKnownSidType.LocalSystemSid, null),
                                                   new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid, null) })
            s.AddAccessRule(new FileSystemAccessRule(who, FileSystemRights.FullControl,
                InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit, PropagationFlags.None, AccessControlType.Allow));
        Directory.SetAccessControl(dir, s);         // fails in a folder that belongs to somebody else
        DirectorySecurity owner = new DirectorySecurity();
        owner.SetOwner(user);                       // possible only now, with full control
        Directory.SetAccessControl(dir, owner);
    }

    /// <summary>"--install" without a window. No folder means the usual one, or the one the program is already in.</summary>
    public static int InstallQuietly(string folder)
    {
        Prepare();
        return Try(delegate { return Install(folder ?? InstallDir); }) ? 0 : 1;
    }

    static bool Install(string folder)
    {
        string old = InstallDir, dir = OwnFolder(folder);
        if (Directory.Exists(old)) File.Delete(ExeIn(old) + ".new");       // left by an update that was cut short
        if (dir == null || !Unpack(dir))
        {
            MessageBox.Show(Lang.T("folder.bad"), Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return false;
        }
        string exe = ExeIn(dir);
        if (File.Exists(ExeIn(old) + ".new")) old = dir;        // two names of one folder

        CloseRunning();
        if (Same(Self, exe)) File.Delete(exe + ".new");
        else
        {
            File.Delete(exe);
            File.Move(exe + ".new", exe);
        }
        // .NET obeys this file even before Main and it can load foreign code, so a planted one is replaced with an empty one
        File.Delete(exe + ".config");
        File.WriteAllText(exe + ".config", "<configuration/>");
        if (!Same(old, dir) && File.Exists(Path.Combine(old, "settings.ini")))
            File.Copy(Path.Combine(old, "settings.ini"), Path.Combine(dir, "settings.ini"), true);

        // An ordinary startup entry. Task Manager stores its on/off switch separately,
        // so reinstalling does not override the user's choice.
        using (RegistryKey k = Registry.CurrentUser.CreateSubKey(RunKey))
            k.SetValue(AppName, "\"" + exe + "\" --background");
        using (RegistryKey k = Registry.CurrentUser.CreateSubKey(UninstallKey))
        {
            k.SetValue("DisplayName", Title);
            k.SetValue("DisplayVersion", VersionText);
            k.SetValue("DisplayIcon", exe);
            k.SetValue("Publisher", Title + " (open source, MIT)");
            k.SetValue("URLInfoAbout", "https://github.com/Spoonles/ascii-eye");
            k.SetValue("InstallLocation", dir);
            k.SetValue("UninstallString", "\"" + exe + "\" --remove");
            k.SetValue("EstimatedSize", (int)(new FileInfo(exe).Length / 1024), RegistryValueKind.DWord);
            k.SetValue("NoModify", 1, RegistryValueKind.DWord);
            k.SetValue("NoRepair", 1, RegistryValueKind.DWord);
        }
        File.Delete(Path.Combine(Path.GetDirectoryName(ShortcutPath), "ASCII \u041E\u043A\u043E.lnk"));   // shortcut of version 1.0
        Shortcut(exe);
        if (!Same(old, dir) && File.Exists(ExeIn(old))) DeleteFiles(old);       // the program has moved

        Process.Start(new ProcessStartInfo(exe) { UseShellExecute = true });
        return true;
    }

    /// <summary>Everything except the files, which uninstall.ps1 or DeleteFiles removes.</summary>
    public static int Uninstall()
    {
        CloseRunning();
        using (RegistryKey k = Registry.CurrentUser.CreateSubKey(RunKey))
            k.DeleteValue(AppName, false);
        Registry.CurrentUser.DeleteSubKeyTree(UninstallKey, false);
        File.Delete(ShortcutPath);
        return 0;
    }

    /// <summary>
    /// A running program cannot delete its own file, so the last step is left to cmd, which waits for the exit.
    /// The folder goes through a variable that is read last (/v:on): its name never becomes a part of the command.
    /// </summary>
    static void DeleteFiles(string dir)
    {
        foreach (string name in new[] { "settings.ini", "settings.ini.tmp", AppName + ".exe.config", AppName + ".exe.new" })
            File.Delete(Path.Combine(dir, name));
        string system = Environment.SystemDirectory;
        ProcessStartInfo cmd = new ProcessStartInfo(Path.Combine(system, "cmd.exe"),
            "/d /v:on /c for /l %i in (1,1,20) do @if exist \"!ASCII_EYE_DIR!\\" + AppName + ".exe\" (" +
            "\"!ASCII_EYE_SYS!\\ping.exe\" -n 2 127.0.0.1 >nul & del /f /q \"!ASCII_EYE_DIR!\\" + AppName + ".exe\") else (" +
            "rd \"!ASCII_EYE_DIR!\" 2>nul & exit)");
        cmd.EnvironmentVariables["ASCII_EYE_DIR"] = dir;
        cmd.EnvironmentVariables["ASCII_EYE_SYS"] = system;
        cmd.WorkingDirectory = system;
        cmd.UseShellExecute = false;
        cmd.CreateNoWindow = true;
        Process.Start(cmd).Dispose();
    }

    /// <summary>Start menu shortcut, so the app can be found by search.</summary>
    static void Shortcut(string exe)
    {
        // not WScript.Shell: it fails when the folder has letters of another language
        IShellLink link = (IShellLink)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("00021401-0000-0000-C000-000000000046")));
        link.SetPath(exe);
        link.SetDescription("An eye made of characters on your desktop");
        ((IPersistFile)link).Save(ShortcutPath, true);
    }

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellLink
    {
        // the order is the contract; only two methods are used
        void GetPath(); void GetIDList(); void SetIDList(); void GetDescription();
        void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string text);
        void GetWorkingDirectory(); void SetWorkingDirectory(); void GetArguments(); void SetArguments(); void GetHotkey(); void SetHotkey();
        void GetShowCmd(); void SetShowCmd(); void GetIconLocation(); void SetIconLocation(); void SetRelativePath(); void Resolve();
        void SetPath([MarshalAs(UnmanagedType.LPWStr)] string file);
    }

    static void CloseRunning()
    {
        CloseWindow(null, SettingsWindow.Caption);
        CloseWindow(null, "ASCII \u041E\u043A\u043E \u2014 \u043D\u0430\u043B\u0430\u0448\u0442\u0443\u0432\u0430\u043D\u043D\u044F");   // window title of version 1.0
        CloseWindow(Program.ControllerClass, null);
    }

    /// <summary>Finds a window of this very app: another program may use the same title.</summary>
    public static IntPtr OwnWindow(string cls, string title, out uint pid)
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

    // ---------- windows ----------

    static string VersionText
    {
        get { Version v = Assembly.GetExecutingAssembly().GetName().Version; return v.Major + "." + v.Minor; }
    }

    /// <summary>The first window of a downloaded program. Returns true if the user wants to run it without installing.</summary>
    public static bool Offer()
    {
        Prepare();
        string folder = InstallDir;
        for (;;)
        {
            DialogResult answer = Ask("install.text", "install", "portable", ref folder);
            if (answer != DialogResult.Yes) return answer == DialogResult.No;
            string chosen = folder;
            if (Try(delegate { return Install(chosen); })) return false;
        }
    }

    /// <summary>"Uninstall" in Windows settings.</summary>
    public static int Remove()
    {
        Prepare();
        string dir = InstallDir, none = null;       // read now: Uninstall forgets it
        if (Ask("remove.text", "remove", "cancel", ref none) == DialogResult.Yes)
            Try(delegate { Uninstall(); if (Directory.Exists(dir)) DeleteFiles(dir); return true; });
        return 0;
    }

    static bool Try(Func<bool> work)
    {
        try { return work(); }
        catch (Exception ex)
        {
            if (!(ex is IOException || ex is UnauthorizedAccessException || ex is System.Security.SecurityException ||
                  ex is System.ComponentModel.Win32Exception || ex is System.Runtime.InteropServices.COMException)) throw;
            MessageBox.Show(Lang.T("savefail") + ": " + ex.Message, Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return false;
        }
    }

    static void Prepare()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Lang.Use(Settings.Load(Path.Combine(InstallDir, "settings.ini")).Language);
    }

    /// <summary>A small window with a text and two buttons: Yes for the first one, No for the second, Cancel if it was closed.</summary>
    /// <param name="folder">where to install; null hides this line</param>
    static DialogResult Ask(string text, string yes, string no, ref string folder)
    {
        using (Form f = new Form())
        {
            float dpi;
            using (Graphics g = f.CreateGraphics()) dpi = g.DpiX / 96f;
            Theme.SetScale(dpi);
            int edge = Theme.S(24), width = Theme.S(440), inner = width - 2 * edge;
            bool rtl = Lang.T("dir") == "rtl";
            f.Text = Title + " " + VersionText;
            f.Icon = Icon.ExtractAssociatedIcon(Self);
            f.AutoScaleMode = AutoScaleMode.None;
            f.Font = Theme.Text;
            f.BackColor = Theme.Back;
            f.ForeColor = Theme.Ink;
            f.FormBorderStyle = FormBorderStyle.FixedSingle;
            f.MaximizeBox = f.MinimizeBox = false;
            f.StartPosition = FormStartPosition.CenterScreen;
            f.HandleCreated += delegate { Theme.DarkTitleBar(f.Handle); };
            f.Shown += delegate { f.Activate(); };

            Label name = new Label(), about = new Label();
            name.Text = f.Text;
            name.Font = new Font("Segoe UI Semibold", 22f * Theme.Scale, GraphicsUnit.Pixel);
            name.SetBounds(edge, Theme.S(18), inner, Theme.S(34));
            about.Text = Lang.T(text);
            about.Font = new Font("Segoe UI", 14f * Theme.Scale, GraphicsUnit.Pixel);
            about.ForeColor = Theme.Dim;
            about.UseMnemonic = false;
            if (rtl) { name.TextAlign = ContentAlignment.TopRight; about.RightToLeft = RightToLeft.Yes; }
            int height = about.GetPreferredSize(new Size(inner, 0)).Height + Theme.S(4);
            about.SetBounds(edge, Theme.S(58), inner, height);
            f.Controls.Add(name);
            f.Controls.Add(about);

            int gap = Theme.S(10), y = about.Bottom + Theme.S(16);
            TextBox path = folder == null ? null : FolderRow(f, folder, edge, ref y, inner, rtl);
            int half = (inner - gap) / 2;
            for (int i = 0; i < 2; i++)
            {
                Button b = Theme.MakeButton(Lang.T(i == 0 ? yes : no));
                b.DialogResult = i == 0 ? DialogResult.Yes : DialogResult.No;
                b.SetBounds(edge + i * (half + gap), y, half, Theme.S(40));
                if (i == 0) { f.AcceptButton = b; b.BackColor = Theme.Accent; b.FlatAppearance.MouseOverBackColor = Theme.AccentHover; }
                if (rtl) b.RightToLeft = RightToLeft.Yes;
                f.Controls.Add(b);
                Theme.Fit(b, Theme.S(18));
            }
            f.ClientSize = new Size(width, y + Theme.S(40) + edge);
            f.ActiveControl = f.AcceptButton as Control;
            DialogResult answer = f.ShowDialog();
            if (path != null) folder = path.Text;
            return answer;
        }
    }

    /// <summary>The line with the folder and the button that changes it.</summary>
    static TextBox FolderRow(Form f, string folder, int edge, ref int y, int inner, bool rtl)
    {
        Label title = new Label();
        title.Text = Lang.T("folder");
        title.Font = Theme.Strong;
        Button change = Theme.MakeButton(Lang.T("change"));
        int width = Theme.S(120), height = Theme.S(28);
        title.SetBounds(rtl ? edge + width : edge, y, inner - width, height);
        title.TextAlign = rtl ? ContentAlignment.MiddleRight : ContentAlignment.MiddleLeft;
        f.Controls.Add(title);
        change.SetBounds(rtl ? edge : edge + inner - width, y, width, height);
        y += height + Theme.S(6);
        if (rtl) change.RightToLeft = RightToLeft.Yes;
        TextBox path = new TextBox();
        path.ReadOnly = true;
        path.TabStop = false;
        path.BackColor = Theme.Card;
        path.ForeColor = Theme.Ink;
        path.BorderStyle = BorderStyle.FixedSingle;
        path.AccessibleName = title.Text;
        path.Text = folder;
        path.Width = inner;
        path.Location = new Point(edge, y);
        f.Controls.Add(path);
        f.Controls.Add(change);
        Theme.Fit(change, Theme.S(12));
        y += path.PreferredHeight + Theme.S(20);

        change.Click += delegate
        {
            using (FolderBrowserDialog d = new FolderBrowserDialog())
            {
                d.Description = title.Text;
                string start = path.Text;
                while (start != null && !Directory.Exists(start)) start = Path.GetDirectoryName(start);
                d.SelectedPath = start ?? "";
                if (d.ShowDialog(f) != DialogResult.OK) return;
                string dir = OwnFolder(d.SelectedPath);
                if (dir != null) path.Text = dir;
                else MessageBox.Show(f, Lang.T("folder.bad"), Title, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        };
        return path;
    }
}
