using System;

/// <summary>
/// The eye on one monitor. The picture is a grid of characters; each frame repaints
/// only the cells whose character or colour has changed.
/// </summary>
unsafe sealed class Eye : IDisposable
{
    const string Ramp = " .`:-~=+*coa#%8@";      // from empty to dense
    const int GlyphSlash = 16, GlyphBack = 17, GlyphBar = 18, GlyphUnder = 19;
    const string Glyphs = Ramp + "/\\|_";

    const int Hues = 192, Levels = 64, FullLevel = 48;   // levels above the full one go to white
    const int ModeIris = 0, ModeWhite = 1, ModeLids = 2, ModeLashes = 3, ModeGlint = 4;   // the first 4 match enum Part
    const int Parts = 4;
    const double HueInterval = 1.0 / 16;         // how often the gradient of a resting eye moves
    const uint Dark = Settings.DarkBackground;   // RGB; the eyeball is always drawn on it
    const int Hollow = ModeGlint << 19;          // an empty cell of the eyeball; 0 is an empty cell of the background
    const double SleepAfter = 60;                // seconds without the mouse

    // grid limits of the classic look, in units of half the eye width
    const float HalfW = 1.22f, HalfH = 0.74f;
    const float Up = 0.41f, Low = 0.41f;         // the opening is symmetric about the screen centre
    const float Ball = 1.12f, IrisR = 0.41f;
    const float Tau = 6.2831853f;

    public readonly IntPtr Window;
    public Native.RECT Area { get; private set; }
    public readonly Native.RECT Work;   // the monitor without the taskbar
    public bool Covered;

    readonly int cellW, cellH, cols, rows, width, height, left, top;
    readonly float scale, middleX, middleY;      // the eye centre inside the area, in pixels
    float centerX, centerY;                      // and on the screen
    readonly byte[] atlas;
    readonly int[] state;

    // Cache of coloured cells: while the eye is still, only their hues are recalculated
    sealed class HueList
    {
        public readonly int[] Cell, Base;
        public readonly float[] Phase;
        public int Count;
        public HueList(int n) { Cell = new int[n]; Base = new int[n]; Phase = new float[n]; }
    }
    readonly HueList ball, skin;                 // the eyeball is rebuilt with the gaze, the skin only with the lids
    readonly float[] angle;                      // angle of the cell around the eye centre, 0..1
    float drawnYaw = float.NaN, drawnPitch;
    int drawnPupil;
    double nextHue;
    readonly float[] xs, ys, upper0, lower0;
    IntPtr dc, bitmap, oldBitmap, brush;
    uint* pixels;

    // shared by all monitors: the colour table and how the colours move
    static uint[] palette;
    static Look look;
    static readonly bool[] animated = new bool[Parts], coloured = new bool[Parts];
    static readonly float[] spread = new float[Parts];
    static readonly double[] period = new double[Parts];
    static readonly float[] turn = new float[Parts];      // part of the hue loop from the first colour to the last
    static readonly float[] fibers = BuildFibers();

    // what the eye does by itself, its place and the background
    static bool blinks, sleeps, pupilMoves, glances;
    static double blinkPace = 1;                          // longer or shorter pauses between blinks
    static int size = 100, shiftX, shiftY;
    static uint background = Dark;

    /// <summary>The eye reacts to clicks, so the caller has to watch the mouse buttons.</summary>
    public static bool Clicks { get; private set; }

    // detailed looks: their tables and the skin that does not depend on the moving lids
    readonly Art art;
    readonly float[] skinLight, skinHue, glyphLevel;
    float prevLift, prevOpen;                    // lids of the previous frame, as drawn

    float yaw, pitch, pupil = 0.4f;
    int lidKey = int.MinValue;
    readonly double[] flow = new double[Parts];  // gradient phase of each part, 0..1
    double nextBlink = 2.5, blinkStart = -1;
    double lastMove = -1, nextGlance;
    // reactions to a click: the eye squints, trembles or gets scared and looks away
    const int Squint = 0, Tremble = 1, Scare = 2, Reactions = 3;
    const double ReactionTime = 0.8;
    double flinch = -1;                          // when the last reaction began
    int reaction;
    float squeeze;                               // how far the reaction closes the lids
    Native.POINT lastCursor;
    bool glancing, repaint = true;
    float glanceX, glanceY, doze;                // doze: 0 awake, 1 asleep
    readonly Random random;

    /// <summary>Creates an eye, or returns null if the area is too small or there is no memory for the picture.</summary>
    /// <param name="cell">character height in pixels; 0 picks it from the screen size</param>
    public static Eye Create(IntPtr window, Native.RECT area, Native.RECT work, int cell)
    {
        if (area.right - area.left < 64 || area.bottom - area.top < 64) return null;
        try { return new Eye(window, area, work, cell); }
        catch (OutOfMemoryException) { return null; }
    }

    Eye(IntPtr window, Native.RECT area, Native.RECT work, int cell)
    {
        Window = window;
        Work = work;
        random = new Random(area.left * 31 + area.top + Environment.TickCount);
        int w = area.right - area.left, h = area.bottom - area.top;

        art = Art.Of(look);
        cellH = cell > 0 ? cell : art != null ? Math.Max(7, (int)Math.Round(h / 144.0)) : Math.Max(10, (int)Math.Round(h / 84.0));
        atlas = BuildAtlas(cellH, out cellW);
        if (art != null) glyphLevel = FillAtlas(atlas, cellW * cellH);

        scale = (art != null ? Math.Min(w * art.FitW, h * art.FitH) : Math.Min(w * 0.34f, h * 0.60f)) * size / 100f;
        middleX = w * (0.5f + 0.4f * shiftX / 100f);
        middleY = h * (0.5f - 0.4f * shiftY / 100f);
        // the classic look takes only its own part of the screen, the detailed ones paint all of it
        float gridL = 0, gridT = 0, gridR = w, gridB = h;
        if (art == null)
        {
            gridL = Math.Max(0, middleX - HalfW * scale); gridR = Math.Min(w, middleX + HalfW * scale);
            gridT = Math.Max(0, middleY - HalfH * scale); gridB = Math.Min(h, middleY + HalfH * scale);
        }
        cols = Math.Max(1, (int)((gridR - gridL) / cellW));
        rows = Math.Max(1, (int)((gridB - gridT) / cellH));
        width = cols * cellW;
        height = rows * cellH;
        left = (int)(gridL + (gridR - gridL - width) / 2);
        top = (int)(gridT + (gridB - gridT - height) / 2);
        MoveTo(area);

        xs = new float[cols]; ys = new float[rows];
        upper0 = new float[cols]; lower0 = new float[cols];
        for (int c = 0; c < cols; c++)
        {
            float x = xs[c] = (left + (c + 0.5f) * cellW - middleX) / scale;
            float a = Math.Min(1f, Math.Abs(x));
            upper0[c] = art != null ? art.Upper(x) : Up * (1f - (float)Math.Pow(a, 2.3));
            lower0[c] = art != null ? art.Lower(x) : -Low * (1f - (float)Math.Pow(a, 2.0));
        }
        for (int r = 0; r < rows; r++) ys[r] = (middleY - top - (r + 0.5f) * cellH) / scale;

        state = new int[cols * rows];
        ball = new HueList(state.Length);
        skin = new HueList(state.Length);
        angle = new float[state.Length];
        for (int i = 0; i < angle.Length; i++)
            angle[i] = (float)Math.Atan2(ys[i / cols], xs[i % cols]) / Tau + 0.5f;

        if (art != null)
        {
            skinLight = new float[state.Length];
            skinHue = new float[state.Length];
            for (int i = 0; i < state.Length; i++) art.PaintSkin(xs[i % cols], ys[i / cols], out skinLight[i], out skinHue[i]);
            for (int i = 0; i < state.Length; i++) skinHue[i] = Math.Max(0f, Math.Min(1f, skinHue[i]));
        }

        Native.BITMAPINFO bi = Native.TopDown32(width, height);
        void* bits;
        dc = Native.CreateCompatibleDC(IntPtr.Zero);
        bitmap = Native.CreateDIBSection(dc, ref bi, 0, out bits, IntPtr.Zero, 0);
        if (bits == null) { Native.DeleteDC(dc); throw new OutOfMemoryException(); }
        oldBitmap = Native.SelectObject(dc, bitmap);
        pixels = (uint*)bits;
        Invalidate();
    }

    /// <summary>Goes on from where the previous eye of the same window was.</summary>
    public void Continue(Eye old)
    {
        yaw = old.yaw; pitch = old.pitch; pupil = old.pupil; doze = old.doze;
        nextBlink = old.nextBlink; blinkStart = old.blinkStart; flinch = old.flinch; reaction = old.reaction; squeeze = old.squeeze;
        lastMove = old.lastMove; lastCursor = old.lastCursor;
        nextGlance = old.nextGlance; glancing = old.glancing; glanceX = old.glanceX; glanceY = old.glanceY;
        Array.Copy(old.flow, flow, Parts);
        Covered = old.Covered;
    }

    /// <summary>New position on the screen (same size).</summary>
    public void MoveTo(Native.RECT area)
    {
        Area = area;
        centerX = area.left + middleX;
        centerY = area.top + middleY;
    }

    /// <summary>
    /// Applies settings to all eyes; each one needs Invalidate afterwards.
    /// Returns true if the look, the size or the place has changed: then the eyes have to be created again.
    /// </summary>
    public static bool Apply(Settings s)
    {
        bool other = s.Look != look || s.Size != size || s.ShiftX != shiftX || s.ShiftY != shiftY;
        look = s.Look;
        size = s.Size; shiftX = s.ShiftX; shiftY = s.ShiftY;
        background = (uint)s.Background;
        blinks = s.Lively && s.Blinking;
        sleeps = s.Lively && s.Sleeping;
        pupilMoves = s.Lively && s.Pupil;
        glances = s.Lively && s.Around;
        Clicks = s.Lively && s.Clicks;
        blinkPace = Math.Pow(3, (5 - s.BlinkRate) / 4.0);
        palette = BuildPalette(s);
        for (int i = 0; i < Parts; i++)
        {
            PartStyle p = s.Parts[i];
            animated[i] = p.Animated;
            coloured[i] = p.Coloured;
            spread[i] = p.Mode == FlowMode.InTurn ? 0f : Hues;
            turn[i] = spread[i] * (p.Colors.Count - 1f) / p.Colors.Count;
            period[i] = p.Period;
        }
        return other;
    }

    /// <summary>The screen does not show the current settings yet.</summary>
    public bool Stale { get { return lidKey == int.MinValue; } }

    /// <summary>The next frame repaints everything.</summary>
    public void Invalidate()
    {
        for (int i = 0; i < state.Length; i++) state[i] = -1;
        lidKey = int.MinValue;
        repaint = true;
        if (brush != IntPtr.Zero) Native.DeleteObject(brush);
        brush = Native.CreateSolidBrush((background & 0xFF) << 16 | (background & 0xFF00) | background >> 16);
    }

    /// <summary>The eye sleeps and nothing on it moves, so it can be drawn less often.</summary>
    public bool Asleep { get { return doze >= 1f && !animated[ModeLids] && !animated[ModeLashes]; } }

    public void Dispose()
    {
        Native.SelectObject(dc, oldBitmap);
        Native.DeleteObject(bitmap);
        Native.DeleteObject(brush);
        Native.DeleteDC(dc);
        pixels = null;
    }

    public void PaintAll(IntPtr target)
    {
        int w = Area.right - Area.left, h = Area.bottom - Area.top;
        Fill(target, 0, 0, w, top);
        Fill(target, 0, top + height, w, h);
        Fill(target, 0, top, left, top + height);
        Fill(target, left + width, top, w, top + height);
        Native.BitBlt(target, left, top, width, height, dc, 0, 0, 0x00CC0020);
    }

    void Fill(IntPtr target, int l, int t, int r, int b)
    {
        if (r <= l || b <= t) return;
        Native.RECT q; q.left = l; q.top = t; q.right = r; q.bottom = b;
        Native.FillRect(target, ref q, brush);
    }

    /// <summary>Draws a frame. Returns true while fast motion needs the full frame rate.</summary>
    /// <param name="click">a mouse button has just been pressed</param>
    public bool Frame(double now, float dt, Native.POINT cursor, bool haveCursor, bool click)
    {
        for (int i = 0; i < Parts; i++) flow[i] = animated[i] ? (flow[i] + dt / period[i]) % 1.0 : 0.0;

        // --- sleep ---
        if (lastMove < 0 || !haveCursor || cursor.x != lastCursor.x || cursor.y != lastCursor.y || click)
        {
            lastMove = now;
            if (haveCursor) lastCursor = cursor;
            glancing = false;
            nextGlance = now + 4 + random.NextDouble() * 5;
        }
        bool sleepy = sleeps && now - lastMove > SleepAfter;
        doze = Math.Max(0f, Math.Min(1f, doze + (sleepy ? dt / 3f : -dt / 0.35f)));

        // --- gaze ---
        float tx = 0, ty = 0, near = 0;
        if (haveCursor)
        {
            float dx = (cursor.x - centerX) / scale, dy = (centerY - cursor.y) / scale;
            float d2 = dx * dx + dy * dy, k = 0.62f / (float)Math.Sqrt(0.42f + d2);
            tx = dx * k;
            ty = dy * k * 0.62f;
            near = 1f / (1f + d2 * 2.5f);
        }
        // the cursor rests: from time to time the eye looks at something else
        if (!glances || sleepy) glancing = false;
        else if (now >= nextGlance)
        {
            glancing = !glancing || random.Next(3) == 0;
            glanceX = (float)(random.NextDouble() - 0.5) * 1.1f;
            glanceY = (float)(random.NextDouble() - 0.5) * 0.5f;
            nextGlance = now + (glancing ? 0.5 + random.NextDouble() * 1.4 : 3 + random.NextDouble() * 6);
        }
        if (glancing) { tx = glanceX; ty = glanceY; }

        // --- reaction to a click ---
        if (click && (flinch < 0 || now - flinch > 0.25) &&
            cursor.x >= Area.left && cursor.x < Area.right && cursor.y >= Area.top && cursor.y < Area.bottom)
        {
            flinch = now;
            reaction = (reaction + 1 + random.Next(Reactions - 1)) % Reactions;      // never the same one twice in a row
        }
        bool startled = flinch >= 0 && now - flinch < ReactionTime;
        if (startled)
        {
            float age = (float)(now - flinch);
            if (reaction == Scare && age < 0.38f) { tx = cursor.x > centerX ? -0.5f : 0.5f; ty *= -0.6f; }
            float shake = reaction == Tremble ? 0.42f : reaction == Scare ? 0.16f : 0f;
            shake *= (float)Math.Exp(-age * 4f);
            tx += shake * (float)Math.Sin(age * 50f);
            ty += shake * 0.4f * (float)Math.Sin(age * 63f);
        }
        if (art != null) { tx *= art.GazeX; ty *= art.GazeY; }
        float ease = 1f - (float)Math.Exp(-dt / 0.065f);
        float mx = tx - yaw, my = ty - pitch;
        yaw += mx * ease;
        pitch += my * ease;
        bool moving = mx * mx + my * my > 1e-5f;
        if (!moving) { yaw = tx; pitch = ty; }

        // --- pupil: small when the cursor is near, large when it is far ---
        float wantPupil = startled ? (reaction == Scare ? 0.26f : 0.31f) : pupilMoves ? 0.49f - 0.14f * near + 0.012f * (float)Math.Sin(now * 1.7) : 0.40f;
        pupil += (wantPupil - pupil) * (1f - (float)Math.Exp(-dt / (startled ? 0.06f : 0.25f)));
        if (Math.Abs(wantPupil - pupil) < 0.001f) pupil = wantPupil;

        // --- blinking ---
        float open = 1f;
        if (!blinks || doze > 0f) nextBlink = now + (blinks ? 1.0 : 2.5);
        else if (nextBlink > now + 7.5 * blinkPace) nextBlink = now + 7.5 * blinkPace;       // the pauses have become shorter
        if (blinkStart < 0 && now >= nextBlink) blinkStart = now;
        if (blinkStart >= 0)
        {
            float p = (float)(now - blinkStart) / 0.26f;
            if (p >= 1f)
            {
                blinkStart = -1;
                nextBlink = now + (random.Next(6) == 0 ? 0.12 : (2.5 + random.NextDouble() * 5.0) * blinkPace);
            }
            else open = p < 0.38f ? 1f - Smooth(p / 0.38f) : Smooth((p - 0.38f) / 0.62f);
        }
        float wantSqueeze = !startled || now - flinch > 0.2 ? 0f : reaction == Squint ? 0.45f : reaction == Scare ? 0.3f : 0.15f;
        squeeze += (wantSqueeze - squeeze) * (1f - (float)Math.Exp(-dt / (wantSqueeze > squeeze ? 0.04f : 0.14f)));
        if (wantSqueeze == 0f && squeeze < 0.005f) squeeze = 0f;
        open = Math.Min(open, 1f - squeeze);
        open = Math.Min(open, 1f - Smooth(doze));
        int openQ = (int)(open * 48f + 0.5f);
        float liftSteps = art != null ? 60f : 90f;
        int liftQ = (int)Math.Round(pitch * liftSteps);
        int key = openQ * 1000 + liftQ;
        bool lids = key != lidKey, all = Stale || animated[ModeLids] || animated[ModeLashes];
        lidKey = key;
        open = openQ / 48f;
        float lift = 1f + liftQ / liftSteps * 0.5f;    // the upper lid follows the gaze

        int pupilQ = (int)(pupil * 100f);
        bool redraw = lids || yaw != drawnYaw || pitch != drawnPitch || pupilQ != drawnPupil;
        if (redraw)
        {
            drawnYaw = yaw; drawnPitch = pitch; drawnPupil = pupilQ;
            if (art == null) Draw(open, lift, lids);
            else DrawArt(open, art.Lift * (lift - 1f), lids, all);
        }
        if (now >= nextHue)
        {
            if (!redraw && (animated[ModeIris] || animated[ModeWhite])) Recolor(ball);
            if (animated[ModeLids] || animated[ModeLashes]) Recolor(skin);
            nextHue = now + HueInterval;
        }
        if (repaint)
        {
            repaint = false;
            Native.GdiFlush();
            IntPtr screen = Native.GetDC(Window);
            PaintAll(screen);
            Native.ReleaseDC(Window, screen);
        }
        return moving || blinkStart >= 0 || startled || squeeze > 0f || doze > 0f && doze < 1f;
    }

    /// <summary>The classic look.</summary>
    void Draw(float open, float lift, bool lids)
    {
        float cy = (float)Math.Cos(pitch), sy = (float)Math.Sin(pitch);
        float cx = (float)Math.Cos(yaw), sx = (float)Math.Sin(yaw);
        // gaze direction g and the iris basis u, v
        float gx = sx * cy, gy = sy, gz = cx * cy;
        float ux = cx, uz = -sx;
        float vx = -sx * sy, vy = cy, vz = -cx * sy;

        float irisSpread = spread[ModeIris], whiteSpread = spread[ModeWhite];
        float pupilR = drawnPupil / 100f;
        ball.Count = 0;
        if (lids) skin.Count = 0;
        float hx = gx * Ball * 0.93f - 0.15f, hy = gy * Ball * 0.93f + 0.16f;   // glint
        float cosIris = (float)Math.Cos(IrisR);
        float invBall = 1f / Ball;

        int dl = int.MaxValue, dt = int.MaxValue, dr = -1, db = -1;

        fixed (float* fib = fibers) fixed (int* st = state) fixed (byte* at = atlas) fixed (uint* pal = palette)
        for (int c = 0; c < cols; c++)
        {
            float x = xs[c];
            float shut = lower0[c] * 0.62f;
            float up = shut + (upper0[c] * lift - shut) * open;
            float lo = shut + (lower0[c] - shut) * open;
            bool inside = x > -1f && x < 1f;

            int r0 = 0, r1 = rows;
            if (!lids)
            {
                if (!inside || up <= lo) continue;
                r0 = Math.Max(0, (int)((ys[0] - up) * scale / cellH));
                r1 = Math.Min(rows, (int)((ys[0] - lo) * scale / cellH) + 2);
            }
            for (int r = r0; r < r1; r++)
            {
                float y = ys[r];
                int s;
                if (inside && y < up && y > lo)
                {
                    float px = x * invBall, py = y * invBall;
                    float pz = (float)Math.Sqrt(Math.Max(0f, 1f - px * px - py * py));
                    float cos = px * gx + py * gy + pz * gz;
                    float shade = Math.Min(1f, (up - y) * 7f + 0.25f) * Math.Min(1f, (y - lo) * 9f + 0.45f);

                    float ex = (x - hx) * 17f, ey = (y - hy) * 15f;
                    float fx = (x - hx - 0.29f) * 30f, fy = (y - hy + 0.31f) * 26f;
                    if (ex * ex + ey * ey < 1f) s = Cell(15, 15, 0, ModeGlint);
                    else if (fx * fx + fy * fy < 1f) s = Cell(11, 12, 0, ModeGlint);
                    else if (cos > cosIris)
                    {
                        float q = (float)Math.Sqrt(Math.Max(0f, 2f - 2f * cos)) / 0.4072f;  // 0 centre, 1 edge
                        if (q < pupilR) s = Hollow;
                        else
                        {
                            float a = (float)Math.Atan2(px * vx + py * vy + pz * vz, px * ux + pz * uz) / Tau + 0.5f;
                            int ai = (int)(a * 512f) & 511, qi = Math.Min(31, (int)(q * 32f));
                            float ring = (q - pupilR) / (1f - pupilR);
                            float lum = fib[qi * 512 + ai];
                            float hue = (a + ring * 0.45f) * irisSpread;
                            if (ring < 0.16f) lum *= 0.45f + ring * 3.4f;       // soft pupil edge
                            if (ring > 0.86f) lum *= 1f - (ring - 0.86f) * 5f;  // dark outer ring
                            lum *= 0.35f + 0.65f * shade;
                            s = Hued(ball, r * cols + c, Lum(lum, ModeIris), hue);
                        }
                    }
                    else
                    {
                        float lum = (0.20f + 0.50f * pz * pz) * shade;
                        float edge = (cosIris - cos) * 14f;
                        if (edge < 1f) lum *= 0.35f + 0.65f * edge;             // shadow around the iris
                        s = Hued(ball, r * cols + c, Lum(lum, ModeWhite), (x * 0.32f + y * 0.45f + 2f) * whiteSpread);
                    }
                    if (s == 0) s = Hollow;
                }
                else if (lids)
                {
                    s = Skin(x, y, up, lo, open, upper0[c], lower0[c], inside, cellH / scale);
                    if (s != 0) s = Hued(skin, r * cols + c, s, angle[r * cols + c] * spread[s >> 19]);
                }
                else continue;

                int idx = r * cols + c;
                if (st[idx] == s) continue;
                st[idx] = s;
                Blit(at + (s & 31) * cellW * cellH, pixels + r * cellH * width + c * cellW, s, pal[s >> 5]);
                if (c < dl) dl = c;
                if (c > dr) dr = c;
                if (r < dt) dt = r;
                if (r > db) db = r;
            }
        }

        Present(dl, dt, dr, db);
    }

    /// <summary>A detailed look: tables of Art turned by the gaze, with the lids and lashes over them.</summary>
    /// <param name="lids">the lids have moved, so the skin near them has to be drawn too</param>
    /// <param name="all">draw every cell instead of only those the lids can reach</param>
    void DrawArt(float open, float lift, bool lids, bool all)
    {
        float cy = (float)Math.Cos(pitch), sy = (float)Math.Sin(pitch);
        float cx = (float)Math.Cos(yaw), sx = (float)Math.Sin(yaw);
        float gx = sx * cy, gy = sy, gz = cx * cy;                               // gaze direction and the iris basis u, v
        float ux = cx, uz = -sx;
        float vx = -sx * sy, vy = cy, vz = -cx * sy;

        ball.Count = 0;
        if (lids) skin.Count = 0;
        float invBall = 1f / art.Ball, toIris = art.Ball / art.Iris;
        float hx = gx * art.Ball * 0.92f, hy = gy * art.Ball * 0.92f;
        float hole = art.Pupil + art.PupilGrow * (drawnPupil / 100f - 0.36f) / 0.13f, invRing = 1f / (1f - hole);
        float shadeUp = 1f / art.ShadeUp, shadeLow = 1f / art.ShadeLow, limb = 1f / art.Limb;
        float lashScale = Art.LashX / (art.Right - art.Left);
        float reach = Math.Max(Math.Max(art.LashUp, art.LashLow), art.Edge) + 0.05f;
        bool shutting = open < 0.35f;
        Glint[] glints = art.Glints;
        int dl = int.MaxValue, dt = int.MaxValue, dr = -1, db = -1;

        fixed (float* irisLight = art.IrisLight, irisHue = art.IrisHue, whites = art.White, lashUp = art.UpperLash, lashLow = art.LowerLash)
        fixed (float* restLight = skinLight, restHue = skinHue)
        fixed (int* st = state) fixed (byte* at = atlas) fixed (uint* pal = palette)
        for (int c = 0; c < cols; c++)
        {
            float x = xs[c], u0 = upper0[c], l0 = lower0[c];
            bool inside = x > art.Left && x < art.Right;
            float body = Math.Min(1f, (u0 - l0) * 2.5f);
            float shut = l0 + (u0 - l0) * 0.16f;
            float up = shut + (u0 + lift * body - shut) * open, lo = shut + (l0 - shut) * open;

            int r0 = 0, r1 = rows;
            if (!lids)
            {
                if (!inside || up <= lo) continue;
                r0 = Math.Max(0, (int)((ys[0] - up) * scale / cellH));
                r1 = Math.Min(rows, (int)((ys[0] - lo) * scale / cellH) + 2);
            }
            else if (!all)
            {
                // cells farther than the lashes reach keep their picture
                if (!inside) continue;
                float before = shut + (u0 + prevLift * body - shut) * prevOpen;
                float high = Math.Max(up, before) + reach, low = l0 - reach;
                r0 = Math.Max(0, (int)((ys[0] - high) * scale / cellH));
                r1 = Math.Min(rows, (int)((ys[0] - low) * scale / cellH) + 2);
            }

            int lash = Math.Max(0, Math.Min(Art.LashX - 1, (int)((x - art.Left) * lashScale)));
            float along = lash / (float)Art.LashX, whiteHue = along * turn[ModeWhite], lashHue = along * turn[ModeLashes];

            for (int r = r0; r < r1; r++)
            {
                float y = ys[r];
                int idx = r * cols + c, s;
                if (inside && y < up && y > lo)
                {
                    float px = x * invBall, py = y * invBall;
                    float pz = (float)Math.Sqrt(Math.Max(0f, 1f - px * px - py * py));
                    float lu = px * ux + pz * uz, lv = px * vx + py * vy + pz * vz;       // position on the eyeball
                    float iu = lu * toIris, iv = lv * toIris, q = (float)Math.Sqrt(iu * iu + iv * iv);
                    float a1 = Math.Min(1f, (up - y) * shadeUp), a2 = Math.Min(1f, (y - lo) * shadeLow);
                    float shade = (0.12f + 0.88f * Smooth(a1)) * (0.35f + 0.65f * a2), lum, hue = 0f;
                    int mode;
                    if (q < 1f)
                    {
                        mode = ModeIris;
                        float ring = (q - hole) * invRing, edge = ring * 22f + 0.4f;       // edge: 0 in the pupil, 1 outside
                        if (edge <= 0f) lum = 0f;
                        else
                        {
                            int ai = (int)((Math.Atan2(iv, iu) / Tau + 1.0) * Art.Angles) & (Art.Angles - 1);
                            int k = Math.Max(0, Math.Min(Art.Rings - 1, (int)(ring * Art.Rings))) * Art.Angles + ai;
                            lum = irisLight[k] * Math.Min(1f, edge) * (1f + art.Caustic * (0.75f * iu - 0.65f * iv)) * shade;
                            hue = irisHue[k] * turn[ModeIris];
                        }
                    }
                    else
                    {
                        mode = ModeWhite;
                        int i = Math.Min(Art.BallW - 1, (int)((lu + 1f) * 0.5f * Art.BallW)), j = Math.Min(Art.BallH - 1, (int)((lv + 1f) * 0.5f * Art.BallH));
                        lum = (art.WhiteLow + art.WhiteHigh * pz * pz * pz) * whites[Math.Max(0, j) * Art.BallW + Math.Max(0, i)] * shade;
                        float away = (q - 1f) * limb;
                        if (away < 1f) lum *= 0.12f + 0.88f * Smooth(away);
                        hue = whiteHue;
                    }

                    for (int i = 0; i < glints.Length; i++)
                    {
                        float ex = (x - hx - glints[i].X) / glints[i].W, ey = (y - hy - glints[i].Y) / glints[i].H;
                        ex *= ex; ey *= ey;
                        float e = glints[i].Window ? ex * ex + ey * ey : ex + ey;
                        if (e >= 1f) continue;
                        float light = glints[i].Light * Math.Min(1f, (1f - e) * 2.5f);
                        if (light > 0.45f && light > lum) { mode = ModeGlint; lum = light; hue = 0f; }
                        else lum += light * 0.6f;
                    }
                    s = Tone(lum, mode);
                    if (s == 0) s = Hollow;
                    else if (mode != ModeGlint) s = Hued(ball, idx, s, hue);
                }
                else if (lids)
                {
                    float lum = restLight[idx], hue = restHue[idx] * turn[ModeLids];
                    int mode = ModeLids;
                    if (inside)
                    {
                        float d = y - up, b = lo - y, hair = 0f;
                        if (d >= 0f)
                        {
                            if (d < art.Edge) lum *= 0.25f + 0.75f * d / art.Edge;
                            if (!shutting && d < art.LashUp) hair = lashUp[(int)(d / art.LashUp * Art.LashY) * Art.LashX + lash];
                        }
                        else if (b >= 0f)
                        {
                            if (b < art.RimWidth)
                            {
                                float t = b / art.RimWidth;
                                lum = Math.Max(lum, art.Rim * 4f * t * (1f - t) * (0.45f + restLight[idx] * 1.4f) * (0.4f + 0.6f * body));
                            }
                            if (shutting && b < art.LashUp) hair = lashUp[(int)(b / art.LashUp * Art.LashY) * Art.LashX + lash];
                            else if (b < art.LashLow) hair = 0.8f * lashLow[(int)(b / art.LashLow * Art.LashY) * Art.LashX + lash];
                        }
                        if (hair > 0.05f)
                        {
                            lum = lum * (1f - hair) + art.LashLight * hair;
                            if (hair > 0.4f) { mode = ModeLashes; hue = lashHue; }
                        }
                    }
                    s = Tone(lum, mode);
                    if (s != 0) s = Hued(skin, idx, s, hue);
                }
                else continue;

                if (st[idx] == s) continue;
                st[idx] = s;
                Blit(at + (s & 31) * cellW * cellH, pixels + r * cellH * width + c * cellW, s, pal[s >> 5]);
                if (c < dl) dl = c;
                if (c > dr) dr = c;
                if (r < dt) dt = r;
                if (r > db) db = r;
            }
        }
        prevLift = lift;
        prevOpen = open;
        Present(dl, dt, dr, db);
    }

    /// <summary>Picks the character and its brightness so that together they give the wanted tone.</summary>
    int Tone(float lum, int mode)
    {
        if (lum < 0.012f) return 0;
        if (lum > 1.3f) lum = 1.3f;
        int glyph = Math.Min(15, 1 + (int)(lum * 14.5f)), level = (int)(lum * FullLevel * glyphLevel[glyph]);
        return glyph | Math.Min(Levels - 1, level) << 5 | mode << 19;
    }

    /// <summary>
    /// Detailed looks: the cell behind a character glows faintly in its colour, which hides the gaps between lines.
    /// Returns how much brighter every character has to be to look as light as the densest one.
    /// </summary>
    static float[] FillAtlas(byte[] atlas, int cell)
    {
        const float Glow = 0.34f;
        float[] weight = new float[Glyphs.Length];
        for (int g = 1; g < Glyphs.Length; g++)
        {
            float sum = 0f;
            for (int i = g * cell; i < (g + 1) * cell; i++)
            {
                float v = Glow + (1f - Glow) * atlas[i] / 255f;
                atlas[i] = (byte)(v * 255f);
                sum += v;
            }
            weight[g] = sum / cell;
        }
        for (int g = 1; g < weight.Length; g++) weight[g] = weight[15] / weight[g];
        return weight;
    }

    /// <summary>Gives a cell its hue and remembers the cell if its part has a gradient.</summary>
    int Hued(HueList list, int idx, int cell, float phase)
    {
        if (cell == 0 || !coloured[cell >> 19]) return cell;
        phase %= Hues;
        list.Cell[list.Count] = idx;
        list.Base[list.Count] = cell;
        list.Phase[list.Count++] = phase;
        int hue = (int)(phase + (float)flow[cell >> 19] * Hues);
        return cell | (hue >= Hues ? hue - Hues : hue) << 11;
    }

    /// <summary>Cheap frame: same shape, only the gradient has moved.</summary>
    void Recolor(HueList list)
    {
        float* shift = stackalloc float[Parts];
        for (int i = 0; i < Parts; i++) shift[i] = (float)flow[i] * Hues;
        int dl = int.MaxValue, dt = int.MaxValue, dr = -1, db = -1, n = list.Count, glyph = cellW * cellH;
        fixed (int* st = state, cells = list.Cell, bases = list.Base) fixed (float* ph = list.Phase)
        fixed (byte* at = atlas) fixed (uint* pal = palette)
        for (int i = 0; i < n; i++)
        {
            int b = bases[i], idx = cells[i];
            int hue = (int)(ph[i] + shift[b >> 19]);
            if (hue >= Hues) hue -= Hues;
            int s = b | hue << 11;
            if (st[idx] == s) continue;
            st[idx] = s;
            int r = idx / cols, c = idx - r * cols;
            Blit(at + (s & 31) * glyph, pixels + r * cellH * width + c * cellW, s, pal[s >> 5]);
            if (c < dl) dl = c;
            if (c > dr) dr = c;
            if (r < dt) dt = r;
            if (r > db) db = r;
        }
        Present(dl, dt, dr, db);
    }

    /// <summary>Copies only the changed rectangle of cells to the screen.</summary>
    void Present(int dl, int dt, int dr, int db)
    {
        if (dr < 0 || repaint) return;           // all of it is copied at the end of the frame
        Native.GdiFlush();
        int l = dl * cellW, t = dt * cellH;
        IntPtr screen = Native.GetDC(Window);
        Native.BitBlt(screen, left + l, top + t, (dr + 1) * cellW - l, (db + 1) * cellH - t, dc, l, t, 0x00CC0020);
        Native.ReleaseDC(Window, screen);
    }

    static int Skin(float x, float y, float up, float lo, float open, float u0, float l0, bool inside, float row)
    {
        float ax = Math.Abs(x), body = Math.Max(0f, 1f - x * x);
        float lum = 0f;

        if (inside)
        {
            // lashes point up while the eye is open and down when it is closed
            float dir = open > 0.35f ? 1f : -1f;
            float d = (y - up) * dir;
            float len = (0.13f + 0.08f * ax) * Math.Min(1f, body * 5f);
            if (d > 0f && d < len && (dir > 0f || y < lo))
            {
                float root = x - x * d * 1.5f;
                float f = root * 17f;
                f -= (float)Math.Floor(f);
                if (Math.Abs(f - 0.5f) < 0.20f - 0.11f * d / len)
                {
                    int g = ax < 0.16f ? GlyphBar : (x > 0f) == (dir > 0f) ? GlyphSlash : GlyphBack;
                    return Cell(g, 15 - (int)(4f * d / len), 0, ModeLashes);
                }
            }

            float eu = Math.Abs(y - up), el = Math.Abs(y - lo);              // row is the height of one line of characters
            if (y >= up && eu < row) return Cell(14, 14, 0, ModeLids);                   // upper lid edge
            if (y <= lo && el < row) return Cell(8, 10, 0, ModeLids);                    // lower lid edge

            float crease = u0 + 0.05f + 0.10f * (float)Math.Sqrt(body);
            if (y > up && y < crease)
            {
                float k = (y - up) / Math.Max(0.02f, crease - up);
                lum = (0.11f + 0.17f * (float)Math.Sin(Math.Min(1f, k) * 3.1f)) * (0.45f + 0.55f * body);
            }
            else if (y >= crease)
            {
                float k = y - crease;
                if (k < row) return Cell(6, 9, 0, ModeLids);                  // lid crease
                lum = 0.23f * (1f - k / 0.17f) * (0.35f + 0.65f * body);
            }
            else if (y < lo)
            {
                float k = lo - y;
                lum = k < 0.05f ? 0.30f * (0.5f + 0.5f * body) : 0.20f * (1f - (l0 - y) / 0.32f) * (0.3f + 0.7f * body);
            }
        }
        else
        {
            float k = (ax - 1f) / 0.20f, m = Math.Abs(y) / 0.16f;
            lum = 0.17f * Math.Max(0f, 1f - k) * Math.Max(0f, 1f - m * m);
        }
        return lum < 0.05f ? 0 : Lum(lum, ModeLids);
    }

    static int Lum(float lum, int mode)
    {
        if (lum <= 0.03f) return 0;
        if (lum > 1f) lum = 1f;
        return Cell((int)(lum * 15f + 0.5f), Math.Min(15, 4 + (int)(lum * 12f)), 0, mode);
    }

    // bits: glyph 0-4, brightness 5-10, hue 11-18, mode 19-21; the classic look uses 16 levels of brightness
    static int Cell(int glyph, int level, int hue, int mode)
    {
        return glyph == 0 ? 0 : glyph | (level * 3 + 2) << 5 | hue << 11 | mode << 19;
    }

    void Blit(byte* src, uint* dst, int cell, uint color)
    {
        int mode = cell >> 19;
        uint back = cell == 0 || mode == ModeLids || mode == ModeLashes ? background : Dark;
        uint rb = color & 0xFF00FF, g = color & 0x00FF00, backRb = back & 0xFF00FF, backG = back & 0x00FF00;
        for (int y = 0; y < cellH; y++, dst += width, src += cellW)
            for (int x = 0; x < cellW; x++)
            {
                uint a = src[x];
                if (a == 0) { dst[x] = back; continue; }
                a += a >> 7;                      // 1..256
                dst[x] = (rb * a + backRb * (256 - a) >> 8 & 0xFF00FF) | (g * a + backG * (256 - a) >> 8 & 0x00FF00);
            }
    }

    static float Smooth(float t) { return t * t * (3f - 2f * t); }

    // ---------- precalculated tables ----------

    static uint[] BuildPalette(Settings s)
    {
        // the colours of each part form a closed loop with smooth transitions
        uint[] p = new uint[(Parts + 1) << 14];
        for (int m = 0; m <= Parts; m++)
        {
            PartStyle style = m < Parts ? s.Parts[m] : null;
            int n = style != null && style.Gradient ? style.Colors.Count : 1;
            int from = m == ModeLids || m == ModeLashes ? s.Background : 0;      // the skin fades into the background
            for (int h = 0; h < Hues; h++)
            {
                int color = style == null ? 0xFFFFFF : style.Solid;      // the glint is always white
                if (style != null && style.Gradient)
                {
                    float f = h * n / (float)Hues;
                    int i = (int)f;
                    color = Mix(style.Colors[i], style.Colors[(i + 1) % n], Smooth(f - i));
                }
                for (int l = 0; l < Levels; l++)
                    p[m << 14 | h << 6 | l] = (uint)(l < FullLevel ? Mix(from, color, (l + 1) / (float)FullLevel)
                                                                : Mix(color, 0xFFFFFF, (l + 1 - FullLevel) / 20f));
            }
        }
        return p;
    }

    public static int Mix(int a, int b, float t)
    {
        int c = 0;
        for (int sh = 16; sh >= 0; sh -= 8)
        {
            int x = a >> sh & 255, y = b >> sh & 255;
            c |= (int)(x + (y - x) * t + 0.5f) << sh;
        }
        return c;
    }

    static float[] BuildFibers()
    {
        // iris fibres: noise by angle, slightly bent along the radius
        Random rnd = new Random(7);
        float[] a = new float[64], b = new float[128];
        for (int i = 0; i < a.Length; i++) a[i] = (float)rnd.NextDouble();
        for (int i = 0; i < b.Length; i++) b[i] = (float)rnd.NextDouble();
        float[] t = new float[32 * 512];
        for (int q = 0; q < 32; q++)
            for (int i = 0; i < 512; i++)
            {
                float r = q / 31f, u = i / 512f + 0.012f * (float)Math.Sin(r * 9f);
                float n = 0.6f * Noise(a, u * a.Length) + 0.4f * Noise(b, u * b.Length);
                float ring = (float)Math.Exp(-Math.Pow((r - 0.62f) / 0.09f, 2));
                t[q * 512 + i] = 0.42f + 0.58f * n + 0.16f * ring;
            }
        return t;
    }

    static float Noise(float[] v, float x)
    {
        int i = (int)Math.Floor(x);
        float f = Smooth(x - i);
        int n = v.Length;
        return v[(i % n + n) % n] * (1 - f) + v[((i + 1) % n + n) % n] * f;
    }

    static byte[] BuildAtlas(int cellH, out int cellW)
    {
        IntPtr dc = Native.CreateCompatibleDC(IntPtr.Zero);
        IntPtr font = Native.CreateFont(cellH, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 4, 0x31, "Consolas");
        IntPtr oldFont = Native.SelectObject(dc, font);
        Native.SIZE size;
        Native.GetTextExtentPoint32(dc, "M", 1, out size);
        cellW = Math.Max(1, size.cx);

        Native.BITMAPINFO bi = Native.TopDown32(cellW, cellH);
        void* bits;
        IntPtr bmp = Native.CreateDIBSection(dc, ref bi, 0, out bits, IntPtr.Zero, 0);
        if (bits == null)
        {
            Native.SelectObject(dc, oldFont);
            Native.DeleteObject(font);
            Native.DeleteDC(dc);
            throw new OutOfMemoryException();
        }
        IntPtr oldBmp = Native.SelectObject(dc, bmp);
        Native.SetBkColor(dc, 0);
        Native.SetTextColor(dc, 0xFFFFFF);

        int n = cellW * cellH;
        byte[] atlas = new byte[Glyphs.Length * n];
        for (int g = 0; g < Glyphs.Length; g++)
        {
            Native.RECT r; r.left = 0; r.top = 0; r.right = cellW; r.bottom = cellH;
            Native.ExtTextOut(dc, 0, 0, 2, ref r, Glyphs[g].ToString(), 1, IntPtr.Zero);
            Native.GdiFlush();
            for (int i = 0; i < n; i++) atlas[g * n + i] = (byte)(((uint*)bits)[i] & 0xFF);
        }

        Native.SelectObject(dc, oldBmp);
        Native.SelectObject(dc, oldFont);
        Native.DeleteObject(bmp);
        Native.DeleteObject(font);
        Native.DeleteDC(dc);
        return atlas;
    }
}
