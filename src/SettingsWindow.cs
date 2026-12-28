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
    const int W = 460, H = 746, Edge = 24, Inner = W - 2 * Edge;

    static readonly int[] SolidColors =
    {
        0xE53935, 0xFF8A1F, 0xFFD93B, 0x34C759, 0x1FD1C1, 0x2F80FF, 0x9646FF, 0xFF3EAC, 0xFFFFFF, 0x8E93A3
    };

    static readonly int[] Backgrounds =
    {
        Settings.DarkBackground, 0x000000, 0x0B1533, 0x1B0E33, 0x0C2A2A, 0x10261A, 0x331014, 0x33240E, 0x2B2B33, 0x5A5568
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
    Panel[] pages;                  // colours, liveliness, place and background, style code
    RadioButton[] pageTabs, tabs, kinds, modes;
    Panel solidPage, gradientPage, solidRow, myColorRow, colorRow, myGradientRow;
    Panel backRow;
    Chip current, currentBack;
    Label hint, footer, speedLabel, oftenLabel, sizeLabel, codeError;
    Slider speed, often, size, shiftX, shiftY;
    Toggle lively, blink, sleep, pupil, around, click;
    TextBox code;
    Button undo;
    DarkCombo looks, languages;

    int page, part;                 // the open page and the part of the eye being edited
    string before;                  // style code to go back to after pasting another one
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
            if (eye == null || eye.Stale) return;       // a stale eye is about to paint itself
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
        Eye old = eye;
        Native.RECT r = PreviewArea();
        eye = Eye.Create(preview.Handle, r, r, settings.Look == Look.Classic ? Math.Max(5, S(6)) : Math.Max(3, S(3)));
        if (old != null)
        {
            if (eye != null) eye.Continue(old);
            old.Dispose();
        }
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
        eye.Frame(now, dt, p, have, Eye.Clicks && Native.MousePressed());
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
        lively.Checked = settings.Lively;
        blink.Checked = settings.Blinking;
        sleep.Checked = settings.Sleeping;
        pupil.Checked = settings.Pupil;
        around.Checked = settings.Around;
        click.Checked = settings.Clicks;
        often.Value = settings.BlinkRate;
        size.Value = settings.Size;
        shiftX.Value = settings.ShiftX;
        shiftY.Value = settings.ShiftY;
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
        currentBack.SetColor(settings.Background);
        foreach (Chip c in backRow.Controls) c.Selected = (int)c.Tag == settings.Background;
        foreach (Toggle t in new[] { blink, sleep, pupil, around, click }) t.Enabled = settings.Lively;
        often.Enabled = settings.Lively && settings.Blinking;
        oftenLabel.ForeColor = often.Enabled ? Theme.Ink : Theme.Dim;
        sizeLabel.Text = Lang.T("size") + "  " + settings.Size + "%";
        code.Text = StyleCode.Make(settings);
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
            SavedGradient saved = settings.MyGradients[i];
            Chip c = Slot(new Chip(saved.Colors, true), i);
            c.Font = ChipFont();
            c.Text = saved.Name;
            if (saved.Name.Length > 0) c.AccessibleName = saved.Name;
            c.Click += delegate { UseGradient(saved.Colors); };
            c.Renamed += delegate
            {
                string name;
                if (!NameDialog.Ask(this, saved.Name, saved.Colors, out name)) return;
                saved.Name = name;
                Changed();
                Refill();
            };
            c.Removed += delegate { settings.MyGradients.Remove(saved); Changed(); Refill(); };
        }
        if (settings.MyGradients.Count < Settings.MaxSaved)
            Slot(AddButton(myGradientRow, 0, "mygradients", delegate
            {
                string name;
                List<int> copy = new List<int>(colors);
                if (!NameDialog.Ask(this, "", copy, out name)) return;
                settings.MyGradients.Add(new SavedGradient(name, copy));
                Changed();
                Refill();
            }), settings.MyGradients.Count).Enabled = colors.Count > 1;

        // painted right away, otherwise the rows stay empty for a moment
        foreach (Panel row in new[] { myColorRow, colorRow, myGradientRow })
            foreach (Control c in row.Controls) c.Update();
    }

    /// <summary>Saved gradients stand in two lines of four: there has to be room for the names.</summary>
    T Slot<T>(T c, int index) where T : Control
    {
        int gap = S(4), height = (myGradientRow.Height - gap) / 2;
        Place(myGradientRow, c, index % 4, 4);
        c.SetBounds(c.Left, index / 4 * (height + gap), c.Width, height);
        return c;
    }

    static Font ChipFont() { return new Font(Theme.Text.FontFamily, 11f * Theme.Scale, FontStyle.Bold, GraphicsUnit.Pixel); }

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
        pageTabs = Radios(this, 252, 32, new[] { "colors", "lively", "view", "code" }, ShowPage);
        pages = new Panel[4];
        for (int i = 0; i < pages.Length; i++)
        {
            pages[i] = new Panel();
            pages[i].SetBounds(0, S(294), S(W), S(376));
            Controls.Add(pages[i]);
        }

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
        tabs = Radios(pages[0], 0, 34, new[] { "iris", "white", "lids", "lashes" }, delegate(int i) { part = i; Sync(); });
        kinds = Radios(pages[0], 42, 32, new[] { "solid", "gradient" }, delegate(int i) { Style.Gradient = i == 1; Changed(); });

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
        current = PaletteRow(solidPage, 78, EditSolid);
        Explain(Title(solidPage, "mycolors", 134), "tip.saved");
        myColorRow = Row(solidPage, 158, 36);

        gradientPage = Page();
        modes = Radios(gradientPage, 0, 32, new[] { "together", "turn", "still" }, delegate(int i) { Style.Mode = (FlowMode)i; Changed(); }, Inner - 25);
        string[] about = { "together", "turn", "still" };
        AddHint(gradientPage, W - Edge - 17, 8, string.Join("\n", Array.ConvertAll(about, delegate(string k) { return Lang.T(k) + " – " + Lang.T("tip." + k); })));
        Title(gradientPage, "colors", 40).Width = S(110);
        hint = MakeLabel(gradientPage, Lang.T("one"), Edge + 112, 42, Inner - 112);
        Theme.Fit(hint, S(6));
        colorRow = Row(gradientPage, 62, 34);
        Title(gradientPage, "ready", 104);
        Panel ready = Row(gradientPage, 126, 28);
        for (int i = 0; i < ReadyColors.Length; i++)
        {
            int[] colors = ReadyColors[i];
            Chip c = Place(ready, new Chip(new List<int>(colors), false), i, ReadyColors.Length);
            c.Text = c.AccessibleName = Lang.T(ReadyNames[i]);
            c.Font = ChipFont();
            Theme.Fit(c, S(4));
            c.Click += delegate { UseGradient(colors); };
        }
        Explain(Title(gradientPage, "mygradients", 162), "tip.gradients");
        myGradientRow = Row(gradientPage, 184, 60);
        speedLabel = Title(gradientPage, "speed", 258);
        speedLabel.Width = S(150);
        Theme.Fit(speedLabel, S(6));
        Explain(speedLabel, "tip.speed");
        speed = new Slider();
        speed.AccessibleName = Lang.T("speed");
        speed.SetBounds(S(200), S(254), S(W - Edge - 200), S(28));
        speed.ValueChanged += delegate { Style.Speed = speed.Value; Changed(); };
        gradientPage.Controls.Add(speed);

        BuildLife(pages[1]);
        BuildView(pages[2]);
        BuildCode(pages[3]);

        languages = new DarkCombo();
        languages.Font = new Font(Font.FontFamily, 14.5f * Theme.Scale, GraphicsUnit.Pixel);
        languages.AccessibleName = "Language";
        languages.MaxDropDownItems = 14;
        languages.SetBounds(S(Edge), S(679), S(128), S(30));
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
        Command("reset", 316, 98, delegate { ResetPage(); });
        AddHint(this, 291, 684, Lang.T("tip.startup"));
        AddHint(this, 419, 684, Lang.T("tip.reset"));
        Version v = Assembly.GetExecutingAssembly().GetName().Version;
        footer = MakeLabel(this, Caption + " " + v.Major + "." + v.Minor + "  ·  open source, MIT", Edge, 720, Inner);

        if (Lang.T("dir") == "rtl") RightToLeftText(this);
        loading = true;
        pageTabs[page].Checked = true;
        loading = false;
        ShowPage(page);
        Sync();
        ResumeLayout();
    }

    void ShowPage(int index)
    {
        page = index;
        for (int i = 0; i < pages.Length; i++) pages[i].Visible = i == index;
    }

    void ResetPage()
    {
        if (page == 1) settings.ResetLife();
        else if (page == 2) settings.ResetView();
        else settings.ResetLook();
        Sync();
        Changed();
    }

    void BuildLife(Panel p)
    {
        lively = Switch(p, "lively", 0, 0, delegate(bool on) { settings.Lively = on; });
        lively.Font = Theme.Strong;
        blink = Switch(p, "blink", 24, 42, delegate(bool on) { settings.Blinking = on; });
        oftenLabel = Title(p, "often", 84);
        oftenLabel.SetBounds(S(Edge + 24) + Toggle.TextLeft, S(84), S(130), S(22));
        oftenLabel.Font = Theme.Text;
        Theme.Fit(oftenLabel, S(6));
        often = Bar(p, "often", 1, 10, 1, 230, 80, delegate(int v) { settings.BlinkRate = v; });
        sleep = Switch(p, "sleep", 24, 118, delegate(bool on) { settings.Sleeping = on; });
        pupil = Switch(p, "pupil", 24, 156, delegate(bool on) { settings.Pupil = on; });
        around = Switch(p, "around", 24, 194, delegate(bool on) { settings.Around = on; });
        click = Switch(p, "click", 24, 232, delegate(bool on) { settings.Clicks = on; });
    }

    void BuildView(Panel p)
    {
        sizeLabel = Title(p, "size", 4);
        sizeLabel.Width = S(170);
        size = Bar(p, "size", Settings.MinSize, Settings.MaxSize, 5, 200, 0, delegate(int v) { settings.Size = v; });
        string[] names = { "horizontal", "vertical" };
        for (int i = 0; i < names.Length; i++)
        {
            Label l = Title(p, names[i], 46 + 42 * i);
            l.Width = S(170);
            Theme.Fit(l, S(6));
        }
        shiftX = Bar(p, "horizontal", -100, 100, 5, 200, 42, delegate(int v) { settings.ShiftX = v; });
        shiftY = Bar(p, "vertical", -100, 100, 5, 200, 84, delegate(int v) { settings.ShiftY = v; });

        Title(p, "background", 136);
        backRow = Row(p, 160, 36);
        for (int i = 0; i < Backgrounds.Length; i++)
        {
            int rgb = Backgrounds[i];
            Chip c = Place(backRow, new Chip(rgb, false), i, Backgrounds.Length);
            c.Tag = rgb;
            c.Click += delegate { settings.Background = rgb; Changed(); };
        }
        currentBack = PaletteRow(p, 206, delegate { Edit(settings.Background, delegate(int v) { settings.Background = v; }); });
    }

    void BuildCode(Panel p)
    {
        Explain(Title(p, "code", 0), "tip.code");
        code = new TextBox();
        code.Multiline = code.ReadOnly = true;
        code.WordWrap = true;
        code.BorderStyle = BorderStyle.FixedSingle;
        code.BackColor = Theme.Card;
        code.ForeColor = Theme.Ink;
        code.Font = new Font("Consolas", 14f * Theme.Scale, GraphicsUnit.Pixel);
        code.AccessibleName = Lang.T("code");
        code.SetBounds(S(Edge), S(28), S(Inner), S(118));
        code.GotFocus += delegate { BeginInvoke(new MethodInvoker(code.SelectAll)); };
        p.Controls.Add(code);

        Panel row = Row(p, 156, 38);
        Button copy = Theme.MakeButton(Lang.T("copy")), paste = Theme.MakeButton(Lang.T("paste"));
        undo = Theme.MakeButton(Lang.T("undo"));
        Button[] all = { copy, paste, undo };
        for (int i = 0; i < all.Length; i++) { Place(row, all[i], i, all.Length); Theme.Fit(all[i], S(14)); }
        undo.Visible = before != null;
        codeError = MakeLabel(p, "", Edge, 204, Inner);
        codeError.Height = S(60);
        copy.Click += delegate
        {
            string text = StyleCode.Make(settings);
            codeError.Text = "";
            if (UseClipboard(delegate { Clipboard.SetDataObject(text, true, 5, 50); })) Done(copy);
        };
        paste.Click += delegate
        {
            string text = null, old = StyleCode.Make(settings);
            if (!UseClipboard(delegate { text = Clipboard.GetText(); })) return;
            bool ok = StyleCode.Apply(settings, text);
            codeError.Text = ok ? "" : Lang.T("badcode");
            if (!ok) return;
            before = old;
            undo.Visible = true;
            Sync();
            Changed();
            Done(paste);
        };
        undo.Click += delegate
        {
            StyleCode.Apply(settings, before);
            before = null;
            undo.Visible = false;
            Sync();
            Changed();
        };
    }

    /// <summary>Another program may hold the clipboard at this moment.</summary>
    bool UseClipboard(Action work)
    {
        try { work(); return true; }
        catch (System.Runtime.InteropServices.ExternalException ex) { codeError.Text = ex.Message; return false; }
    }

    /// <summary>Shows a check mark on the button for a moment.</summary>
    static void Done(Button b)
    {
        string text = b.Text;
        if (text == "\u2713") return;
        b.Text = "\u2713";
        Timer t = new Timer();
        t.Interval = 1200;
        t.Tick += delegate { t.Dispose(); if (!b.IsDisposed) b.Text = text; };
        t.Start();
    }

    /// <summary>A switch with its explanation.</summary>
    Toggle Switch(Panel p, string key, int indent, int y, Action<bool> set)
    {
        Toggle t = new Toggle(Lang.T(key));
        t.SetBounds(S(Edge + indent), S(y), S(Inner - indent - 28), S(28));
        t.CheckedChanged += delegate { if (loading) return; set(t.Checked); Changed(); };
        p.Controls.Add(t);
        Theme.Fit(t, Toggle.TextLeft);
        AddHint(p, W - Edge - 17, y + 5, Lang.T("tip." + key));
        return t;
    }

    Slider Bar(Panel p, string key, int min, int max, int step, int x, int y, Action<int> set)
    {
        Slider s = new Slider(min, max, step);
        s.AccessibleName = Lang.T(key);
        s.SetBounds(S(x), S(y), S(W - Edge - x), S(28));
        s.ValueChanged += delegate { set(s.Value); Changed(); };
        p.Controls.Add(s);
        return s;
    }

    /// <summary>The chosen colour and the button that opens the palette.</summary>
    static Chip PaletteRow(Panel p, int y, Action open)
    {
        Chip chip = new Chip(0, false);
        chip.SetBounds(S(Edge), S(y), S(60), S(36));
        chip.Click += delegate { open(); };
        p.Controls.Add(chip);
        Button palette = Theme.MakeButton(Lang.T("palette"));
        palette.SetBounds(S(Edge + 68), S(y), S(Inner - 68), S(36));
        palette.Click += delegate { open(); };
        p.Controls.Add(palette);
        return chip;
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
        p.SetBounds(0, S(86), S(W), S(290));
        pages[0].Controls.Add(p);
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
        b.SetBounds(S(x), S(676), S(w), S(32));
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
