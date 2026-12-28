using System;
using System.Collections.Generic;
using System.Text;

/// <summary>
/// The selected eye with its colours and the background as a short text that people can send to each other:
/// "EYE1" and base32 letters. The text comes from strangers, so every value in it is checked.
/// </summary>
static class StyleCode
{
    const string Prefix = "EYE1", Letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    const int MaxInput = 10000, MaxLetters = 400;

    public static string Make(Settings s)
    {
        List<byte> data = new List<byte>();
        data.Add((byte)s.Look);
        AddColor(data, s.Background);
        foreach (PartStyle p in s.Parts)
        {
            // one byte: gradient, how it moves, number of colours; a plain colour needs nothing else
            data.Add((byte)(p.Gradient ? 0x80 | (int)p.Mode << 4 | p.Colors.Count : 0));
            if (!p.Gradient) { AddColor(data, p.Solid); continue; }
            data.Add((byte)p.Speed);
            foreach (int c in p.Colors) AddColor(data, c);
        }
        int sum = Sum(data, data.Count);
        data.Add((byte)(sum >> 8));
        data.Add((byte)sum);

        StringBuilder text = new StringBuilder(Prefix);
        int bits = 0, buffer = 0;
        foreach (byte b in data)
        {
            buffer = (buffer << 8 | b) & 0xFFFF;
            for (bits += 8; bits >= 5; bits -= 5) text.Append(Letters[buffer >> bits - 5 & 31]);
        }
        if (bits > 0) text.Append(Letters[buffer << 5 - bits & 31]);
        return text.ToString();
    }

    /// <summary>Finds a code anywhere in the text and applies it. A wrong code changes nothing.</summary>
    public static bool Apply(Settings s, string text)
    {
        if (string.IsNullOrEmpty(text)) return false;
        if (text.Length > MaxInput) text = text.Substring(0, MaxInput);
        text = text.ToUpperInvariant();
        for (int at = 0; (at = text.IndexOf(Prefix, at, StringComparison.Ordinal)) >= 0; at += Prefix.Length)
            if (Read(s, Decode(text, at + Prefix.Length))) return true;
        return false;
    }

    static List<byte> Decode(string text, int from)
    {
        List<byte> data = new List<byte>();
        int bits = 0, buffer = 0;
        for (int i = from; i < text.Length && i - from < MaxLetters; i++)
        {
            int v = Letters.IndexOf(text[i]);
            if (v < 0) break;
            buffer = (buffer << 5 | v) & 0xFFFF;
            bits += 5;
            if (bits < 8) continue;
            bits -= 8;
            data.Add((byte)(buffer >> bits));
        }
        return data;
    }

    static bool Read(Settings s, List<byte> data)
    {
        int end = data.Count - 2, at = 4;
        if (end < at || Sum(data, end) != (data[end] << 8 | data[end + 1])) return false;
        if (!Enum.IsDefined(typeof(Look), (int)data[0])) return false;

        PartStyle[] parts = Settings.Defaults((Look)data[0]);
        foreach (PartStyle p in parts)
        {
            if (at >= end) return false;
            int head = data[at++];
            p.Gradient = head >= 0x80;
            if (!p.Gradient)
            {
                if (head != 0 || at + 3 > end) return false;
                p.Solid = Color(data, at);
                at += 3;
                continue;
            }
            int mode = head >> 4 & 7, count = head & 15;
            if (!Enum.IsDefined(typeof(FlowMode), mode) || count < 1 || count > Settings.MaxColors || at + 1 + 3 * count > end) return false;
            p.Mode = (FlowMode)mode;
            p.Speed = Math.Max(1, Math.Min(10, (int)data[at++]));
            p.Colors.Clear();
            for (int i = 0; i < count; i++, at += 3) p.Colors.Add(Color(data, at));
        }
        if (at != end) return false;
        s.Look = (Look)data[0];
        s.Background = Color(data, 1);
        s.Parts = parts;
        return true;
    }

    static int Color(List<byte> data, int at) { return data[at] << 16 | data[at + 1] << 8 | data[at + 2]; }

    static void AddColor(List<byte> data, int rgb)
    {
        data.Add((byte)(rgb >> 16));
        data.Add((byte)(rgb >> 8));
        data.Add((byte)rgb);
    }

    /// <summary>Fletcher checksum: notices typos and lost letters.</summary>
    static int Sum(List<byte> data, int count)
    {
        int a = 1, b = 0;
        for (int i = 0; i < count; i++) { a = (a + data[i]) % 255; b = (b + a) % 255; }
        return b << 8 | a;
    }
}
