// Minimal stand-in for the original TURZX UsbMonitor (usb_hid) types.
// .NET BinaryFormatter stores field names in the stream, so a class with the same
// namespace / type names / field layout lets us deserialize the original
// `config\*.data` theme files without the original executable.
//
// Compiled to usb_hid.dll (the stream references assembly "usb_hid").

using System;
using System.Collections.Generic;
using System.Drawing;

namespace usb_hid
{
    [Serializable]
    public class FontConfig
    {
        public string name { get; set; }
        public int size { get; set; }
        public Color color { get; set; }
        public int offsetX { get; set; }
        public int offsetY { get; set; }
        public int interval { get; set; }
        public int W { get; set; }
        public int H { get; set; }
    }

    [Serializable]
    public class TItem
    {
        // public fields in the original
        public string valueStr;
        public string lastValueStr;

        public bool enabled { get; set; }
        public bool isLongStr { get; set; }
        public string itemName { get; set; }
        public int strLen { get; set; }
        public string cnName { get; set; }
        public int posX { get; set; }
        public int posY { get; set; }
        public int flashDataOffset { get; set; }
        public FontConfig fontType { get; set; }
        public int intervalAll { get; set; }
    }

    [Serializable]
    public class StatuBar : TItem
    {
        public int displayLen { get; set; }
        public int curLen { get; set; }
        public int stepWidth { get; set; }
        public int length { get; set; }
        public int height { get; set; }
        public byte[] frontData { get; set; }
        public byte[] backData { get; set; }
        public byte[] backFullData { get; set; }
        public byte[][] backImgData { get; set; }
        public Color backColor { get; set; }
        public Color frontColor { get; set; }
        public DateTime lastTime { get; set; }
    }

    [Serializable]
    public class ArchBar : TItem
    {
        public int startPer { get; set; }
        public bool useInternal { get; set; }
        public byte offsetX { get; set; }
        public byte offsetY { get; set; }
        public int archR { get; set; }
        public float archWidth { get; set; }
        public int barType { get; set; }
        public int curPer { get; set; }
        public int displayPer { get; set; }
        public Color backArchColor { get; set; }
        public Color frontArchColor { get; set; }
        public int dataLen { get; set; }
        public byte[] dataLenArray { get; set; }
        public byte[] archData { get; set; }
        public int curFlashPos { get; set; }
    }

    [Serializable]
    public class TGroup
    {
        public bool enabled { get; set; }
        public string groupName { get; set; }
        public Bitmap backImg { get; set; }
        public int baseX { get; set; }
        public int baseY { get; set; }
        public List<TItem> itemList { get; set; }
    }

    [Serializable]
    public class ScreenTip
    {
        public string content { get; set; }
        public string tag { get; set; }
        public int size { get; set; }
        public int length { get; set; }
        public Font font { get; set; }
        public Color color { get; set; }
        public int posX { get; set; }
        public int posY { get; set; }
        public int W { get; set; }
        public int H { get; set; }
    }

    [Serializable]
    public class ThemeConfig
    {
        public bool isLanscape { get; set; }
        public int deviceIndex { get; set; }
        public List<ScreenTip> tipList { get; set; }
        public List<TGroup> groupList { get; set; }
        public List<StatuBar> barList { get; set; }
        public List<ArchBar> archList { get; set; }
        public Bitmap osdImg { get; set; }
        public Bitmap backImg { get; set; }
        public Bitmap osdWithFontBack { get; set; }
        public bool enbaleOsdWithFontBack { get; set; }
        public bool useOsdWithFontBack { get; set; }
        public bool needRereshArch { get; set; }
        public string name { get; set; }
        public int userInfoCnt { get; set; }
        public int barType { get; set; }
        public int barFrontIndex { get; set; }
        public int barBackIndex { get; set; }
        public Color barFrontColor { get; set; }
        public Color barBackColor { get; set; }
    }
}
