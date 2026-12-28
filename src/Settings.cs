using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;

enum FlowMode
{
    Together,   // all colours are visible at once and move
    InTurn,     // the whole part has one colour, colours replace each other
    Still       // colours do not move
}

/// <summary>How the eye is drawn. Classic has its own code in Eye, the others are in Art.</summary>
enum Look { Classic, Realistic, Galaxy }

/// <summary>Parts of the eye, each with its own colours. The order matches the modes in Eye.</summary>
enum Part { Iris, White, Lids, Lashes }

/// <summary>Colours of one part of the eye.</summary>
sealed class PartStyle
{
    public bool Gradient;
    public int Solid;                                    // the colour used when the gradient is off
    public FlowMode Mode;
    public List<int> Colors;
    public int Speed = 3;                                // 1..10

    public PartStyle(bool gradient, FlowMode mode, int solid, params int[] colors)
    {
        Gradient = gradient;
        Mode = mode;
        Solid = solid;
        Colors = new List<int>(colors);
    }

    /// <summary>The part has more than one colour.</summary>
    public bool Coloured { get { return Gradient && Colors.Count > 1; } }

    /// <summary>There is something to animate: a single colour cannot flow.</summary>
    public bool Animated { get { return Coloured && Mode != FlowMode.Still; } }

    /// <summary>Seconds for a full loop of colours.</summary>
    public double Period { get { return 36.0 / (Speed + 1); } }
}

/// <summary>A gradient the user has saved, with an optional name.</summary>
sealed class SavedGradient
{
    public readonly List<int> Colors;
    string name;

    public SavedGradient(string title, List<int> colors) { Name = title; Colors = colors; }

    /// <summary>Without line breaks and semicolons, which separate the values in settings.ini.</summary>
    public string Name
    {
        get { return name; }
        set
        {
            StringBuilder clean = new StringBuilder();
            foreach (char c in value) if (clean.Length < Settings.MaxName) clean.Append(char.IsControl(c) || c == ';' || c == '\u2028' || c == '\u2029' ? ' ' : c);
            if (clean.Length > 0 && char.IsHighSurrogate(clean[clean.Length - 1])) clean.Length--;      // half of an emoji
            name = clean.ToString().Trim();
        }
    }
}

/// <summary>User settings, stored in settings.ini next to the program.</summary>
sealed class Settings
{
    public const int MaxColors = 8, MaxSaved = 7, MaxName = 20;
    public const int MinSize = 40, MaxSize = 150, DarkBackground = 0x07060B;
    const int MaxFileBytes = 16 * 1024;                  // a real file is about 1 KB

    static readonly string[] PartKeys = { "iris", "white", "lids", "lashes" };
    static readonly string[] LookKeys = { "", "realistic.", "galaxy." };

    readonly PartStyle[][] styles = Array.ConvertAll((Look[])Enum.GetValues(typeof(Look)), Defaults);
    public Look Look = Look.Classic;
    public string Language = Lang.Default;
    public List<int> MyColors = new List<int>();                 // colours the user has saved
    public List<SavedGradient> MyGradients = new List<SavedGradient>();

    // what the eye does by itself; Lively is the main switch for the others
    public bool Lively, Blinking, Sleeping, Pupil, Around, Clicks;
    public int BlinkRate;                                // 1..10
    // the place on the screen: percent of the usual size, shift from the centre -100..100
    public int Size, ShiftX, ShiftY, Background;

    public Settings()
    {
        ResetLife();
        ResetView();
    }

    public void ResetLife()
    {
        Lively = Blinking = Sleeping = Pupil = Around = true;
        Clicks = false;
        BlinkRate = 5;
    }

    public void ResetView()
    {
        Size = 100;
        ShiftX = ShiftY = 0;
        Background = DarkBackground;
    }

    /// <summary>Parts of the current look; each look remembers its own colours.</summary>
    public PartStyle[] Parts { get { return styles[(int)Look]; } set { styles[(int)Look] = value; } }

    /// <summary>Default colours for the current look; the language and saved colours stay.</summary>
    public void ResetLook() { styles[(int)Look] = Defaults(Look); }

    public static PartStyle[] Defaults(Look look)
    {
        switch (look)
        {
            case Look.Realistic: return Set(
                Fixed(0xF0DC92, 0xDDB55C, 0x55C6BE, 0x2B99A0, 0x10505E),
                Fixed(0xA05A4E, 0x88A2B0, 0x94B0BE, 0x8CAAB8, 0x6F8A9A),
                Fixed(0xBBA08A, 0x93827A, 0x7F8488, 0x6F8E9E, 0x5FA9B8),
                Fixed(0x8C7466, 0x7E8890, 0x7FB4C2));
            case Look.Galaxy: return Set(
                Flow(2, 0xFFF3D2, 0xFF8AD6, 0x9A62FF, 0x3A7BFF, 0x2438B8),
                Plain(0x7C8CFF),
                Fixed(0xE08AE8, 0x8E6CF0, 0x5C7CF0, 0x58C4F0),
                Fixed(0xF0A8F0, 0xA89CFF, 0x8CE0FF));
            default: return Set(
                Flow(3, 0x00E5FF, 0x3A6EFF, 0x9646FF, 0xFF3EAC, 0xFFA43C, 0x5AFFAA),
                Plain(0xD6DCEB),
                Plain(0xE2DCF4),
                Plain(0xE2DCF4));
        }
    }

    static PartStyle[] Set(params PartStyle[] parts) { return parts; }

    // a style keeps both a colour and a gradient, so the user can switch between them
    static PartStyle Plain(int color) { return new PartStyle(false, FlowMode.Together, color, 0x7A5CFF, 0x00B3FF, 0xFF3EAC); }
    static PartStyle Fixed(params int[] colors) { return new PartStyle(true, FlowMode.Still, colors[colors.Length / 2], colors); }
    static PartStyle Flow(int speed, params int[] colors)
    {
        PartStyle p = new PartStyle(true, FlowMode.Together, colors[1], colors);
        p.Speed = speed;
        return p;
    }

    static string FilePath
    {
        get { return Path.Combine(Path.GetDirectoryName(Assembly.GetExecutingAssembly().Location), "settings.ini"); }
    }

    public static bool HasFile { get { return File.Exists(FilePath); } }

    public static Settings Load() { return Load(FilePath); }

    public static Settings Load(string path)
    {
        for (int attempt = 0; ; attempt++)
        {
            try
            {
                // sharing Delete lets the settings window replace the file while it is being read
                using (FileStream f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
                {
                    if (f.Length > MaxFileBytes) return new Settings();
                    using (StreamReader r = new StreamReader(f)) return Parse(r.ReadToEnd());
                }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            // the file is missing for a moment while Save swaps it; no temporary file either means the first start
            if (attempt == 10 || !File.Exists(path + ".tmp") && !File.Exists(path)) return new Settings();
            Thread.Sleep(5);
        }
    }

    public static Settings Parse(string text)
    {
        Dictionary<string, string> map = new Dictionary<string, string>();
        foreach (string line in text.Split('\n'))
        {
            int eq = line.IndexOf('=');
            if (eq > 0) map[line.Substring(0, eq).Trim()] = line.Substring(eq + 1).Trim();
        }

        Settings s = new Settings();
        if (map.ContainsKey("colors") && !map.ContainsKey("iris.colors")) { s.ReadOldFormat(map); return s; }
        string v;
        Look look;
        for (int l = 0; l < LookKeys.Length; l++)
            for (int i = 0; i < PartKeys.Length; i++)
            {
                PartStyle p = s.styles[l][i];
                string k = LookKeys[l] + PartKeys[i] + ".";
                if (map.TryGetValue(k + "gradient", out v)) p.Gradient = v == "1";
                ReadColor(map, k + "solid", ref p.Solid);
                ReadFlow(map, k, p);
            }
        if (map.TryGetValue("look", out v) && Enum.TryParse(v, out look) && Enum.IsDefined(typeof(Look), look)) s.Look = look;
        if (map.TryGetValue("language", out v) && Lang.Exists(v)) s.Language = v;
        ReadSwitch(map, "lively", ref s.Lively);
        ReadSwitch(map, "blink", ref s.Blinking);
        ReadSwitch(map, "sleep", ref s.Sleeping);
        ReadSwitch(map, "pupil", ref s.Pupil);
        ReadSwitch(map, "around", ref s.Around);
        ReadSwitch(map, "click", ref s.Clicks);
        ReadNumber(map, "blink.rate", 1, 10, ref s.BlinkRate);
        ReadNumber(map, "size", MinSize, MaxSize, ref s.Size);
        ReadNumber(map, "x", -100, 100, ref s.ShiftX);
        ReadNumber(map, "y", -100, 100, ref s.ShiftY);
        ReadColor(map, "background", ref s.Background);
        if (map.TryGetValue("my.colors", out v)) s.MyColors = ColorList(v, MaxSaved);
        if (map.TryGetValue("my.gradients", out v))
        {
            string names;
            string[] gradients = v.Split(';'), titles = map.TryGetValue("my.names", out names) ? names.Split(';') : new string[0];
            for (int i = 0; i < gradients.Length && s.MyGradients.Count < MaxSaved; i++)
            {
                List<int> list = ColorList(gradients[i], MaxColors);
                if (list.Count > 1) s.MyGradients.Add(new SavedGradient(i < titles.Length ? titles[i] : "", list));
            }
        }
        return s;
    }

    /// <summary>File of version 1.0: iris colours plus one colour each for the white and the lids.</summary>
    void ReadOldFormat(Dictionary<string, string> map)
    {
        PartStyle iris = Parts[(int)Part.Iris], white = Parts[(int)Part.White];
        PartStyle lids = Parts[(int)Part.Lids], lashes = Parts[(int)Part.Lashes];
        ReadFlow(map, "", iris);
        if (iris.Colors.Count == 1) { iris.Gradient = false; iris.Solid = iris.Colors[0]; }
        ReadColor(map, "white", ref white.Solid);
        ReadColor(map, "lids", ref lids.Solid);
        lashes.Solid = lids.Solid;
        string v;
        if (map.TryGetValue("whiteFlows", out v) && v == "1")
        {
            white.Gradient = iris.Colors.Count > 1;
            white.Colors = new List<int>(iris.Colors);
            white.Mode = iris.Mode;
            white.Speed = iris.Speed;
        }
    }

    static void ReadFlow(Dictionary<string, string> map, string prefix, PartStyle p)
    {
        string v;
        FlowMode m;
        if (map.TryGetValue(prefix + "mode", out v) && Enum.TryParse(v, out m) && Enum.IsDefined(typeof(FlowMode), m)) p.Mode = m;
        ReadNumber(map, prefix + "speed", 1, 10, ref p.Speed);
        if (!map.TryGetValue(prefix + "colors", out v)) return;
        List<int> list = ColorList(v, MaxColors);
        if (list.Count > 0) p.Colors = list;
    }

    static void ReadSwitch(Dictionary<string, string> map, string key, ref bool target)
    {
        string v;
        if (map.TryGetValue(key, out v) && (v == "0" || v == "1")) target = v == "1";
    }

    static void ReadNumber(Dictionary<string, string> map, string key, int min, int max, ref int target)
    {
        string v;
        int n;
        if (map.TryGetValue(key, out v) && int.TryParse(v, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out n))
            target = Math.Max(min, Math.Min(max, n));
    }

    static void ReadColor(Dictionary<string, string> map, string key, ref int target)
    {
        string v;
        int n;
        if (map.TryGetValue(key, out v) && TryColor(v, out n)) target = n;
    }

    static List<int> ColorList(string text, int max)
    {
        List<int> list = new List<int>();
        int n;
        foreach (string part in text.Split(','))
            if (list.Count < max && TryColor(part, out n)) list.Add(n);
        return list;
    }

    static string ColorText(List<int> colors)
    {
        return string.Join(",", colors.ConvertAll(delegate(int c) { return c.ToString("X6"); }));
    }

    public string Format()
    {
        List<string> lines = new List<string>();
        lines.Add("language=" + Language);
        lines.Add("look=" + Look);
        lines.Add("lively=" + (Lively ? 1 : 0));
        lines.Add("blink=" + (Blinking ? 1 : 0));
        lines.Add("blink.rate=" + BlinkRate);
        lines.Add("sleep=" + (Sleeping ? 1 : 0));
        lines.Add("pupil=" + (Pupil ? 1 : 0));
        lines.Add("around=" + (Around ? 1 : 0));
        lines.Add("click=" + (Clicks ? 1 : 0));
        lines.Add("size=" + Size);
        lines.Add("x=" + ShiftX.ToString(CultureInfo.InvariantCulture));
        lines.Add("y=" + ShiftY.ToString(CultureInfo.InvariantCulture));
        lines.Add("background=" + Background.ToString("X6"));
        for (int l = 0; l < LookKeys.Length; l++)
            for (int i = 0; i < PartKeys.Length; i++)
            {
                PartStyle p = styles[l][i];
                string k = LookKeys[l] + PartKeys[i] + ".";
                lines.Add(k + "gradient=" + (p.Gradient ? "1" : "0"));
                lines.Add(k + "solid=" + p.Solid.ToString("X6"));
                lines.Add(k + "mode=" + p.Mode);
                lines.Add(k + "colors=" + ColorText(p.Colors));
                lines.Add(k + "speed=" + p.Speed);
            }
        lines.Add("my.colors=" + ColorText(MyColors));
        lines.Add("my.gradients=" + string.Join(";", MyGradients.ConvertAll(delegate(SavedGradient g) { return ColorText(g.Colors); })));
        lines.Add("my.names=" + string.Join(";", MyGradients.ConvertAll(delegate(SavedGradient g) { return g.Name; })));
        return string.Join("\r\n", lines) + "\r\n";
    }

    /// <summary>Writes a temporary file and swaps it in, so a crash cannot leave a broken file.</summary>
    public void Save()
    {
        string path = FilePath, temp = path + ".tmp";
        File.WriteAllText(temp, Format());
        if (File.Exists(path)) File.Replace(temp, path, null);
        else File.Move(temp, path);
    }

    public static bool TryColor(string text, out int rgb)
    {
        return int.TryParse(text.Trim(), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out rgb)
               && rgb >= 0 && rgb <= 0xFFFFFF;
    }
}
