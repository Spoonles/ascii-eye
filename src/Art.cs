using System;
using System.Collections.Generic;

/// <summary>Bright spot on the cornea. Positions are relative to the iris centre.</summary>
struct Glint
{
    public float X, Y, W, H, Light;
    public bool Window;         // a rounded rectangle instead of an ellipse

    public Glint(float x, float y, float w, float h, float light, bool window)
    {
        X = x; Y = y; W = w; H = h; Light = light; Window = window;
    }
}

/// <summary>Smooth curve through given points (monotone between them, so it has no waves of its own).</summary>
sealed class Curve
{
    readonly float[] x, y, slope;

    /// <param name="xy">x0, y0, x1, y1, ... with growing x</param>
    public Curve(params float[] xy)
    {
        int n = xy.Length / 2;
        x = new float[n]; y = new float[n]; slope = new float[n];
        for (int i = 0; i < n; i++) { x[i] = xy[2 * i]; y[i] = xy[2 * i + 1]; }
        for (int i = 0; i < n; i++)
        {
            float a = i > 0 ? (y[i] - y[i - 1]) / (x[i] - x[i - 1]) : 0f;
            float b = i < n - 1 ? (y[i + 1] - y[i]) / (x[i + 1] - x[i]) : 0f;
            slope[i] = i == 0 ? b : i == n - 1 ? a : a * b <= 0f ? 0f : 2f * a * b / (a + b);
        }
    }

    public float At(float v)
    {
        int n = x.Length;
        if (v <= x[0]) return y[0];
        if (v >= x[n - 1]) return y[n - 1];
        int i = 0;
        while (v > x[i + 1]) i++;
        float w = x[i + 1] - x[i], t = (v - x[i]) / w, u = 1f - t;
        return y[i] * (1f + 2f * t) * u * u + y[i + 1] * t * t * (3f - 2f * t) + w * slope[i] * t * u * u - w * slope[i + 1] * t * t * u;
    }
}

/// <summary>
/// A detailed look of the eye: its shape and the functions that paint it.
/// The slow functions run once and fill tables; Eye only reads the tables in every frame.
/// Lengths are in halves of the eye width, (0, 0) is the iris centre and the middle of the screen, y goes up.
/// Every painted point gets a brightness (0..1, up to 1.3 for shine) and a position in the
/// colours of its part (0 is the first colour, 1 the last), so the user can recolour any look.
/// </summary>
abstract class Art
{
    public const int Angles = 1024, Rings = 96;              // iris table
    public const int BallW = 384, BallH = 192;               // table of the white, covers -1..1 of the eyeball
    public const int LashX = 2048, LashY = 48;               // lash tables

    // shape
    public float FitW = 0.37f, FitH = 0.68f;                 // half width of the eye as a part of the screen width and height
    public float Left = -1f, Right = 1f;                     // corners
    public float Ball = 1.12f, Iris = 0.40f;                 // radius of the eyeball and of the iris
    public float GazeX = 0.85f, GazeY = 0.9f, Lift = 0.25f;  // how far the eye turns, how much the lid follows
    public float Pupil = 0.40f, PupilGrow = 0.12f;
    protected Curve upper, lower;

    // light
    public float WhiteLow = 0.05f, WhiteHigh = 0.42f;        // brightness of the white at the edge and in the middle
    public float ShadeUp = 0.17f, ShadeLow = 0.07f;          // depth of the shadows of the lids on the eyeball
    public float Caustic = 0.35f;                            // light gathered on the side of the iris opposite to the lamp
    public float Limb = 0.25f;                               // width of the shadow around the iris
    public Glint[] Glints = { };

    // moving parts of the skin
    public float Edge = 0.03f;                               // soft dark line on the edge of the upper lid
    public float Rim = 0f, RimWidth = 0.03f;                 // wet edge of the lower lid
    public float LashUp = 0f, LashLow = 0f, LashLight = 0.6f;

    public float[] IrisLight, IrisHue, White, UpperLash, LowerLash;

    protected abstract void PaintIris(float r, float a, out float light, out float hue);
    protected virtual float PaintWhite(float x, float y) { return 1f; }
    /// <summary>Skin at a point, also under the open lids: it shows when they close.</summary>
    public abstract void PaintSkin(float x, float y, out float light, out float hue);
    protected virtual void PaintLashes() { }

    public float Upper(float x) { return upper.At(x); }
    public float Lower(float x) { return lower.At(x); }

    static Art last;                                         // only one is kept: the tables take 2 MB
    static Look lastLook;

    /// <summary>Returns null for the classic look, which is drawn in its own way.</summary>
    public static Art Of(Look look)
    {
        if (look == Look.Classic) return null;
        if (last != null && lastLook == look) return last;
        Art art = look == Look.Galaxy ? new GalaxyArt() : new HumanArt();
        art.Fill();
        lastLook = look;
        return last = art;
    }

    void Fill()
    {
        IrisLight = new float[Angles * Rings];
        IrisHue = new float[Angles * Rings];
        for (int r = 0; r < Rings; r++)
            for (int a = 0; a < Angles; a++)
            {
                float light, hue;
                PaintIris((r + 0.5f) / Rings, a / (float)Angles, out light, out hue);
                IrisLight[r * Angles + a] = Math.Max(0f, light);
                IrisHue[r * Angles + a] = Clamp(hue);
            }
        White = new float[BallW * BallH];
        for (int j = 0; j < BallH; j++)
            for (int i = 0; i < BallW; i++)
                White[j * BallW + i] = PaintWhite(2f * i / BallW - 1f, 2f * j / BallH - 1f);
        UpperLash = new float[LashX * LashY];
        LowerLash = new float[LashX * LashY];
        PaintLashes();
    }

    /// <summary>One hair in a lash table: it leans, bends and gets thinner towards the tip.</summary>
    /// <param name="length">0..1 of the longest lash</param>
    protected void Hair(float[] map, float x, float length, float lean, float bend, float width)
    {
        float unit = LashX / (Right - Left);
        for (int j = 0; j < LashY; j++)
        {
            float t = (j + 0.5f) / LashY;
            if (t > length) return;
            float centre = (x + lean * t + bend * t * t - Left) * unit;
            float half = width * (float)Math.Pow(1f - t / length, 0.7) * unit, soft = 0.003f * unit;
            for (int i = Math.Max(0, (int)(centre - half - soft)); i <= centre + half + soft && i < LashX; i++)
            {
                float v = Clamp((half - Math.Abs(i - centre)) / soft + 0.6f) * (1f - 0.55f * t / length);
                if (v > map[j * LashX + i]) map[j * LashX + i] = v;
            }
        }
    }

    // ---------- tools for the painters ----------

    protected const float Turn = 6.2831853f;

    protected static float Clamp(float v) { return v < 0f ? 0f : v > 1f ? 1f : v; }
    protected static float Mix(float a, float b, float t) { return a + (b - a) * t; }
    protected static float Exp(float v) { return (float)Math.Exp(v); }
    protected static float Sin(float v) { return (float)Math.Sin(v); }
    protected static float Root(float v) { return v <= 0f ? 0f : (float)Math.Sqrt(v); }

    /// <summary>0 below a, 1 above b, smooth between.</summary>
    protected static float Step(float a, float b, float v)
    {
        float t = Clamp((v - a) / (b - a));
        return t * t * (3f - 2f * t);
    }

    protected static float Bell(float v, float centre, float width)
    {
        float t = (v - centre) / width;
        return Exp(-t * t);
    }

    protected static float Frac(float v) { return v - (float)Math.Floor(v); }

    protected static float Hash(int x, int y)
    {
        uint h = unchecked((uint)(x * 374761393 + y * 668265263));
        h = unchecked((h ^ h >> 13) * 1274126177u);
        return ((h ^ h >> 16) & 0xFFFF) / 65535f;
    }

    /// <summary>Smooth noise 0..1. A period makes it repeat along x, which closes a ring without a seam.</summary>
    protected static float Noise(float x, float y, int period)
    {
        int i = (int)Math.Floor(x), j = (int)Math.Floor(y);
        float fx = x - i, fy = y - j;
        fx = fx * fx * (3f - 2f * fx);
        fy = fy * fy * (3f - 2f * fy);
        int k = i + 1;
        if (period > 0) { i = (i % period + period) % period; k = (k % period + period) % period; }
        return Mix(Mix(Hash(i, j), Hash(k, j), fx), Mix(Hash(i, j + 1), Hash(k, j + 1), fx), fy);
    }

    protected static float Cloud(float x, float y)
    {
        return 0.53f * Noise(x, y, 0) + 0.29f * Noise(x * 2.1f + 5f, y * 2.1f, 0) + 0.18f * Noise(x * 4.3f, y * 4.3f + 9f, 0);
    }

    float[] outline;                                         // points of both lids, x and y in turn

    /// <summary>Distance from the edge of the open eye; negative inside.</summary>
    protected float Away(float x, float y)
    {
        const int Steps = 40;
        if (outline == null)
        {
            // denser at the corners, where the curves are steep
            outline = new float[4 * Steps + 2];
            for (int i = 0; i <= 2 * Steps; i++)
            {
                float px = (Left + Right) * 0.5f - (Right - Left) * 0.5f * (float)Math.Cos(Math.PI * i / Steps);
                outline[2 * i] = px;
                outline[2 * i + 1] = i <= Steps ? Upper(px) : Lower(px);
            }
        }
        float best = 1e9f;
        for (int i = 0; i < 4 * Steps; i += 2)
        {
            float ax = outline[i], ay = outline[i + 1], bx = outline[i + 2] - ax, by = outline[i + 3] - ay;
            float t = Clamp(((x - ax) * bx + (y - ay) * by) / (bx * bx + by * by + 1e-9f));
            float dx = x - ax - bx * t, dy = y - ay - by * t, d = dx * dx + dy * dy;
            if (d < best) best = d;
        }
        best = Root(best);
        return x > Left && x < Right && y < Upper(x) && y > Lower(x) ? -best : best;
    }

    /// <summary>Position between the corners, 0..1.</summary>
    protected float Along(float x) { return Clamp((x - Left) / (Right - Left)); }
}

/// <summary>Human eye in the dark: warm light from the left, cold from the right.</summary>
class HumanArt : Art
{
    public HumanArt()
    {
        FitW = 0.42f; FitH = 0.78f;
        Left = -0.93f; Right = 1.07f;
        Iris = 0.386f; Pupil = 0.33f; PupilGrow = 0.08f;
        upper = new Curve(-0.93f, -0.040f, -0.80f, 0.070f, -0.61f, 0.180f, -0.40f, 0.265f, -0.20f, 0.318f, 0f, 0.335f, 0.18f, 0.322f,
                          0.33f, 0.290f, 0.52f, 0.232f, 0.67f, 0.180f, 0.85f, 0.115f, 1.07f, 0.060f);
        lower = new Curve(-0.93f, -0.040f, -0.87f, -0.074f, -0.76f, -0.096f, -0.61f, -0.160f, -0.34f, -0.255f, 0f, -0.312f, 0.20f, -0.318f,
                          0.47f, -0.262f, 0.73f, -0.145f, 0.94f, -0.027f, 1.07f, 0.060f);
        WhiteLow = 0.14f; WhiteHigh = 0.54f; Limb = 0.13f; ShadeUp = 0.15f;
        Rim = 0.90f; RimWidth = 0.024f;
        LashUp = 0.30f; LashLow = 0.07f; LashLight = 0.40f; Caustic = 0.18f;
        Glints = new[]
        {
            new Glint(-0.125f, 0.105f, 0.046f, 0.036f, 0.74f, true), new Glint(-0.056f, 0.112f, 0.013f, 0.032f, 0.62f, false),
            new Glint(0.012f, 0.082f, 0.014f, 0.014f, 1.1f, false), new Glint(0.150f, -0.140f, 0.030f, 0.012f, 0.30f, false)
        };
    }

    protected override void PaintIris(float r, float a, out float light, out float hue)
    {
        float wave = a + 0.004f * Sin(r * 9f + a * 40f * Turn);
        float broad = Noise(wave * 96f, r * 1.1f, 96), fine = Noise(wave * 230f + 40f, r * 1.8f, 230);
        float fibre = Step(0.30f, 0.80f, 0.55f * broad + 0.45f * fine);
        float gaps = Step(0.20f, 0.62f, Noise(a * 38f, r * 1.1f + 5f, 38));

        // ragged amber crown around the pupil
        float edge = 0.06f + 0.30f * Noise(a * 34f, 2.5f, 34) + 0.20f * Noise(a * 120f, 7.5f, 120);
        float crown = 1f - Step(edge - 0.07f, edge + 0.09f, r);
        float flakes = Step(0.32f, 0.72f, 0.5f * Noise(a * 110f, r * 13f, 110) + 0.5f * Noise(a * 210f, r * 6f + 3f, 210));

        float cold = Math.Min(1.02f, (0.07f + 1.40f * fibre) * (0.16f + 0.98f * gaps) * (1f - 0.25f * r));
        float warm = Math.Min(1.04f, (0.12f + 1.15f * flakes) * (0.26f + 0.80f * gaps));
        light = Mix(cold, warm, crown);
        light *= 0.25f + 0.75f * Step(0f, 0.10f, r);
        light *= 1f - 0.97f * Step(0.72f, 0.97f, r);
        hue = Mix(0.50f + 0.45f * Step(0.35f, 1f, r) + 0.12f * (0.5f - fine), 0.22f * Noise(a * 60f, r * 7f, 60), crown);
    }

    protected override float PaintWhite(float x, float y)
    {
        float grain = 0.80f + 0.40f * Noise(x * 150f, y * 150f, 0);
        // thin vessels, denser towards the corners
        float path = Math.Abs(Cloud(x * 5f + 3f, y * 11f) - 0.5f), more = Step(0.35f, 0.95f, Math.Abs(x));
        return grain * (1f - 0.45f * more * (1f - Step(0f, 0.022f, path))) * (0.88f + 0.24f * Cloud(x * 4f, y * 4f));
    }

    public override void PaintSkin(float x, float y, out float light, out float hue)
    {
        float u = Upper(x), l = Lower(x), along = Along(x);
        float body = Clamp((u - l) / 0.62f), outside = Math.Max(0f, Math.Max(Left - x, x - Right));
        float grain = 0.6f * Noise(x * 105f, y * 105f, 0) + 0.4f * Noise(x * 48f, y * 48f + 8f, 0);
        float warm = 1f - 0.45f * Step(0.15f, 0.80f, along);              // the lamp is on the left

        // both folds run on past the corners and sink into the dark
        float crease = u + 0.020f + 0.100f * Root(body) - outside * 0.25f, k = y - crease;
        if (outside > 0f ? y > (u + l) * 0.5f || k > -0.10f : y > l)
        {
            float t = Clamp((y - u) / Math.Max(0.02f, crease - u));
            float lid = Mix(0.22f, 0.50f, t) * (0.65f + 0.35f * warm);
            float ridge = (0.90f * Exp(-Math.Max(0f, k - 0.012f) / 0.030f) + 0.12f * Exp(-Math.Max(0f, k) / 0.14f)) * warm;
            light = Mix(lid, ridge, Step(-0.004f, 0.018f, k));
            light *= 1f - 0.93f * Bell(k, 0f, 0.013f);
        }
        else
        {
            float b = l - outside * 0.10f - y, groove = 0.075f + 0.030f * (1f - along);
            light = (0.34f * Bell(b, 0.036f, 0.030f) + 0.13f * Exp(-Math.Max(0f, b - groove) / 0.10f)) * (0.75f + 0.25f * warm);
            light *= 1f - 0.75f * Bell(b, groove, 0.014f);
        }
        light *= (0.45f + 1.10f * grain) * Exp(-outside / 0.10f);
        hue = along + 0.10f * (grain - 0.5f);
    }

    protected override void PaintLashes()
    {
        Random rnd = new Random(5);
        for (int i = 0; i < 84; i++)
        {
            // long lashes stand at the outer corner, the inner half has only short thin ones
            float s = (i + (float)rnd.NextDouble()) / 84f, x = Mix(Left + 0.10f, Right - 0.10f, s), far = Step(0.40f, 0.85f, s);
            float length = Mix(0.16f, 0.95f, far) * (0.60f + 0.40f * (float)rnd.NextDouble()) * Step(0f, 0.15f, s);
            Hair(UpperLash, x, length, Mix(-0.06f, 0.16f, s) + 0.05f * (float)(rnd.NextDouble() - 0.5), Mix(-0.02f, 0.10f, s), 0.0030f);
        }
        for (int i = 0; i < 50; i++)
        {
            float s = (i + (float)rnd.NextDouble()) / 50f, x = Mix(Left + 0.30f, Right - 0.05f, s);
            Hair(LowerLash, x, 0.45f + 0.55f * (float)rnd.NextDouble(), Mix(-0.02f, 0.05f, s), 0.02f, 0.0028f);
        }
    }
}

/// <summary>A spiral galaxy instead of the iris and stars around it.</summary>
sealed class GalaxyArt : HumanArt
{
    public GalaxyArt()
    {
        Iris = 0.42f; Pupil = 0.20f; PupilGrow = 0.10f;
        WhiteLow = 0.05f; WhiteHigh = 0.55f; Caustic = 0f;
        Rim = 0.70f; LashLight = 0.60f;
        Glints = new[] { new Glint(-0.15f, 0.14f, 0.024f, 0.024f, 1.2f, false), new Glint(-0.15f, 0.14f, 0.070f, 0.0055f, 0.9f, false), new Glint(-0.15f, 0.14f, 0.0045f, 0.085f, 0.9f, false) };
    }

    /// <summary>Points of light of different brightness, about one in every few squares.</summary>
    static float Stars(float x, float y, float density, float size)
    {
        int i = (int)Math.Floor(x), j = (int)Math.Floor(y);
        float h = Hash(i + 211, j + 97);
        if (h > density) return 0f;
        float dx = x - i - 0.3f - 0.4f * Hash(i, j + 5), dy = y - j - 0.3f - 0.4f * Hash(i + 5, j);
        return Exp(-(dx * dx + dy * dy) / (size * size)) * (0.35f + 0.95f * h / density);
    }

    protected override void PaintIris(float r, float a, out float light, out float hue)
    {
        float x = (0.22f + r) * (float)Math.Cos(a * Turn), y = (0.22f + r) * Sin(a * Turn);
        float dust = Cloud(x * 6f + 20f, y * 6f + 20f), fine = Cloud(x * 17f + 40f, y * 17f);
        float arm = 0.5f + 0.5f * (float)Math.Cos(Turn * (2f * a - 0.95f * (float)Math.Log(r + 0.10f) + 0.35f * (dust - 0.5f)));
        arm = (float)Math.Pow(arm, 1.8);
        light = 0.07f + 1.05f * arm * (0.25f + 0.95f * Step(0.30f, 0.72f, 0.6f * dust + 0.4f * fine)) * (1.05f - 0.55f * r);
        light += 0.85f * Exp(-r / 0.09f) + 1.2f * Stars(x * 24f + 60f, y * 24f + 60f, 0.22f, 0.16f);
        light *= 1f - 0.97f * Step(0.80f, 1f, r);
        hue = 0.95f * r + 0.35f * (0.5f - dust) + 0.12f * (1f - arm);
    }

    protected override float PaintWhite(float x, float y)
    {
        return 0.12f + 0.50f * Step(0.42f, 0.80f, Cloud(x * 4f, y * 5f + 30f)) * Cloud(x * 14f, y * 14f) + 2.0f * Stars(x * 26f, y * 26f, 0.30f, 0.15f);
    }

    public override void PaintSkin(float x, float y, out float light, out float hue)
    {
        base.PaintSkin(x, y, out light, out hue);
        float d = Math.Max(0f, Away(x, y)), cloud = Step(0.45f, 0.85f, Cloud(x * 2.2f + 10f, y * 2.8f + 10f)) * Cloud(x * 9f, y * 9f + 4f);
        float veil = 0.42f * cloud * Exp(-d / 0.55f), stars = Stars(x * 15f, y * 15f, 0.20f, 0.10f) * Step(0.10f, 0.25f, d);
        float edge = 1f - Step(0.8f, 1.9f, x * x * 0.55f + y * y * 1.9f);
        light = 0.85f * light + (veil + 0.75f * stars) * edge;
    }
}
