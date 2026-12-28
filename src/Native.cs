using System;
using System.Runtime.InteropServices;

// System DLLs load from System32 only: a file with the same name next to the exe is ignored
[assembly: DefaultDllImportSearchPaths(DllImportSearchPath.System32)]

/// <summary>Win32 API declarations.</summary>
static unsafe class Native
{
    public const uint WM_PAINT = 0x000F, WM_CLOSE = 0x0010, WM_QUIT = 0x0012, WM_ERASEBKGND = 0x0014,
        WM_ENDSESSION = 0x0016, WM_DISPLAYCHANGE = 0x007E, WM_POWERBROADCAST = 0x0218,
        WM_WTSSESSION_CHANGE = 0x02B1, WM_TRAY = 0x8001, WM_RELOAD = 0x8002;

    public delegate IntPtr WndProc(IntPtr h, uint m, IntPtr w, IntPtr l);
    public delegate bool EnumWindowsProc(IntPtr h, IntPtr l);
    public delegate bool MonitorProc(IntPtr m, IntPtr dc, ref RECT r, IntPtr l);

    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x, y; }
    [StructLayout(LayoutKind.Sequential)] public struct SIZE { public int cx, cy; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct MONITORINFO { public int cbSize; public RECT rcMonitor, rcWork; public int dwFlags; }
    [StructLayout(LayoutKind.Sequential)]
    public struct MSG { public IntPtr hwnd; public uint message; public IntPtr w, l; public uint time; public POINT pt; }
    [StructLayout(LayoutKind.Sequential)]
    public struct PAINTSTRUCT { public IntPtr hdc; public int erase; public RECT rc; public int restore, incUpdate; public fixed byte reserved[32]; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct WNDCLASSEX
    {
        public int cbSize, style; public WndProc lpfnWndProc; public int cbClsExtra, cbWndExtra;
        public IntPtr hInstance, hIcon, hCursor, hbrBackground; public string lpszMenuName, lpszClassName; public IntPtr hIconSm;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct NOTIFYICONDATA
    {
        public int cbSize; public IntPtr hWnd; public int uID, uFlags; public uint uCallbackMessage; public IntPtr hIcon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string szTip;
        public int dwState, dwStateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string szInfo;
        public int uVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string szInfoTitle;
        public int dwInfoFlags; public Guid guidItem; public IntPtr hBalloonIcon;
    }
    [StructLayout(LayoutKind.Sequential)]
    public struct BITMAPINFO
    {
        public int biSize, biWidth, biHeight; public short biPlanes, biBitCount;
        public int biCompression, biSizeImage, biXPels, biYPels, biClrUsed, biClrImportant, color;
    }

    public static BITMAPINFO TopDown32(int w, int h)
    {
        BITMAPINFO b = new BITMAPINFO();
        b.biSize = 40; b.biWidth = w; b.biHeight = -h; b.biPlanes = 1; b.biBitCount = 32;
        return b;
    }

    const string U = "user32.dll", G = "gdi32.dll", K = "kernel32.dll";
    const CharSet W = CharSet.Unicode;

    [DllImport(K, CharSet = W)] public static extern IntPtr GetModuleHandle(string n);
    [DllImport(K, CharSet = W, EntryPoint = "CreateWaitableTimerExW")] public static extern IntPtr CreateWaitableTimerEx(IntPtr a, string n, uint f, uint access);
    [DllImport(K)] public static extern bool SetWaitableTimer(IntPtr t, ref long due, int period, IntPtr f, IntPtr a, bool resume);
    [DllImport(K)] static extern bool SetDefaultDllDirectories(uint flags);
    [DllImport(K)] static extern IntPtr GetCurrentProcess();
    [DllImport(K)] static extern bool ReadProcessMemory(IntPtr p, IntPtr from, void* to, IntPtr size, out IntPtr done);
    [DllImport(K)] static extern bool SetPriorityClass(IntPtr p, uint c);
    [DllImport(K)] static extern bool SetProcessInformation(IntPtr p, int cls, uint* info, int size);

    [DllImport(U, CharSet = W)] public static extern ushort RegisterClassEx(ref WNDCLASSEX c);
    [DllImport(U, CharSet = W)] public static extern IntPtr CreateWindowEx(int ex, string cls, string name, int style, int x, int y, int w, int h, IntPtr parent, IntPtr menu, IntPtr inst, IntPtr p);
    [DllImport(U)] public static extern bool DestroyWindow(IntPtr h);
    [DllImport(U, CharSet = W)] public static extern IntPtr DefWindowProc(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport(U, CharSet = W)] public static extern bool PeekMessage(out MSG m, IntPtr h, uint a, uint b, uint remove);
    [DllImport(U, CharSet = W)] public static extern IntPtr DispatchMessage(ref MSG m);
    [DllImport(U, CharSet = W)] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport(U, CharSet = W)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint ms, out IntPtr res);
    [DllImport(U)] public static extern uint MsgWaitForMultipleObjectsEx(uint n, ref IntPtr handles, uint ms, uint mask, uint flags);
    [DllImport(U, CharSet = W)] public static extern uint RegisterWindowMessage(string s);
    [DllImport(U, CharSet = W)] public static extern IntPtr FindWindow(string c, string n);
    [DllImport(U, CharSet = W)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string c, string n);
    [DllImport(U)] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport(U)] public static extern bool EnumWindows(EnumWindowsProc p, IntPtr l);
    [DllImport(U)] public static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, MonitorProc p, IntPtr l);
    [DllImport(U, CharSet = W)] public static extern bool GetMonitorInfo(IntPtr m, ref MONITORINFO i);
    [DllImport(U)] public static extern bool ScreenToClient(IntPtr h, ref POINT p);
    [DllImport(U)] public static extern bool GetCursorPos(out POINT p);
    [DllImport(U)] static extern short GetAsyncKeyState(int key);
    [DllImport(U)] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport(U)] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport(U)] public static extern bool IsIconic(IntPtr h);
    [DllImport(U)] public static extern IntPtr GetShellWindow();
    [DllImport(U, CharSet = W)] public static extern int GetWindowLong(IntPtr h, int i);
    [DllImport(U)] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hh, uint f);
    [DllImport(U)] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport(U)] public static extern bool SetLayeredWindowAttributes(IntPtr h, uint key, byte alpha, uint f);
    [DllImport(U)] public static extern bool GetLayeredWindowAttributes(IntPtr h, out uint key, out byte alpha, out uint f);
    [DllImport(U)] public static extern IntPtr BeginPaint(IntPtr h, out PAINTSTRUCT p);
    [DllImport(U)] public static extern bool EndPaint(IntPtr h, ref PAINTSTRUCT p);
    [DllImport(U)] public static extern IntPtr GetDC(IntPtr h);
    [DllImport(U)] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport(U)] public static extern int FillRect(IntPtr dc, ref RECT r, IntPtr b);
    [DllImport(U, CharSet = W)] public static extern IntPtr LoadIcon(IntPtr inst, IntPtr id);
    [DllImport(U)] public static extern IntPtr CreatePopupMenu();
    [DllImport(U)] public static extern bool DestroyMenu(IntPtr m);
    [DllImport(U, CharSet = W)] public static extern bool AppendMenu(IntPtr m, uint f, int id, string s);
    [DllImport(U)] public static extern int TrackPopupMenu(IntPtr m, uint f, int x, int y, int r, IntPtr h, IntPtr rc);
    [DllImport(U)] public static extern IntPtr RegisterPowerSettingNotification(IntPtr h, ref Guid g, int f);
    [DllImport("wtsapi32.dll")] public static extern bool WTSRegisterSessionNotification(IntPtr h, int f);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int size);
    [DllImport("dwmapi.dll")] public static extern int DwmSetWindowAttribute(IntPtr h, int a, ref int v, int size);
    [DllImport(U)] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("shell32.dll", CharSet = W)] public static extern bool Shell_NotifyIcon(int m, ref NOTIFYICONDATA d);

    [DllImport(G)] public static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport(G)] public static extern bool DeleteDC(IntPtr dc);
    [DllImport(G)] public static extern IntPtr CreateDIBSection(IntPtr dc, ref BITMAPINFO b, uint usage, out void* bits, IntPtr s, uint o);
    [DllImport(G)] public static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
    [DllImport(G)] public static extern bool DeleteObject(IntPtr o);
    [DllImport(G)] public static extern IntPtr CreateSolidBrush(uint c);
    [DllImport(G)] public static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint rop);
    [DllImport(G)] public static extern bool GdiFlush();
    [DllImport(G)] public static extern uint SetBkColor(IntPtr dc, uint c);
    [DllImport(G)] public static extern uint SetTextColor(IntPtr dc, uint c);
    [DllImport(G, CharSet = W)] public static extern IntPtr CreateFont(int h, int w, int e, int o, int weight, uint i, uint u, uint s, uint cs, uint op, uint cp, uint q, uint pf, string face);
    [DllImport(G, CharSet = W)] public static extern bool GetTextExtentPoint32(IntPtr dc, string s, int n, out SIZE z);
    [DllImport(G, CharSet = W)] public static extern bool ExtTextOut(IntPtr dc, int x, int y, uint opt, ref RECT r, string s, uint n, IntPtr dx);

    /// <summary>The same limit for DLLs that the .NET libraries load.</summary>
    public static void OnlySystemDlls()
    {
        try { SetDefaultDllDirectories(0x800); }   // LOAD_LIBRARY_SEARCH_SYSTEM32
        catch (EntryPointNotFoundException) { }
    }

    /// <summary>Reads POWERBROADCAST_SETTING. Any program can send the message with a wrong address; this read fails instead of crashing.</summary>
    public static bool ReadPowerSetting(IntPtr address, out Guid setting, out int value)
    {
        int* data = stackalloc int[6];          // GUID, length, value
        IntPtr done;
        bool ok = ReadProcessMemory(GetCurrentProcess(), address, data, new IntPtr(24), out done);
        setting = ok ? *(Guid*)data : Guid.Empty;
        value = ok ? data[5] : 0;
        return ok;
    }

    static bool mouseDown;

    /// <summary>The left or the right mouse button has been pressed since the last call. Nothing but these two buttons is ever read.</summary>
    public static bool MousePressed()
    {
        int state = GetAsyncKeyState(1) | GetAsyncKeyState(2);
        bool down = (state & 0x8000) != 0, pressed = (state & 1) != 0 || down && !mouseDown;
        mouseDown = down;
        return pressed;
    }

    /// <summary>Low priority plus EcoQoS: Windows runs the app on efficient cores.</summary>
    public static void EnableEfficiencyMode()
    {
        IntPtr p = GetCurrentProcess();
        SetPriorityClass(p, 0x4000);
        uint* s = stackalloc uint[3];
        s[0] = 1; s[1] = 1; s[2] = 1;
        try { SetProcessInformation(p, 4, s, 12); }
        catch (EntryPointNotFoundException) { }   // Windows before 1709
    }
}
