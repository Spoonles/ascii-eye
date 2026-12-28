using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Reflection;
using System.Windows.Forms;

/// <summary>
/// Settings window. It runs in its own process that ends with the window,
/// so the wallpaper itself stays light.
/// </summary>
sealed class SettingsWindow : Form
{
    public const string Caption = "ASCII Eye";
    const int W = 460, H = 712, Edge = 24, Inner = W - 2 * Edge;

    static readonly int[] SolidColors =
    {
        0xE53935, 0xFF8A1F, 0xFFD93B, 0x34C759, 0x1FD1C1, 0x2F80FF, 0x9646FF, 0xFF3EAC, 0xFFFFFF, 0x8E93A3
    };

    static readonly string[] ReadyNames = { "rainbow", "neon", "ocean", "fire", "forest", "ice" };
    static readonly int[][] ReadyColors =
    {
        new[] { 0x00E5FF, 0x3A6EFF, 0x9646FF, 0xFF3EAC, 0xFFA43C, 0x5AFFAA },
        new[] { 0xFF2BD6, 0x7A2BFF, 0x00F0FF },
        new[] { 0x0A4DFF, 0x00B3FF, 0x00FFD0 },
        new[] { 0xFF2A00, 0xFF8A00, 0xFFE14D },
        new[] { 0x1E9E4A, 0x8EE34D, 0xF2E66B },
        new[] { 0xFFFFFF, 0x9FD8FF, 0x5B8CFF }
    };

    readonly Settings settings = Settings.Load();
    readonly Timer frames = new Timer(), saver = new Timer();
    readonly Stopwatch clock = Stopwatch.StartNew();
    readonly Panel preview = new Panel();

    // recreated by BuildControls when the language changes
    RadioButton[] tabs, kinds, modes;
    Panel solidPage, gradientPage, solidRow, myColorRow, colorRow, myGradientRow;
    Chip current;
    Label hint, footer, speedLabel;
    Slider speed;
    DarkCombo looks, languages;

    int part;                       // the part of the eye being edited
    double last, saved;             // time of the last frame and of the last saving
    Eye eye;
    bool loading;

    public static void Open()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new SettingsWindow());
    }

    static int S(float v) { return Theme.S(v); }

    PartStyle Style { get { return settings.Parts[part]; } }

    SettingsWindow()
    {
        float dpi;
        using (Graphics g = CreateGraphics()) dpi = g.DpiX / 96f;
        // on a small screen with a large scale the window still has to fit
        Theme.SetScale(Math.Min(dpi, Screen.PrimaryScreen.WorkingArea.Height / (H + 45f)));
        Lang.Use(settings.Language);

        Text = Caption;
        Icon = Icon.ExtractAssociatedIcon(Assembly.GetExecutingAssembly().Location);
        AutoScaleMode = AutoScaleMode.None;
        Font = Theme.Text;
        BackColor = Theme.Back;
        ForeColor = Theme.Ink;
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(S(W), S(H));

        preview.SetBounds(0, 0, S(W), S(204));
        preview.Paint += delegate(object o, PaintEventArgs e)
        {
            if (eye == null) return;
            IntPtr hdc = e.Graphics.GetHdc();
            eye.PaintAll(hdc);
            e.Graphics.ReleaseHdc(hdc);
        };
        Controls.Add(preview);

        saver.Tick += delegate { Flush(); };
        frames.Interval = 33;
        frames.Tick += delegate { Animate(); };
        BuildControls();
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Theme.DarkTitleBar(Handle);
    }

    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        Eye.Apply(settings);
        CreateEye();
        frames.Start();
        Activate();
    }

    protected override void OnMove(EventArgs e)
    {
        base.OnMove(e);
        if (eye != null) eye.MoveTo(PreviewArea());
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        frames.Stop();
        if (saver.Enabled) Flush();
        if (eye != null) eye.Dispose();
        eye = null;
        base.OnFormClosing(e);
    }

    // ---------- preview ----------

    void CreateEye()
    {
        if (eye != null) eye.Dispose();
        Native.RECT r = PreviewArea();
        eye = Eye.Create(preview.Handle, r, r, settings.Look == Look.Classic ? Math.Max(5, S(6)) : Math.Max(3, S(3)));
        preview.Invalidate();
    }

    Native.RECT PreviewArea()
    {
        Rectangle b = preview.RectangleToScreen(preview.ClientRectangle);
        Native.RECT r; r.left = b.Left; r.top = b.Top; r.right = b.Right; r.bottom = b.Bottom;
        return r;
    }

    void Animate()
    {
        double now = clock.Elapsed.TotalSeconds;
        float dt = (float)Math.Min(now - last, 0.1);
        last = now;
        if (eye == null || WindowState == FormWindowState.Minimized) return;
        Native.POINT p;
        bool have = Native.GetCursorPos(out p) && !looks.DroppedDown;      // while looks are being tried the eye faces you
        eye.Frame(now, dt, p, have);
    }

    // ---------- state ----------

    /// <summary>Shows the new settings in the preview and saves them a moment later.</summary>
    void Changed()
    {
        Describe();
        if (Eye.Apply(settings)) { if (eye != null) CreateEye(); }
        else if (eye != null) eye.Invalidate();
        if (saver.Enabled) return;
        // a click is saved at once, dragging must not write the file for every pixel
        saver.Interval = clock.Elapsed.TotalSeconds - saved > 0.2 ? 1 : 60;
        saver.Start();
    }

    void Flush()
    {
        saver.Stop();
        saved = clock.Elapsed.TotalSeconds;
        try { settings.Save(); }
        catch (Exception ex)
        {
            if (!(ex is System.IO.IOException || ex is UnauthorizedAccessException)) throw;
            footer.Text = Lang.T("savefail") + ": " + ex.Message;
            return;
        }
        Program.NotifyWallpaper();
    }

    /// <summary>Fills all controls from the settings of the selected part.</summary>
    void Sync()
    {
        loading = true;
        looks.SelectedIndex = (int)settings.Look;
        tabs[part].Checked = true;
        kinds[Style.Gradient ? 1 : 0].Checked = true;
        modes[(int)Style.Mode].Checked = true;
        speed.Value = Style.Speed;
        loading = false;
        FillRows();
        Describe();
    }

    void Describe()
    {
        solidPage.Visible = !Style.Gradient;
        gradientPage.Visible = Style.Gradient;
        hint.Visible = Style.Colors.Count == 1;
        speed.Enabled = Style.Animated;
        speedLabel.ForeColor = Style.Animated ? Theme.Ink : Theme.Dim;
        current.SetColor(Style.Solid);
        foreach (Panel row in new[] { solidRow, myColorRow })
            foreach (Control c in row.Controls)
                if (c is Chip) ((Chip)c).Selected = (int)c.Tag == Style.Solid;
    }

    void FillRows()
    {
        Clear(myColorRow);
        for (int i = 0; i < settings.MyColors.Count; i++)
        {
            int rgb = settings.MyColors[i];
            Chip c = Place(myColorRow, new Chip(rgb, true), i, 8);
            c.Tag = rgb;
            c.Click += delegate { Style.Solid = rgb; Changed(); };
            c.Removed += delegate { settings.MyColors.Remove(rgb); Changed(); Refill(); };
        }
        if (settings.MyColors.Count < Settings.MaxSaved) AddButton(myColorRow, settings.MyColors.Count, "mycolors", AddMyColor);

        Clear(colorRow);
        List<int> colors = Style.Colors;
        for (int i = 0; i < colors.Count; i++)
        {
            int index = i;
            Chip c = Place(colorRow, new Chip(colors[i], colors.Count > 1), i, 8);
            c.Click += delegate { Edit(colors[index], delegate(int v) { colors[index] = v; c.SetColor(v); }); };
            c.Removed += delegate { colors.RemoveAt(index); Changed(); Refill(); };
        }
        if (colors.Count < Settings.MaxColors) AddButton(colorRow, colors.Count, "colors", delegate
        {
            colors.Add(colors[colors.Count - 1]);
            if (!Edit(colors[colors.Count - 1], delegate(int v) { colors[colors.Count - 1] = v; }))
            {
                colors.RemoveAt(colors.Count - 1);
                Changed();
            }
            Refill();
        });

        Clear(myGradientRow);
        for (int i = 0; i < settings.MyGradients.Count; i++)
        {
            List<int> saved = settings.MyGradients[i];
            Chip c = Place(myGradientRow, new Chip(saved, true), i, 8);
            c.Click += delegate { UseGradient(saved); };
            c.Removed += delegate { settings.MyGradients.Remove(saved); Changed(); Refill(); };
        }
        if (settings.MyGradients.Count < Settings.MaxSaved)
            AddButton(myGradientRow, settings.MyGradients.Count, "mygradients", delegate
            {
                settings.MyGradients.Add(new List<int>(colors));
                Changed();
                Refill();
            }).Enabled = colors.Count > 1;

        // painted right away, otherwise the rows stay empty for a moment
        foreach (Panel row in new[] { myColorRow, colorRow, myGradientRow })
            foreach (Control c in row.Controls) c.Update();
    }

    /// <summary>Rebuilds the rows later: a button must not be destroyed inside its own click.</summary>
    void Refill() { BeginInvoke(new MethodInvoker(delegate { FillRows(); Describe(); })); }

    void UseGradient(IEnumerable<int> colors)
    {
        Style.Colors = new List<int>(colors);
        Changed();
        Refill();
    }

    void AddMyColor()
    {
        PartStyle style = Style;
        if (!Edit(style.Solid, delegate(int v) { style.Solid = v; })) return;
        if (!settings.MyColors.Contains(style.Solid)) settings.MyColors.Add(style.Solid);
        Changed();
        Refill();
    }

    /// <summary>Opens the palette; the eye follows it live and gets the old colour back on Cancel.</summary>
    bool Edit(int color, Action<int> set)
    {
        int picked;
        bool ok = PaletteDialog.Pick(this, Theme.Scale, color, delegate(int v) { set(v); Changed(); }, out picked);
        set(picked);
        Changed();
        return ok;
    }

    // ---------- building the window ----------

    void BuildControls()
    {
        SuspendLayout();
        for (int i = Controls.Count - 1; i >= 0; i--) if (Controls[i] != preview) Controls[i].Dispose();

        Label eyeLabel = Title(this, "eye", 218);
        eyeLabel.Width = S(100);
        Theme.Fit(eyeLabel, S(6));
        looks = new DarkCombo();
        looks.Font = new Font(Font.FontFamily, 14.5f * Theme.Scale, GraphicsUnit.Pixel);
        looks.AccessibleName = Lang.T("eye");
        looks.MaxDropDownItems = 14;
        looks.SetBounds(S(130), S(213), S(W - Edge - 130), S(30));
        foreach (Look l in Enum.GetValues(typeof(Look))) looks.Items.Add(Lang.T(l.ToString().ToLowerInvariant()));
        looks.DropDown += delegate { if (saver.Enabled) Flush(); };          // a look that is only being tried must not be saved
        looks.Hovered += delegate(int i) { if (looks.DroppedDown) ShowLook((Look)i); };
        // the list closes before it reports the choice, so both events look at the result a moment later
        looks.DropDownClosed += delegate { BeginInvoke(new MethodInvoker(ChooseLook)); };
        looks.SelectionChangeCommitted += delegate { BeginInvoke(new MethodInvoker(ChooseLook)); };
        Controls.Add(looks);
        tabs = Radios(this, 258, 36, new[] { "iris", "white", "lids", "lashes" }, delegate(int i) { part = i; Sync(); });
        kinds = Radios(this, 308, 32, new[] { "solid", "gradient" }, delegate(int i) { Style.Gradient = i == 1; Changed(); });

        solidPage = Page();
        Title(solidPage, "color", 0);
        solidRow = Row(solidPage, 24, 36);
        for (int i = 0; i < SolidColors.Length; i++)
        {
            int rgb = SolidColors[i];
            Chip c = Place(solidRow, new Chip(rgb, false), i, SolidColors.Length);
            c.Tag = rgb;
            c.Click += delegate { Style.Solid = rgb; Changed(); };
        }
        current = new Chip(0, false);
        current.SetBounds(S(Edge), S(78), S(60), S(36));
        current.Click += delegate { EditSolid(); };
        solidPage.Controls.Add(current);
        Button palette = Theme.MakeButton(Lang.T("palette"));
        palette.SetBounds(S(Edge + 68), S(78), S(Inner - 68), S(36));
        palette.Click += delegate { EditSolid(); };
        solidPage.Controls.Add(palette);
        Explain(Title(solidPage, "mycolors", 134), "tip.saved");
        myColorRow = Row(solidPage, 158, 36);

        gradientPage = Page();
        modes = Radios(gradientPage, 0, 32, new[] { "together", "turn", "still" }, delegate(int i) { Style.Mode = (FlowMode)i; Changed(); }, Inner - 25);
        string[] about = { "together", "turn", "still" };
        AddHint(gradientPage, W - Edge - 17, 8, string.Join("\n", Array.ConvertAll(about, delegate(string k) { return Lang.T(k) + " – " + Lang.T("tip." + k); })));
        Title(gradientPage, "colors", 44).Width = S(110);
        hint = MakeLabel(gradientPage, Lang.T("one"), Edge + 112, 46, Inner - 112);
        Theme.Fit(hint, S(6));
        colorRow = Row(gradientPage, 68, 36);
        Title(gradientPage, "ready", 116);
        Panel ready = Row(gradientPage, 140, 28);
        for (int i = 0; i < ReadyColors.Length; i++)
        {
            int[] colors = ReadyColors[i];
            Chip c = Place(ready, new Chip(new List<int>(colors), false), i, ReadyColors.Length);
            c.Text = c.AccessibleName = Lang.T(ReadyNames[i]);
            c.Font = new Font(Font.FontFamily, 11f * Theme.Scale, FontStyle.Bold, GraphicsUnit.Pixel);
            Theme.Fit(c, S(4));
            c.Click += delegate { UseGradient(colors); };
        }
        Explain(Title(gradientPage, "mygradients", 180), "tip.saved");
        myGradientRow = Row(gradientPage, 204, 28);
        speedLabel = Title(gradientPage, "speed", 250);
        speedLabel.Width = S(150);
        Theme.Fit(speedLabel, S(6));
        Explain(speedLabel, "tip.speed");
        speed = new Slider();
        speed.AccessibleName = Lang.T("speed");
        speed.SetBounds(S(200), S(246), S(W - Edge - 200), S(28));
        speed.ValueChanged += delegate { Style.Speed = speed.Value; Changed(); };
        gradientPage.Controls.Add(speed);

        languages = new DarkCombo();
        languages.Font = new Font(Font.FontFamily, 14.5f * Theme.Scale, GraphicsUnit.Pixel);
        languages.AccessibleName = "Language";
        languages.MaxDropDownItems = 14;
        languages.SetBounds(S(Edge), S(645), S(128), S(30));
        List<KeyValuePair<string, string>> all = Lang.All();
        foreach (KeyValuePair<string, string> l in all)
        {
            languages.Items.Add(l.Value);
            if (l.Key == settings.Language) languages.SelectedIndex = languages.Items.Count - 1;
        }
        languages.SelectionChangeCommitted += delegate
        {
            if (languages.SelectedIndex < 0) return;                 // another program can send the event without a choice
            settings.Language = all[languages.SelectedIndex].Key;
            Lang.Use(settings.Language);
            BeginInvoke(new MethodInvoker(delegate { BuildControls(); Changed(); languages.Focus(); }));
        };
        Controls.Add(languages);
        Command("startup", 156, 132, delegate { Program.OpenStartupApps(); });
        Command("reset", 316, 98, delegate { settings.ResetLook(); Sync(); Changed(); });
        AddHint(this, 291, 650, Lang.T("tip.startup"));
        AddHint(this, 419, 650, Lang.T("tip.reset"));
        Version v = Assembly.GetExecutingAssembly().GetName().Version;
        footer = MakeLabel(this, Caption + " " + v.Major + "." + v.Minor + "  ·  open source, MIT", Edge, 686, Inner);

        if (Lang.T("dir") == "rtl") RightToLeftText(this);
        Sync();
        ResumeLayout();
    }

    /// <summary>Shows a look in the preview only.</summary>
    void ShowLook(Look look)
    {
        settings.Look = look;
        if (Eye.Apply(settings) && eye != null) CreateEye();
    }

    void ChooseLook()
    {
        if (looks.DroppedDown || looks.SelectedIndex < 0) return;
        ShowLook((Look)looks.SelectedIndex);
        Sync();
        Changed();
    }

    void EditSolid()
    {
        PartStyle style = Style;
        Edit(style.Solid, delegate(int v) { style.Solid = v; });
    }

    /// <summary>Row of equal buttons where one is always chosen. Its own panel keeps the groups apart.</summary>
    RadioButton[] Radios(Control parent, int y, int height, string[] keys, Action<int> chosen, int width = Inner)
    {
        Panel row = Row(parent, y, height, width);
        RadioButton[] list = new RadioButton[keys.Length];
        for (int i = 0; i < keys.Length; i++)
        {
            int index = i;
            RadioButton b = new RadioButton();
            b.Appearance = Appearance.Button;
            b.Text = Lang.T(keys[i]);
            b.TextAlign = ContentAlignment.MiddleCenter;
            Theme.Style(b);
            b.FlatAppearance.CheckedBackColor = Theme.Accent;
            Place(row, b, i, keys.Length);
            Theme.Fit(b, S(12));
            // the hover colour would hide the mark of the chosen button while the pointer stays on it
            b.CheckedChanged += delegate
            {
                b.FlatAppearance.MouseOverBackColor = b.Checked ? Theme.AccentHover : Theme.Hover;
                if (!loading && b.Checked) chosen(index);
            };
            b.MouseDown += delegate(object o, MouseEventArgs e) { if (e.Button == MouseButtons.Left) b.Checked = true; };   // at once, not on release
            list[i] = b;
        }
        return list;
    }

    Panel Page()
    {
        Panel p = new Panel();
        p.SetBounds(0, S(354), S(W), S(280));
        Controls.Add(p);
        return p;
    }

    static Panel Row(Control parent, int y, int height, int width = Inner)
    {
        Panel p = new Panel();
        p.SetBounds(S(Edge), S(y), S(width), S(height));
        parent.Controls.Add(p);
        return p;
    }

    /// <summary>Puts a control into one of the equal slots of a row.</summary>
    static T Place<T>(Panel row, T c, int slot, int slots) where T : Control
    {
        int gap = S(4), x = slot * (row.Width + gap) / slots;
        c.SetBounds(x, 0, (slot + 1) * (row.Width + gap) / slots - gap - x, row.Height);
        row.Controls.Add(c);
        return c;
    }

    static void Clear(Panel row)
    {
        while (row.Controls.Count > 0) row.Controls[0].Dispose();
    }

    static Button AddButton(Panel row, int slot, string name, Action click)
    {
        Button b = Theme.MakeButton("+");
        b.AccessibleName = "+ " + Lang.T(name);
        b.Font = new Font(Theme.Text.FontFamily, 17f * Theme.Scale, GraphicsUnit.Pixel);
        b.Click += delegate { click(); };
        return Place(row, b, slot, 8);
    }

    static Label Title(Control parent, string key, int y)
    {
        Label l = MakeLabel(parent, Lang.T(key), Edge, y, Inner);
        l.ForeColor = Theme.Ink;
        l.Font = Theme.Strong;
        return l;
    }

    /// <summary>Puts a question mark with an explanation right after the text of a label.</summary>
    static void Explain(Label l, string key)
    {
        l.Width = Math.Min(l.Width, TextRenderer.MeasureText(l.Text, l.Font).Width + S(2));
        AddHint(l.Parent, 0, 0, Lang.T(key)).Location = new Point(l.Right + S(3), l.Top);
    }

    static Hint AddHint(Control parent, int x, int y, string text)
    {
        Hint h = new Hint(text, Lang.T("dir") == "rtl");
        h.Location = new Point(S(x), S(y));
        parent.Controls.Add(h);
        return h;
    }

    static Label MakeLabel(Control parent, string text, int x, int y, int w)
    {
        Label l = new Label();
        l.Text = text;
        l.ForeColor = Theme.Dim;
        l.UseMnemonic = false;
        l.SetBounds(S(x), S(y), S(w), S(22));
        parent.Controls.Add(l);
        return l;
    }

    void Command(string key, int x, int w, EventHandler click)
    {
        Button b = Theme.MakeButton(Lang.T(key));
        b.SetBounds(S(x), S(642), S(w), S(32));
        b.Click += click;
        Controls.Add(b);
        Theme.Fit(b, S(18));             // after adding: only then the button has the font of the window
    }

    /// <summary>Arabic, Hebrew and Persian: right-to-left text in the same layout.</summary>
    static void RightToLeftText(Control parent)
    {
        foreach (Control c in parent.Controls)
        {
            Label l = c as Label;
            if (l != null) l.TextAlign = ContentAlignment.TopRight;      // mirrored, so it stays on the left
            if (l != null || c is ButtonBase) c.RightToLeft = RightToLeft.Yes;
            RightToLeftText(c);
        }
    }
}
