// themedump: convert an original TURZX UsbMonitor theme (.data, .NET BinaryFormatter
// serialized usb_hid.ThemeConfig) into the deskhud `theme.json` + img_N.png layout.
//
// Usage:  themedump.exe <theme.data> <themes-out-dir>
// Writes: <themes-out-dir>/<file-base-name>/theme.json + img_*.png
//         and appends the theme name to <themes-out-dir>/index.json (if it exists or not).

using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Runtime.Serialization.Formatters.Binary;
using System.Text;
using System.Web.Script.Serialization;
using usb_hid;

class Program
{
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    static StringBuilder sb;
    static string outDir;
    static int imgSeq;

    static void Main(string[] args)
    {
        if (args.Length < 2)
        {
            Console.WriteLine("usage: themedump <theme.data> <themes-out-dir>");
            Environment.Exit(2);
        }
        string inFile = Path.GetFullPath(args[0]);
        string outRoot = Path.GetFullPath(args[1]);
        string baseName = Path.GetFileNameWithoutExtension(inFile);
        outDir = Path.Combine(outRoot, baseName);
        Directory.CreateDirectory(outDir);

        ThemeConfig tc;
        try
        {
            var bf = new BinaryFormatter();
            using (var fs = File.OpenRead(inFile))
            {
                tc = (ThemeConfig)bf.Deserialize(fs);
            }
        }
        catch (Exception ex)
        {
            Console.WriteLine("deserialize failed: " + ex.Message);
            Environment.Exit(1);
            return;
        }

        sb = new StringBuilder();
        imgSeq = 0;
        sb.Append("{\n");
        AppendStr("name", string.IsNullOrEmpty(tc.name) ? baseName : tc.name); sb.Append(",\n");
        AppendBool("isLanscape", tc.isLanscape); sb.Append(",\n");
        AppendInt("deviceIndex", tc.deviceIndex); sb.Append(",\n");
        AppendInt("userInfoCnt", tc.userInfoCnt); sb.Append(",\n");
        AppendInt("barType", tc.barType); sb.Append(",\n");
        AppendInt("barFrontIndex", tc.barFrontIndex); sb.Append(",\n");
        AppendInt("barBackIndex", tc.barBackIndex); sb.Append(",\n");
        AppendColor("barFrontColor", tc.barFrontColor); sb.Append(",\n");
        AppendColor("barBackColor", tc.barBackColor); sb.Append(",\n");
        AppendBool("enbaleOsdWithFontBack", tc.enbaleOsdWithFontBack); sb.Append(",\n");
        AppendBool("useOsdWithFontBack", tc.useOsdWithFontBack); sb.Append(",\n");
        AppendBool("needRereshArch", tc.needRereshArch); sb.Append(",\n");
        AppendBitmap("osdImg", tc.osdImg); sb.Append(",\n");
        AppendBitmap("backImg", tc.backImg); sb.Append(",\n");
        AppendBitmap("osdWithFontBack", tc.osdWithFontBack); sb.Append(",\n");
        sb.Append("\"tipList\": [],\n");

        // groupList
        sb.Append("\"groupList\": [");
        if (tc.groupList != null)
        {
            for (int i = 0; i < tc.groupList.Count; i++)
            {
                var g = tc.groupList[i];
                if (i > 0) sb.Append(",");
                sb.Append("\n  {");
                AppendBool("enabled", g.enabled); sb.Append(", ");
                AppendStr("groupName", g.groupName); sb.Append(", ");
                AppendBitmap("backImg", g.backImg); sb.Append(", ");
                AppendInt("baseX", g.baseX); sb.Append(", ");
                AppendInt("baseY", g.baseY); sb.Append(", ");
                sb.Append("\"itemList\": [");
                if (g.itemList != null)
                {
                    for (int j = 0; j < g.itemList.Count; j++)
                    {
                        if (j > 0) sb.Append(",");
                        sb.Append("\n    ");
                        AppendItem(g.itemList[j]);
                    }
                }
                sb.Append("]}");
            }
        }
        sb.Append("\n],\n");

        // barList
        sb.Append("\"barList\": [");
        if (tc.barList != null)
        {
            for (int i = 0; i < tc.barList.Count; i++)
            {
                var b = tc.barList[i];
                if (i > 0) sb.Append(",");
                sb.Append("\n  {");
                AppendItemsFields(b); sb.Append(", ");
                AppendInt("displayLen", b.displayLen); sb.Append(", ");
                AppendInt("curLen", b.curLen); sb.Append(", ");
                AppendInt("stepWidth", b.stepWidth); sb.Append(", ");
                AppendInt("length", b.length); sb.Append(", ");
                AppendInt("height", b.height); sb.Append(", ");
                AppendBytes("frontData", b.frontData); sb.Append(", ");
                AppendBytes("backData", b.backData); sb.Append(", ");
                sb.Append("\"backImgData\": ");
                if (b.backImgData == null) sb.Append("null");
                else
                {
                    sb.Append("[");
                    for (int k = 0; k < b.backImgData.Length; k++)
                    {
                        if (k > 0) sb.Append(",");
                        sb.Append(B64Json(b.backImgData[k]));
                    }
                    sb.Append("]");
                }
                sb.Append(", ");
                AppendColor("backColor", b.backColor); sb.Append(", ");
                AppendColor("frontColor", b.frontColor);
                sb.Append("}");
            }
        }
        sb.Append("\n],\n");

        // archList
        sb.Append("\"archList\": [");
        if (tc.archList != null)
        {
            for (int i = 0; i < tc.archList.Count; i++)
            {
                var a = tc.archList[i];
                if (i > 0) sb.Append(",");
                sb.Append("\n  {");
                AppendItemsFields(a); sb.Append(", ");
                AppendInt("startPer", a.startPer); sb.Append(", ");
                AppendBool("useInternal", a.useInternal); sb.Append(", ");
                AppendInt("offsetX", a.offsetX); sb.Append(", ");
                AppendInt("offsetY", a.offsetY); sb.Append(", ");
                AppendInt("archR", a.archR); sb.Append(", ");
                sb.Append("\"archWidth\": " + a.archWidth.ToString("R", Inv)); sb.Append(", ");
                AppendInt("barType", a.barType); sb.Append(", ");
                AppendInt("curPer", a.curPer); sb.Append(", ");
                AppendInt("displayPer", a.displayPer); sb.Append(", ");
                AppendColor("backArchColor", a.backArchColor); sb.Append(", ");
                AppendColor("frontArchColor", a.frontArchColor); sb.Append(", ");
                AppendInt("dataLen", a.dataLen); sb.Append(", ");
                AppendBytes("dataLenArray", a.dataLenArray); sb.Append(", ");
                AppendBytes("archData", a.archData); sb.Append(", ");
                AppendInt("curFlashPos", a.curFlashPos);
                sb.Append("}");
            }
        }
        sb.Append("\n]\n}\n");

        File.WriteAllText(Path.Combine(outDir, "theme.json"), sb.ToString(), new UTF8Encoding(false));

        // add to index.json (JSON array of theme names)
        string idxPath = Path.Combine(outRoot, "index.json");
        try
        {
            var ser = new JavaScriptSerializer();
            List<object> idx = new List<object>();
            if (File.Exists(idxPath))
            {
                string txt = File.ReadAllText(idxPath).TrimStart('\uFEFF');
                var parsed = ser.DeserializeObject(txt) as object[];
                if (parsed != null) idx.AddRange(parsed);
            }
            if (!idx.Contains(baseName))
            {
                idx.Add(baseName);
                File.WriteAllText(idxPath, ser.Serialize(idx), new UTF8Encoding(false));
            }
        }
        catch (Exception ex)
        {
            Console.WriteLine("index.json update skipped: " + ex.Message);
        }
        Console.WriteLine("ok: " + outDir + " (" + imgSeq + " images)");
    }

    // ---- JSON helpers ----

    static void AppendStr(string key, string v)
    {
        sb.Append("\"").Append(key).Append("\": ");
        if (v == null) sb.Append("null"); else sb.Append(J(v));
    }

    static void AppendBool(string key, bool v)
    {
        sb.Append("\"").Append(key).Append("\": ").Append(v ? "true" : "false");
    }

    static void AppendInt(string key, int v)
    {
        sb.Append("\"").Append(key).Append("\": ").Append(v.ToString(Inv));
    }

    static void AppendColor(string key, Color c)
    {
        sb.Append("\"").Append(key).Append("\": [").Append(c.R.ToString(Inv)).Append(",")
            .Append(c.G.ToString(Inv)).Append(",").Append(c.B.ToString(Inv)).Append(",")
            .Append(c.A.ToString(Inv)).Append("]");
    }

    static void AppendBytes(string key, byte[] b)
    {
        sb.Append("\"").Append(key).Append("\": ");
        if (b == null) sb.Append("null"); else sb.Append(J(Convert.ToBase64String(b)));
    }

    static string B64Json(byte[] b)
    {
        if (b == null) return "null";
        return J(Convert.ToBase64String(b));
    }

    static void AppendBitmap(string key, Bitmap bmp)
    {
        sb.Append("\"").Append(key).Append("\": ");
        if (bmp == null)
        {
            sb.Append("null");
        }
        else
        {
            imgSeq++;
            string name = "img_" + imgSeq.ToString(Inv) + ".png";
            bmp.Save(Path.Combine(outDir, name), ImageFormat.Png);
            sb.Append(J(name));
        }
    }

    static void AppendFont(FontConfig f)
    {
        if (f == null)
        {
            sb.Append("null");
            return;
        }
        sb.Append("{");
        AppendStr("name", f.name); sb.Append(", ");
        AppendInt("size", f.size); sb.Append(", ");
        AppendColor("color", f.color); sb.Append(", ");
        AppendInt("offsetX", f.offsetX); sb.Append(", ");
        AppendInt("offsetY", f.offsetY); sb.Append(", ");
        AppendInt("interval", f.interval); sb.Append(", ");
        AppendInt("W", f.W); sb.Append(", ");
        AppendInt("H", f.H);
        sb.Append("}");
    }

    static void AppendItemsFields(TItem it)
    {
        AppendBool("enabled", it.enabled); sb.Append(", ");
        sb.Append("\"valueStr\": ");
        if (it.valueStr == null) sb.Append("null"); else sb.Append(J(it.valueStr));
        sb.Append(", ");
        AppendBool("isLongStr", it.isLongStr); sb.Append(", ");
        AppendStr("itemName", it.itemName); sb.Append(", ");
        AppendInt("strLen", it.strLen); sb.Append(", ");
        sb.Append("\"cnName\": ");
        if (it.cnName == null) sb.Append("null"); else sb.Append(J(it.cnName));
        sb.Append(", ");
        AppendInt("posX", it.posX); sb.Append(", ");
        AppendInt("posY", it.posY); sb.Append(", ");
        AppendInt("flashDataOffset", it.flashDataOffset); sb.Append(", ");
        AppendInt("intervalAll", it.intervalAll); sb.Append(", ");
        sb.Append("\"font\": ");
        AppendFont(it.fontType);
    }

    static void AppendItem(TItem it)
    {
        sb.Append("{");
        AppendItemsFields(it);
        sb.Append("}");
    }

    static string J(string s)
    {
        var b = new StringBuilder("\"");
        foreach (char c in s)
        {
            switch (c)
            {
                case '"': b.Append("\\\""); break;
                case '\\': b.Append("\\\\"); break;
                case '\b': b.Append("\\b"); break;
                case '\f': b.Append("\\f"); break;
                case '\n': b.Append("\\n"); break;
                case '\r': b.Append("\\r"); break;
                case '\t': b.Append("\\t"); break;
                default:
                    if (c < 0x20) b.Append("\\u").Append(((int)c).ToString("x4"));
                    else b.Append(c);
                    break;
            }
        }
        return b.Append("\"").ToString();
    }
}
