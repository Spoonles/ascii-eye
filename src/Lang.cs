using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;

/// <summary>
/// Interface texts. Every lang/xx.txt file is built into the exe as the resource "lang.xx".
/// English is the default and fills any text a translation is missing.
/// </summary>
static class Lang
{
    public const string Default = "en";
    const string Prefix = "lang.";

    static readonly Dictionary<string, string> english = Read(Default);
    static Dictionary<string, string> current = english;

    public static string T(string key)
    {
        string v;
        return current.TryGetValue(key, out v) || english.TryGetValue(key, out v) ? v : key;
    }

    /// <summary>Switches the language; an unknown code means English.</summary>
    public static void Use(string code)
    {
        current = Exists(code) ? Read(code) : english;
    }

    public static bool Exists(string code)
    {
        return Array.IndexOf(Assembly.GetExecutingAssembly().GetManifestResourceNames(), Prefix + code) >= 0;
    }

    /// <summary>Code and own name of every language: English first, the rest by name.</summary>
    public static List<KeyValuePair<string, string>> All()
    {
        List<KeyValuePair<string, string>> list = new List<KeyValuePair<string, string>>();
        foreach (string r in Assembly.GetExecutingAssembly().GetManifestResourceNames())
        {
            if (!r.StartsWith(Prefix, StringComparison.Ordinal)) continue;
            string code = r.Substring(Prefix.Length), name;
            list.Add(new KeyValuePair<string, string>(code, Read(code).TryGetValue("name", out name) ? name : code));
        }
        list.Sort(delegate(KeyValuePair<string, string> a, KeyValuePair<string, string> b)
        {
            if (a.Key == b.Key) return 0;
            if (a.Key == Default) return -1;
            if (b.Key == Default) return 1;
            return string.Compare(a.Value, b.Value, StringComparison.InvariantCultureIgnoreCase);
        });
        return list;
    }

    static Dictionary<string, string> Read(string code)
    {
        Dictionary<string, string> map = new Dictionary<string, string>();
        using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream(Prefix + code))
        using (StreamReader r = new StreamReader(s))
        {
            string line;
            while ((line = r.ReadLine()) != null)
            {
                int eq = line.IndexOf('=');
                if (eq > 0 && line[0] != '#') map[line.Substring(0, eq).Trim()] = line.Substring(eq + 1).Trim();
            }
        }
        return map;
    }
}
