using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

/// <summary>Colours, fonts and controls shared by the app's windows.</summary>
static class Theme
{
    public static readonly Color Back = Color.FromArgb(17, 16, 23), Card = Color.FromArgb(33, 31, 43),
        Line = Color.FromArgb(62, 59, 78), Ink = Color.FromArgb(236, 233, 245), Dim = Color.FromArgb(160, 155, 178),
        Accent = Color.FromArgb(92, 74, 190), AccentHover = Color.FromArgb(108, 90, 210), Hover = Color.FromArgb(48, 45, 62);

    public static float Scale = 1f;
    public static Font Text, Strong;

    public static void SetScale(float scale)
    {
        Scale = scale;
        Text = new Font("Segoe UI", 12.7f * scale, GraphicsUnit.Pixel);
        Strong = new Font("Segoe UI Semibold", 13.3f * scale, GraphicsUnit.Pixel);
    }

    public static int S(float v) { return (int)Math.Round(v * Scale); }

    public static Button MakeButton(string text)
    {
        Button b = new Button();
        b.Text = text;
        Style(b);
        return b;
    }

    public static void Style(ButtonBase b)
    {
        b.FlatStyle = FlatStyle.Flat;
        b.BackColor = Card;
        b.ForeColor = Ink;
        b.UseMnemonic = false;
        b.FlatAppearance.BorderColor = Line;
        b.FlatAppearance.MouseOverBackColor = Hover;
        b.FlatAppearance.MouseDownBackColor = Accent;
        b.Cursor = Cursors.Hand;
    }

    /// <summary>Makes the font smaller until the text fits: translations differ a lot in length.</summary>
    public static void Fit(Control c, int margin)
    {
        for (float size = c.Font.Size; size > 8f * Scale; size -= 0.5f)
        {
            if (TextRenderer.MeasureText(c.Text, c.Font, Size.Empty, TextFormatFlags.NoPadding).Width <= c.Width - margin) return;
            c.Font = new Font(c.Font.FontFamily, size - 0.5f, c.Font.Style, GraphicsUnit.Pixel);
        }
    }

    public static void DarkTitleBar(IntPtr window)
    {
        int dark = 1;
        Native.DwmSetWindowAttribute(window, 20, ref dark, 4);
    }
}

/// <summary>Button filled with a colour or a gradient; may have a cross that removes it (or the Delete key).</summary>
sealed class Chip : Button
{
    public event Action Removed, Renamed;
    readonly List<int> colors;
    readonly bool removable;
    bool hover, selected;

    public Chip(List<int> fill, bool canRemove)
    {
        colors = fill;
        removable = canRemove;
        Theme.Style(this);
        AccessibleName = string.Join(", ", colors.ConvertAll(delegate(int c) { return "#" + c.ToString("X6"); }));
    }

    public Chip(int rgb, bool canRemove) : this(new List<int> { rgb }, canRemove) { }

    public bool Selected { get { return selected; } set { selected = value; Invalidate(); } }

    public void SetColor(int rgb)
    {
        colors.Clear();
        colors.Add(rgb);
        Invalidate();
    }

    Rectangle Cross { get { int s = Theme.S(15); return new Rectangle(Width - s - 1, 1, s, s); } }

    protected override void OnMouseEnter(EventArgs e) { hover = true; base.OnMouseEnter(e); }
    protected override void OnMouseLeave(EventArgs e) { hover = false; base.OnMouseLeave(e); }

    protected override void OnClick(EventArgs e)
    {
        MouseEventArgs m = e as MouseEventArgs;
        if (removable && m != null && Cross.Contains(m.Location)) Remove();
        else base.OnClick(e);
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (removable && e.KeyCode == Keys.Delete) Remove();
        else if (e.KeyCode == Keys.F2 && Renamed != null) Renamed();
        else base.OnKeyDown(e);
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        base.OnMouseUp(e);
        if (e.Button == MouseButtons.Right && Renamed != null && ClientRectangle.Contains(e.Location)) Renamed();
    }

    void Remove() { if (Removed != null) Removed(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        Rectangle all = ClientRectangle;
        float light = Text.Length > 0 ? 0.62f : 1f;                      // darker under a white caption
        if (colors.Count == 1)
        {
            using (Brush b = new SolidBrush(ColorPicker.Opaque(Eye.Mix(0, colors[0], light)))) g.FillRectangle(b, all);
        }
        else
        {
            ColorBlend blend = new ColorBlend(colors.Count);
            for (int i = 0; i < colors.Count; i++)
            {
                blend.Colors[i] = ColorPicker.Opaque(Eye.Mix(0, colors[i], light));
                blend.Positions[i] = i / (float)(colors.Count - 1);
            }
            using (LinearGradientBrush b = new LinearGradientBrush(Rectangle.Inflate(all, 1, 1), Color.Black, Color.White, 0f))
            {
                b.InterpolationColors = blend;
                g.FillRectangle(b, all);
            }
        }

        bool strong = hover || Focused || selected;
        if (selected) using (Pen p = new Pen(Theme.Back, 7)) g.DrawRectangle(p, 0, 0, Width - 1, Height - 1);
        using (Pen p = new Pen(strong ? Theme.Ink : Theme.Line, strong ? 3 : 1)) g.DrawRectangle(p, 0, 0, Width - 1, Height - 1);

        if (Text.Length > 0)
        {
            const TextFormatFlags F = TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter |
                                      TextFormatFlags.NoPadding | TextFormatFlags.NoPrefix | TextFormatFlags.EndEllipsis | TextFormatFlags.SingleLine;
            if (removable) all = Rectangle.FromLTRB(Theme.S(4), 0, Cross.Left - 1, Height);      // beside the cross
            all.Offset(1, 1);
            TextRenderer.DrawText(g, Text, Font, all, Color.Black, F);
            all.Offset(-1, -1);
            TextRenderer.DrawText(g, Text, Font, all, Color.White, F);
        }

        if (!removable) return;
        Rectangle c = Cross;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using (Brush b = new SolidBrush(Color.FromArgb(170, 0, 0, 0))) g.FillRectangle(b, c);
        int q = c.Width / 3;
        using (Pen p = new Pen(Color.White, 1.4f * Theme.Scale))
        {
            g.DrawLine(p, c.Left + q, c.Top + q, c.Right - q, c.Bottom - q);
            g.DrawLine(p, c.Right - q, c.Top + q, c.Left + q, c.Bottom - q);
        }
    }
}

/// <summary>A question mark in a circle: explains a setting when the pointer or the Tab key gets to it.</summary>
sealed class Hint : Control
{
    const TextFormatFlags Wrap = TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix;
    readonly ToolTip tip = new ToolTip();
    readonly string text;
    readonly TextFormatFlags flags;
    bool open;

    public Hint(string explanation, bool rightToLeft)
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.Selectable, true);
        text = explanation;
        flags = rightToLeft ? Wrap | TextFormatFlags.RightToLeft | TextFormatFlags.Right : Wrap;
        Size = new Size(Theme.S(17), Theme.S(17));
        Cursor = Cursors.Help;
        AccessibleRole = AccessibleRole.StaticText;
        AccessibleName = explanation;
        tip.OwnerDraw = true;
        tip.ShowAlways = true;
        tip.UseAnimation = tip.UseFading = false;
        tip.Popup += delegate(object o, PopupEventArgs e) { e.ToolTipSize = Bubble(); };
        tip.Draw += delegate(object o, DrawToolTipEventArgs e)
        {
            using (Brush b = new SolidBrush(Theme.Card)) e.Graphics.FillRectangle(b, e.Bounds);
            using (Pen p = new Pen(Theme.Accent)) e.Graphics.DrawRectangle(p, 0, 0, e.Bounds.Width - 1, e.Bounds.Height - 1);
            TextRenderer.DrawText(e.Graphics, text, Theme.Text, Rectangle.Inflate(e.Bounds, -Theme.S(10), -Theme.S(8)), Theme.Ink, flags);
        };
    }

    Size Bubble()
    {
        Size s = TextRenderer.MeasureText(text, Theme.Text, new Size(Theme.S(290), 0), flags);
        return new Size(s.Width + Theme.S(20), s.Height + Theme.S(16));
    }

    /// <summary>The bubble stays inside the window and never covers the mark, otherwise it would flicker.</summary>
    void Open(bool show)
    {
        if (open == show) return;
        open = show;
        Invalidate();
        if (!show) { tip.Hide(this); return; }
        Form form = FindForm();
        Size s = Bubble();
        Point at = form.PointToClient(PointToScreen(Point.Empty));
        int margin = Theme.S(8), x = Math.Max(margin, Math.Min(form.ClientSize.Width - s.Width - margin, at.X + Width / 2 - s.Width / 2));
        tip.Show(text, this, x - at.X, at.Y > form.ClientSize.Height / 2 ? -s.Height - Theme.S(6) : Height + Theme.S(6));
    }

    protected override void OnMouseEnter(EventArgs e) { Open(true); base.OnMouseEnter(e); }
    protected override void OnMouseLeave(EventArgs e) { Open(false); base.OnMouseLeave(e); }
    protected override void OnGotFocus(EventArgs e) { Open(true); base.OnGotFocus(e); }
    protected override void OnLostFocus(EventArgs e) { Open(false); base.OnLostFocus(e); }
    protected override void OnVisibleChanged(EventArgs e) { if (!Visible) Open(false); base.OnVisibleChanged(e); }

    protected override void Dispose(bool disposing)
    {
        if (disposing) tip.Dispose();
        base.Dispose(disposing);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        RectangleF circle = new RectangleF(0.5f, 0.5f, Width - 2f, Height - 2f);
        using (Brush b = new SolidBrush(open ? Theme.Accent : Theme.Card)) g.FillEllipse(b, circle);
        using (Pen p = new Pen(open ? Theme.Ink : Theme.Dim)) g.DrawEllipse(p, circle);
        using (Font f = new Font(Theme.Strong.FontFamily, 11.5f * Theme.Scale, GraphicsUnit.Pixel))
        using (Brush b = new SolidBrush(open ? Theme.Ink : Theme.Dim))
        using (StringFormat centre = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
            g.DrawString("?", f, b, new RectangleF(0.5f, 0.5f, Width - 1f, Height - 1f), centre);
    }
}

/// <summary>Switch with a text, on or off.</summary>
sealed class Toggle : CheckBox
{
    public Toggle(string text)
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer, true);
        Text = text;
        AutoSize = false;
        UseMnemonic = false;
        Cursor = Cursors.Hand;
    }

    /// <summary>Where the text begins: after the switch.</summary>
    public static int TextLeft { get { return Theme.S(44); } }

    protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); Invalidate(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        g.Clear(Theme.Back);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        int h = Theme.S(18), w = Theme.S(34), y = (Height - h) / 2;
        Color fill = !Checked ? Theme.Card : Enabled ? Theme.Accent : Theme.Line;
        using (GraphicsPath p = new GraphicsPath())
        {
            p.AddArc(1, y, h, h, 90, 180);
            p.AddArc(w - h, y, h, h, 270, 180);
            p.CloseFigure();
            using (Brush b = new SolidBrush(fill)) g.FillPath(b, p);
            using (Pen q = new Pen(Focused ? Theme.Ink : Checked ? fill : Theme.Dim, Focused ? 2 : 1)) g.DrawPath(q, p);
        }
        int r = Theme.S(12), at = Checked ? w - r - Theme.S(3) : Theme.S(4);
        using (Brush b = new SolidBrush(Checked && Enabled ? Theme.Ink : Theme.Dim)) g.FillEllipse(b, at, y + (h - r) / 2f, r, r);
        TextRenderer.DrawText(g, Text, Font, new Rectangle(TextLeft, 0, Width - TextLeft, Height), Enabled ? Theme.Ink : Theme.Dim,
            TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding | (RightToLeft == RightToLeft.Yes ? TextFormatFlags.RightToLeft : 0));
    }
}

/// <summary>Slider, 1..10 by default; works with the arrow keys too.</summary>
sealed class Slider : Control
{
    public event EventHandler ValueChanged;
    readonly int min, max, step;
    int value;

    public Slider() : this(1, 10, 1) { }

    public Slider(int from, int to, int by)
    {
        min = from; max = to; step = by;
        value = min;
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.Selectable | ControlStyles.ResizeRedraw, true);
        TabStop = true;
        Cursor = Cursors.Hand;
    }

    public int Value { get { return value; } set { this.value = Math.Max(min, Math.Min(max, value)); Invalidate(); } }

    void Set(int v)
    {
        int old = value;
        Value = v;
        if (value != old && ValueChanged != null) ValueChanged(this, EventArgs.Empty);
    }

    void Track(MouseEventArgs e)
    {
        int r = Height / 3;
        Set(min + step * (int)Math.Round((e.X - r) * (double)(max - min) / (Width - 2 * r) / step));
    }

    protected override void OnMouseDown(MouseEventArgs e) { Focus(); Track(e); }
    protected override void OnMouseMove(MouseEventArgs e) { if (e.Button == MouseButtons.Left) Track(e); }
    protected override void OnGotFocus(EventArgs e) { Invalidate(); base.OnGotFocus(e); }
    protected override void OnLostFocus(EventArgs e) { Invalidate(); base.OnLostFocus(e); }
    protected override void OnEnabledChanged(EventArgs e) { Invalidate(); base.OnEnabledChanged(e); }

    protected override bool IsInputKey(Keys k)
    {
        return k == Keys.Left || k == Keys.Right || k == Keys.Up || k == Keys.Down || base.IsInputKey(k);
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (e.KeyCode == Keys.Left || e.KeyCode == Keys.Down) Set(value - step);
        if (e.KeyCode == Keys.Right || e.KeyCode == Keys.Up) Set(value + step);
        base.OnKeyDown(e);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        int r = Height / 3, y = Height / 2, x = r + (value - min) * (Width - 2 * r) / (max - min);
        Color on = Enabled ? Color.FromArgb(132, 110, 245) : Theme.Line;
        using (Pen p = new Pen(Theme.Line, Height / 7f)) g.DrawLine(p, r, y, Width - r, y);
        using (Pen p = new Pen(on, Height / 7f)) g.DrawLine(p, r, y, x, y);
        using (Brush b = new SolidBrush(Enabled ? Theme.Ink : Theme.Dim)) g.FillEllipse(b, x - r + 1, y - r + 1, 2 * r - 2, 2 * r - 2);
        if (Focused) using (Pen p = new Pen(on, 2)) g.DrawEllipse(p, x - r + 1, y - r + 1, 2 * r - 2, 2 * r - 2);
    }
}

/// <summary>Drop-down list in the dark style: the standard one keeps a white frame and arrow button.</summary>
sealed class DarkCombo : ComboBox
{
    /// <summary>The pointer or the arrow keys have moved to another line of the open list.</summary>
    public event Action<int> Hovered;
    int hovered = -1;

    public DarkCombo()
    {
        DropDownStyle = ComboBoxStyle.DropDownList;
        FlatStyle = FlatStyle.Flat;
        DrawMode = DrawMode.OwnerDrawFixed;
        BackColor = Theme.Card;
        ForeColor = Theme.Ink;
        Cursor = Cursors.Hand;
    }

    protected override void OnDropDown(EventArgs e) { hovered = SelectedIndex; base.OnDropDown(e); }

    protected override void OnDrawItem(DrawItemEventArgs e)
    {
        if (e.Index < 0) return;
        bool closed = (e.State & DrawItemState.ComboBoxEdit) != 0, hot = (e.State & DrawItemState.Selected) != 0;
        using (Brush b = new SolidBrush(hot && !closed ? Theme.Accent : Theme.Card)) e.Graphics.FillRectangle(b, e.Bounds);
        TextRenderer.DrawText(e.Graphics, (string)Items[e.Index], Font, e.Bounds, Theme.Ink,
            TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix | TextFormatFlags.EndEllipsis);
        if (!hot || closed || !DroppedDown || e.Index == hovered) return;
        hovered = e.Index;
        if (Hovered != null) BeginInvoke(Hovered, e.Index);        // not while the list is being painted
    }

    protected override void WndProc(ref Message m)
    {
        base.WndProc(ref m);
        if (m.Msg != Native.WM_PAINT) return;
        using (Graphics g = Graphics.FromHwnd(Handle))
        {
            int w = SystemInformation.VerticalScrollBarWidth + 2, a = Theme.S(4), x = Width - w / 2 - a / 2, y = Height / 2;
            using (Brush b = new SolidBrush(Theme.Card)) g.FillRectangle(b, Width - w, 0, w, Height);
            using (Pen p = new Pen(Theme.Card, 5)) g.DrawRectangle(p, 0, 0, Width - 1, Height - 1);
            using (Pen p = new Pen(Focused ? Theme.Ink : Theme.Line)) g.DrawRectangle(p, 0, 0, Width - 1, Height - 1);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (Pen p = new Pen(Theme.Ink, 1.6f * Theme.Scale))
                g.DrawLines(p, new[] { new Point(x - a, y - a / 2), new Point(x, y + a / 2), new Point(x + a, y - a / 2) });
        }
    }
}
