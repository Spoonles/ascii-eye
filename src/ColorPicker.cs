using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

/// <summary>
/// Saturation/brightness field with a hue strip below it.
/// Keyboard: arrows move the point in the field, PageUp/PageDown change the hue.
/// </summary>
sealed class ColorPicker : Control
{
    public event Action<int> Picked;

    enum Drag { None, Field, Strip }
    Drag drag;
    float hue, sat, val;            // 0..360, 0..1, 0..1

    public ColorPicker()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.Selectable | ControlStyles.ResizeRedraw, true);
        TabStop = true;
        Cursor = Cursors.Cross;
    }

    public int Rgb
    {
        get { return ToRgb(hue, sat, val); }
        set
        {
            if (value == Rgb) return;               // keeps the hue of grey and black points
            FromRgb(value);
            Invalidate();
        }
    }

    int StripHeight { get { return Height / 9; } }
    Rectangle Field { get { return new Rectangle(0, 0, Width, Height - StripHeight - StripHeight / 2); } }
    Rectangle Strip { get { return new Rectangle(0, Height - StripHeight, Width, StripHeight); } }

    static float Clamp(float v) { return Math.Max(0f, Math.Min(1f, v)); }

    void Set(float h, float s, float v)
    {
        hue = Math.Max(0f, Math.Min(359.9f, h));
        sat = Clamp(s);
        val = Clamp(v);
        Invalidate();
        if (Picked != null) Picked(Rgb);
    }

    void Track(Point p)
    {
        if (drag == Drag.Field) Set(hue, p.X / (float)(Field.Width - 1), 1f - p.Y / (float)(Field.Height - 1));
        if (drag == Drag.Strip) Set(360f * p.X / (Strip.Width - 1), sat, val);
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        Focus();
        if (e.Button != MouseButtons.Left) return;
        drag = e.Y < (Field.Bottom + Strip.Top) / 2 ? Drag.Field : Drag.Strip;
        Track(e.Location);
    }

    protected override void OnMouseMove(MouseEventArgs e) { if (drag != Drag.None) Track(e.Location); }
    protected override void OnMouseUp(MouseEventArgs e) { drag = Drag.None; }
    protected override void OnGotFocus(EventArgs e) { Invalidate(); base.OnGotFocus(e); }
    protected override void OnLostFocus(EventArgs e) { Invalidate(); base.OnLostFocus(e); }

    protected override bool IsInputKey(Keys k)
    {
        return k == Keys.Left || k == Keys.Right || k == Keys.Up || k == Keys.Down || base.IsInputKey(k);
    }

    protected override void OnKeyDown(KeyEventArgs e)
    {
        const float Step = 0.02f;
        switch (e.KeyCode)
        {
            case Keys.Left: Set(hue, sat - Step, val); break;
            case Keys.Right: Set(hue, sat + Step, val); break;
            case Keys.Up: Set(hue, sat, val + Step); break;
            case Keys.Down: Set(hue, sat, val - Step); break;
            case Keys.PageUp: Set(hue + 5f, sat, val); break;
            case Keys.PageDown: Set(hue - 5f, sat, val); break;
        }
        base.OnKeyDown(e);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        Rectangle f = Field, s = Strip;
        // brushes are slightly larger than the area, otherwise the gradient wraps on the edge
        Rectangle fb = Rectangle.Inflate(f, 1, 1), sb = Rectangle.Inflate(s, 1, 1);
        using (LinearGradientBrush b = new LinearGradientBrush(fb, Color.White, Opaque(ToRgb(hue, 1f, 1f)), 0f)) g.FillRectangle(b, f);
        using (LinearGradientBrush b = new LinearGradientBrush(fb, Color.FromArgb(0, 0, 0, 0), Color.Black, 90f)) g.FillRectangle(b, f);
        using (LinearGradientBrush b = new LinearGradientBrush(sb, Color.Red, Color.Red, 0f))
        {
            ColorBlend rainbow = new ColorBlend(7);
            for (int i = 0; i < 7; i++)
            {
                rainbow.Colors[i] = Opaque(ToRgb(i * 60f % 360f, 1f, 1f));
                rainbow.Positions[i] = i / 6f;
            }
            b.InterpolationColors = rainbow;
            g.FillRectangle(b, s);
        }

        g.SmoothingMode = SmoothingMode.AntiAlias;
        int r = Math.Max(6, Height / 26);
        float x = Math.Max(r, Math.Min(f.Width - r - 1, sat * (f.Width - 1)));
        float y = Math.Max(r, Math.Min(f.Height - r - 1, (1f - val) * (f.Height - 1)));
        float hx = Math.Max(r / 2f, Math.Min(s.Width - r / 2f - 1, hue / 360f * (s.Width - 1)));
        using (Brush b = new SolidBrush(Opaque(Rgb))) g.FillEllipse(b, x - r, y - r, 2 * r, 2 * r);
        using (Pen dark = new Pen(Color.Black, Focused ? 5f : 4f))
        using (Pen light = new Pen(Color.White, 2f))
        {
            g.DrawEllipse(dark, x - r, y - r, 2 * r, 2 * r);
            g.DrawEllipse(light, x - r, y - r, 2 * r, 2 * r);
            g.DrawRectangle(dark, hx - r / 2f, s.Top + 1, r, s.Height - 3);
            g.DrawRectangle(light, hx - r / 2f, s.Top + 1, r, s.Height - 3);
        }
    }

    public static Color Opaque(int rgb) { return Color.FromArgb(255, Color.FromArgb(rgb)); }

    static int ToRgb(float h, float s, float v)
    {
        int c = 0;
        for (int i = 0; i < 3; i++)
        {
            float k = (5 - 2 * i + h / 60f) % 6f;                        // offsets 5, 3, 1 for R, G, B
            float t = Clamp(Math.Min(k, 4f - k));
            c = c << 8 | (int)(255f * (v - v * s * t) + 0.5f);
        }
        return c;
    }

    void FromRgb(int rgb)
    {
        float r = (rgb >> 16 & 255) / 255f, g = (rgb >> 8 & 255) / 255f, b = (rgb & 255) / 255f;
        float max = Math.Max(r, Math.Max(g, b)), d = max - Math.Min(r, Math.Min(g, b));
        val = max;
        sat = max == 0f ? 0f : d / max;
        if (d == 0f) return;                                             // grey has no hue of its own
        float h = max == r ? (g - b) / d : max == g ? 2f + (b - r) / d : 4f + (r - g) / d;
        hue = (h * 60f + 360f) % 360f;
    }
}

/// <summary>The app's own colour dialog: picker, hex code, before/after sample.</summary>
sealed class PaletteDialog : Form
{
    readonly ColorPicker picker = new ColorPicker();
    readonly TextBox hex = new TextBox();
    readonly Panel sample = new Panel();
    readonly int before;
    bool syncing;

    /// <param name="live">called on every change so the eye shows the colour at once</param>
    public static bool Pick(IWin32Window owner, float dpi, int current, Action<int> live, out int picked)
    {
        using (PaletteDialog d = new PaletteDialog(dpi, current, live))
        {
            bool ok = d.ShowDialog(owner) == DialogResult.OK;
            picked = ok ? d.picker.Rgb : current;
            return ok;
        }
    }

    PaletteDialog(float dpi, int current, Action<int> live)
    {
        Func<int, int> S = delegate(int v) { return (int)Math.Round(v * dpi); };
        before = current;
        Text = Lang.T("palette").TrimEnd('…', '.');
        AutoScaleMode = AutoScaleMode.None;
        Font = Theme.Text;
        BackColor = Theme.Back;
        ForeColor = Theme.Ink;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = ShowInTaskbar = false;
        StartPosition = FormStartPosition.CenterParent;
        ClientSize = new Size(S(340), S(376));

        picker.SetBounds(S(20), S(20), S(300), S(250));
        picker.AccessibleName = Text;
        picker.Rgb = current;
        picker.Picked += delegate(int c)
        {
            syncing = true;
            hex.Text = c.ToString("X6");
            syncing = false;
            sample.Invalidate();
            if (live != null) live(c);
        };
        Controls.Add(picker);

        sample.SetBounds(S(20), S(284), S(150), S(28));
        sample.Paint += delegate(object o, PaintEventArgs e)
        {
            int half = sample.Width / 2;
            using (Brush a = new SolidBrush(ColorPicker.Opaque(before))) e.Graphics.FillRectangle(a, 0, 0, half, sample.Height);
            using (Brush b = new SolidBrush(ColorPicker.Opaque(picker.Rgb))) e.Graphics.FillRectangle(b, half, 0, half + 1, sample.Height);
        };
        Controls.Add(sample);

        Label hash = new Label();
        hash.Text = "#";
        hash.ForeColor = Theme.Dim;
        hash.TextAlign = ContentAlignment.MiddleRight;
        hash.SetBounds(S(180), S(284), S(24), S(26));
        Controls.Add(hash);
        hex.SetBounds(S(208), S(284), S(112), S(28));
        hex.Font = new Font("Consolas", 16f * dpi, GraphicsUnit.Pixel);
        hex.BackColor = Theme.Card;
        hex.ForeColor = Theme.Ink;
        hex.BorderStyle = BorderStyle.FixedSingle;
        hex.CharacterCasing = CharacterCasing.Upper;
        hex.MaxLength = 7;                                  // room for a pasted "#"
        hex.AccessibleName = "HEX";
        hex.Text = current.ToString("X6");
        hex.TextChanged += delegate
        {
            int c;
            string t = hex.Text.Trim().TrimStart('#');
            if (syncing || t.Length != 6 || !Settings.TryColor(t, out c)) return;
            picker.Rgb = c;
            sample.Invalidate();
            if (live != null) live(c);
        };
        Controls.Add(hex);

        Button cancel = Theme.MakeButton(Lang.T("cancel"));
        cancel.SetBounds(S(20), S(326), S(145), S(34));
        cancel.DialogResult = DialogResult.Cancel;
        Button ok = Theme.MakeButton("OK");
        ok.SetBounds(S(175), S(326), S(145), S(34));
        ok.BackColor = Theme.Accent;
        ok.DialogResult = DialogResult.OK;
        Controls.Add(ok);
        Controls.Add(cancel);
        AcceptButton = ok;
        CancelButton = cancel;
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Theme.DarkTitleBar(Handle);
    }
}
