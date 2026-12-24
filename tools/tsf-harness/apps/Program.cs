// Types with real key events (SendInput) into text fields this program owns: Chromium (WebView2: the engine of Edge and Chrome), WPF and WinForms.
// Windows picks the text service and hands it the keys, as in any app. Every key is sent only while this program's window is in front; otherwise the
// run is INTERRUPTED: neither passed nor failed, exit code 3. The same when somebody uses the keyboard meanwhile. What autokey itself does wrong is a
// FAIL, exit code 1. Fixed test text only. The user's input method is put back at the end. Build and run: apps/run.ps1.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;
using System.Windows.Forms.Integration;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

[ComImport, Guid("71c6e74c-0f28-11d8-a82a-00065b84435c"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IProfileMgr {
    void ActivateProfile(uint type, ushort lang, ref Guid clsid, ref Guid profile, IntPtr hkl, uint flags);
    void DeactivateProfile(uint type, ushort lang, ref Guid clsid, ref Guid profile, IntPtr hkl, uint flags);
    void GetProfile(uint type, ushort lang, ref Guid clsid, ref Guid profile, IntPtr hkl, out Profile p);
    void EnumProfiles(ushort lang, out IntPtr e);
    void ReleaseInputProcessor(ref Guid clsid, uint flags);
    void RegisterProfile();
    void UnregisterProfile();
    void GetActiveProfile(ref Guid category, out Profile p);
}
[StructLayout(LayoutKind.Sequential)]
struct Profile { public uint type; public ushort lang; public Guid clsid, profile, category; public IntPtr substitute; public uint caps; public IntPtr hkl; public uint flags; }

static class Native {
    [StructLayout(LayoutKind.Explicit, Size = 40)] public struct Input { [FieldOffset(0)] public uint type; [FieldOffset(8)] public ushort vk; [FieldOffset(10)] public ushort scan; [FieldOffset(12)] public uint flags; }
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int l, t, r, b; }
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint n, Input[] i, int size);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint vk, uint kind);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    public delegate bool Each(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumWindows(Each f, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}

/// The test cannot go on because of what is tested, or of the test itself: a failure.
class Stop : Exception { public Stop(string m) : base(m) { } }
/// The computer stood in the way: no result (docs/windows/release.md).
class Interrupted : Exception { public Interrupted(string m) : base(m) { } }

class Field {
    public string Name; public bool Password, /* the open word is drawn, not part of the text */ Hidden;
    public Func<Task> Focus, Clear; public Func<Task<string>> Text;
}

class Harness : Form {
    static readonly Guid Clsid = new Guid("ce257edd-b4af-4b81-8ece-17abb9130231"), ProfileId = new Guid("73d7f8c7-44c0-4ee5-93ee-97a35e169c5d");
    readonly WebView2 web = new WebView2 { Bounds = new Rectangle(10, 10, 860, 330) };
    readonly TextBox box = new TextBox { Bounds = new Rectangle(10, 350, 420, 30) };
    readonly RichTextBox rich = new RichTextBox { Bounds = new Rectangle(10, 390, 420, 50) };
    readonly System.Windows.Controls.TextBox wpf = new System.Windows.Controls.TextBox();
    readonly ElementHost host = new ElementHost { Bounds = new Rectangle(450, 350, 420, 40) };
    IProfileMgr mgr; readonly string shots; int bad, count; bool cut, listening, touched; static bool blink, firstRow, trace, modes, quick, leave, other; static string only, across, phone; static bool list;

    Harness(string shots) {
        this.shots = shots;
        Text = "autokey 瀏覽器測試（會自動關閉）"; Size = new Size(900, 560); StartPosition = FormStartPosition.Manual; Location = new Point(120, 120); TopMost = true;
        host.Child = wpf; Controls.Add(web); Controls.Add(box); Controls.Add(rich); Controls.Add(host);
        Load += async (s, e) => { try { await Run(); } catch (Interrupted x) { cut = true; Console.WriteLine("INTERRUPTED " + x.Message); } catch (Exception x) { count++; bad++; Console.WriteLine("FAIL  the test stopped: " + x.GetType().Name + ": " + x.Message); } await CloseBrowser(); Close(); };
    }

    static string ClassOf(IntPtr h) { var n = new StringBuilder(200); Native.GetClassName(h, n, 200); return n.ToString(); }
    static string ProcessOf(IntPtr h) { uint pid; Native.GetWindowThreadProcessId(h, out pid); try { return Process.GetProcessById((int)pid).ProcessName; } catch (Exception) { return "?"; } }
    /// Why no key may be sent now, or null; `ours`: a window of autokey or of this program took the front, which is a failure. Never a window's title.
    string Blocked(out bool ours) {
        ours = false; if (touched) return "somebody used the keyboard or the mouse";
        var h = Native.GetForegroundWindow(); if (h == IntPtr.Zero) { System.Threading.Thread.Sleep(50); h = Native.GetForegroundWindow(); } // none for a moment while the front changes
        if (h == Handle) return null; if (h == IntPtr.Zero) return "no window is in front: the screen is locked, or Windows asks for permission";
        uint pid; Native.GetWindowThreadProcessId(h, out pid); ours = pid == Process.GetCurrentProcess().Id || ClassOf(h).StartsWith("Shanjie");
        return ProcessOf(h) + " (" + ClassOf(h) + ") is in front";
    }
    void Front() { bool ours; var why = Blocked(out ours); if (why == null) return; if (ours) throw new Stop(why + ", and must not take it"); throw new Interrupted(why + "; no key was sent to it"); }

    [StructLayout(LayoutKind.Sequential)] struct RawDevice { public ushort page, usage; public uint flags; public IntPtr target; }
    [DllImport("user32.dll")] static extern bool RegisterRawInputDevices(RawDevice[] d, uint n, int size);
    [DllImport("user32.dll")] static extern uint GetRawInputData(IntPtr input, uint what, byte[] b, ref uint size, uint header);
    /// From now on a key from a real keyboard interrupts the run (and with `mouse` a real mouse). Only the header is read, which says that there was a
    /// key and not which one; keys that programs put in have no device.
    void Listen(bool mouse) {
        var d = new List<RawDevice> { new RawDevice { page = 1, usage = 6, flags = 0x100, target = Handle } }; if (mouse) d.Add(new RawDevice { page = 1, usage = 2, flags = 0x100, target = Handle });
        listening = RegisterRawInputDevices(d.ToArray(), (uint)d.Count, Marshal.SizeOf(typeof(RawDevice))); touched = false;
    }
    protected override void WndProc(ref Message m) {
        if (m.Msg == 0xFF && listening) { uint size = 24; var b = new byte[24]; if (GetRawInputData(m.LParam, 0x10000005, b, ref size, 24) == 24 && BitConverter.ToInt64(b, 8) != 0) touched = true; }
        string n = m.Msg == 6 ? "activate " + ((long)m.WParam & 0xFFFF) : m.Msg == 7 ? "set focus" : m.Msg == 8 ? "kill focus" : m.Msg == 0x15 ? "system colours" : m.Msg == 0x1A ? "setting change" : m.Msg == 0x31A ? "theme" : m.Msg == 0x31E ? "composition" : m.Msg == 0x2E0 ? "dpi" : m.Msg == 0x86 ? "ncactivate " + (long)m.WParam : m.Msg == 0x1C ? "activate app " + (long)m.WParam : m.Msg == 0x7E ? "display" : null;
        if (m.Msg == 7) n += " from " + ProcessOf(m.WParam) + ", " + (InSendMessageEx(IntPtr.Zero) != 0 ? "sent by another thread" : "by this thread") + ": " + string.Join(" < ", new StackTrace(1).GetFrames().Select(x => x.GetMethod()).Select(x => (x.DeclaringType == null ? "" : x.DeclaringType.Name + ".") + x.Name).Take(14).ToArray());
        if (n != null) Trail("this window: " + n);
        base.WndProc(ref m);
    }
    async Task Key(ushort vk, bool shift = false) {
        Front();
        if (shift) await Event(0x10, 0);
        await Event(vk, 0); await Event(vk, 2);
        if (shift) await Event(0x10, 2);
        await Task.Delay(35); // a fast typist
    }
    /// One key event, as a keyboard sends it: never in one batch, because programs that remap keys answer each event with events of their own.
    async Task Event(ushort vk, uint flags) {
        Front();
        var i = new Native.Input { type = 1, vk = vk, scan = (ushort)Native.MapVirtualKey(vk, 0), flags = flags };
        if (Native.SendInput(1, new[] { i }, Marshal.SizeOf(typeof(Native.Input))) != 1) throw new Interrupted("Windows refused the key");
        await Task.Delay(8);
    }
    [StructLayout(LayoutKind.Sequential)] struct LastInput { public uint size, time; }
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LastInput i);
    /// Waits until nobody has used the keyboard or the mouse for 20 seconds.
    static async Task Idle() {
        for (int n = 0; ; n++) {
            var i = new LastInput { size = 8 }; GetLastInputInfo(ref i);
            if (unchecked((uint)Environment.TickCount - i.time) > 20000) return;
            if (n == 600) throw new Interrupted("the computer is in use");
            await Task.Delay(1000);
        }
    }
    static ushort Vk(char c) {
        if (c >= 'a' && c <= 'z') return (ushort)(c - 32);
        if (c >= '0' && c <= '9') return c;
        switch (c) { case ' ': return 0x20; case '\t': return 9; case '\n': return 13; case '\'': return 0xDE; case '/': return 0xBF; case '.': return 0xBE; case ',': return 0xBC; case ';': return 0xBA; case '-': return 0xBD; }
        throw new Stop("no key for " + c);
    }
    async Task Type(string s) { foreach (var c in s) await Key(Vk(c)); }

    /// The text once it satisfies `want`, or whatever it is after 3 seconds.
    static async Task<string> Until(Field f, Func<string, bool> want) {
        var t = Stopwatch.StartNew(); string s;
        do { s = await f.Text(); if (want(s)) return s; await Task.Delay(15); } while (t.ElapsedMilliseconds < 3000);
        return s;
    }
    static bool Han(string s) { return s.Length > 0 && s.All(c => c >= 0x4E00 && c <= 0x9FFF); }
    static string Show(string s) { return "\"" + s.Replace("\r", "\\r").Replace("\n", "\\n") + "\""; }

    /// A check that is wrong while another window has the keyboard is no result.
    void Check(Field f, string name, bool ok, string got) { if (!ok) { bool ours; var why = Blocked(out ours); if (why != null && !ours) throw new Interrupted(why + " during \"" + name + "\""); } count++; if (!ok) bad++; Console.WriteLine((ok ? "ok    " : "FAIL  ") + f.Name + ": " + name + "  " + got); }

    /// The candidate window: a visible window that came up since `before`, in this program's or the browser's process.
    static Dictionary<IntPtr, Native.Rect> Windows() {
        var d = new Dictionary<IntPtr, Native.Rect>();
        Native.EnumWindows((h, l) => {
            Native.Rect r; var n = new StringBuilder(200);
            if (Native.IsWindowVisible(h) && Native.GetWindowRect(h, out r) && r.r - r.l > 40 && r.b - r.t > 15) { Native.GetClassName(h, n, 200); if (n.ToString().StartsWith("Shanjie") && n.ToString().EndsWith("Candidate")) d[h] = r; }
            return true;
        }, IntPtr.Zero);
        return d;
    }
    static async Task<Native.Rect?> Candidates(bool want, int ms = 1500) {
        var t = Stopwatch.StartNew();
        while (t.ElapsedMilliseconds < ms) { var w = Windows(); if (w.Count > 0 == want) return want ? w.Values.First() : (Native.Rect?)null; await Task.Delay(15); }
        var last = Windows(); return last.Count > 0 ? last.Values.First() : (Native.Rect?)null;
    }
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int what, out int value, int size);
    [StructLayout(LayoutKind.Sequential)] struct Contrast { public int size, flags; public IntPtr scheme; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfo(uint what, int n, ref Contrast c, uint flags);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode)] static extern int RegQueryInfoKey(Microsoft.Win32.SafeHandles.SafeRegistryHandle k, IntPtr a, IntPtr b, IntPtr c, IntPtr d, IntPtr e, IntPtr f, IntPtr g, IntPtr h, IntPtr i, IntPtr j, out long written);
    static string Theme() {
        var c = new Contrast { size = Marshal.SizeOf(typeof(Contrast)) }; SystemParametersInfo(0x42, c.size, ref c, 0); long t = 0;
        using (var k = Microsoft.Win32.Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes")) if (k != null) RegQueryInfoKey(k.Handle, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, out t);
        return "contrast theme " + ((c.flags & 1) != 0 ? "on" : "off") + ", theme changed " + (t == 0 ? "?" : ((int)(DateTime.UtcNow - DateTime.FromFileTimeUtc(t)).TotalSeconds).ToString()) + " s ago";
    }
    delegate void WinEvent(IntPtr hook, uint what, IntPtr h, int obj, int child, uint thread, uint time);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint from, uint to, IntPtr module, WinEvent f, uint pid, uint thread, uint flags);
    static readonly List<string> trail = new List<string>(); static readonly Stopwatch clock = Stopwatch.StartNew(); static WinEvent keep;
    static void Trail(string what) { lock (trail) { trail.Add((clock.ElapsedMilliseconds + " " + what)); if (trail.Count > 40) trail.RemoveAt(0); } }
    /// Writes down when candidate windows are shown and hidden and where the focus and the front go: the order tells what hid one.
    static void Watch() {
        keep = (hook, what, h, obj, child, thread, time) => {
            var n = ClassOf(h); bool ours = n.StartsWith("Shanjie"); long late = unchecked((uint)Environment.TickCount - time); var ago = late > 30 ? " (" + late + " ms ago)" : "";
            if (what == 3) Trail("front " + ProcessOf(h) + " " + n + ago); else if (what == 0x8005) Trail("focus " + ProcessOf(h) + " " + n + ago);
            else if (n.EndsWith("Candidate") && ours && obj == 0 || ours && what >= 0x8027) Trail((what == 0x8002 ? "shown" : what == 0x8003 ? "hidden" : what == 0x8027 ? "said shown" : what == 0x8028 ? "said hidden" : "said changed") + " " + ProcessOf(h) + ago);
        };
        SetWinEventHook(3, 3, IntPtr.Zero, keep, 0, 0, 0); SetWinEventHook(0x8002, 0x8005, IntPtr.Zero, keep, 0, 0, 0); SetWinEventHook(0x8027, 0x8029, IntPtr.Zero, keep, 0, 0, 0);
        Microsoft.Win32.SystemEvents.UserPreferenceChanged += (s, e) => Trail("setting changed: " + e.Category);
    }
    /// `--first-row`: only the first candidate window of a new browser; a failure of --phone that comes now and then is found with many of these.
    async Task FirstRow(Field f) {
        await f.Focus(); await Reset(f); Trail("key a"); await Type("a"); var s = await Until(f, x => x != ""); Trail("the page has " + (s == "ㄇ" ? "the symbol" : "something else"));
        if (s != "ㄇ") { Check(f, "Zhuyin on the first key", false, Show(s) + " " + Look()); return; }
        var w = await Row(f, "the first one"); if (w != null) { await Task.Delay(400); var still = Window1(); Check(f, "the first candidate window comes and stays", still != null, still == null ? Look() : At(w)); lock (trail) Console.WriteLine("note  before: " + string.Join(" | ", trail.ToArray())); }
        await Reset(f);
    }

    [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr h); [DllImport("user32.dll")] static extern uint InSendMessageEx(IntPtr r);
    /// `--focus-blink`: the focus leaves the field for a moment and comes back while a word is open. The browser then ends the word itself, and so do the
    /// other fields: what was typed stays as text. The candidate window must be there exactly when the word is still open, and the next key must work.
    async Task Blink(Field f) {
        bool page = f.Name.StartsWith("Chromium");
        await f.Focus(); await Reset(f); await Type("a"); await Until(f, x => x == "ㄇ"); if (await Row(f, "before the focus moves") == null) return;
        Trail("focus away"); SetFocus(Handle); await Task.Delay(15); if (page) web.Focus(); else await f.Focus(); Trail("focus back");
        await Task.Delay(600); bool shown = Window1() != null; var told = page ? await Lost() ? "the page says the word ended" : "the page says the word is open" : "no page to ask";
        await Type("w"); bool next = await Candidates(true) != null; var both = await f.Text(); await Type(" "); await Until(f, x => Han(x.Replace("ㄇ", ""))); var made = await f.Text();
        bool ended = made == "ㄇ他", open = made == "每天"; // two keys of one word, or a new word after the text that stayed
        Check(f, "focus away for a moment: a window exactly when the word is open", (ended || open) && shown == open && (!page || await Lost() == false && told.EndsWith("ended") == ended), "window " + shown + ", word " + (ended ? "ended" : open ? "open" : "?") + ", " + told);
        Check(f, "focus away for a moment: nothing lost, and the next key opens the window", next && both == "ㄇㄊ", Show(both) + " then " + Show(made) + (next ? "" : " " + Look()));
        await Reset(f);
    }
    /// Did the page's word end because the focus left the field, with no key since?
    async Task<bool> Lost() { return await Js("window.lost===1") == "true"; }

    /// Is there no candidate window, or did this program not see it? Everything that could tell why, without any text.
    static string Look() {
        var all = new List<string>(); bool shown = false, made = false;
        Native.EnumWindows((h, l) => {
            var n = ClassOf(h); if (!n.StartsWith("Shanjie")) return true; Native.Rect r; Native.GetWindowRect(h, out r); int cloaked; DwmGetWindowAttribute(h, 14, out cloaked, 4); bool v = Native.IsWindowVisible(h);
            if (n.EndsWith("Candidate")) { made = true; shown |= v; } all.Add(n + " of " + ProcessOf(h) + (v ? " visible" : " hidden") + (cloaked != 0 ? " cloaked" : "") + " " + At(r)); return true;
        }, IntPtr.Zero);
        var front = Native.GetForegroundWindow(); var hosts = Process.GetProcessesByName("shanjie-host").Select(p => { try { return (int)(DateTime.Now - p.StartTime).TotalSeconds + " s old"; } catch (Exception) { return "?"; } });
        return (shown ? "THE TEST MISSED IT: a candidate window is visible" : made ? "the candidate window exists and is hidden" : "no candidate window was made") + "; windows [" + string.Join("; ", all) + "], in front " + ProcessOf(front) + " (" + ClassOf(front) + "), host [" + string.Join(", ", hosts) + "], " + Theme() + ", now " + clock.ElapsedMilliseconds + ", before: " + string.Join(" | ", trail.ToArray());
    }
    /// The candidate window once it is shown, stands still and is as `want` says; null, and a failure with everything that could tell why, when it is
    /// not so in time. Whether it comes later is written down and stays a failure.
    async Task<Native.Rect?> Row(Field f, string step, Func<Native.Rect, bool> want = null) {
        var t = Stopwatch.StartNew(); Native.Rect? last = null; long since = 0;
        while (t.ElapsedMilliseconds < 1650) {
            var w = Window1(); if (w != null && want != null && !want(w.Value)) w = null;
            if (!Same(w, last)) { last = w; since = t.ElapsedMilliseconds; } else if (w != null && t.ElapsedMilliseconds - since >= 100) return w;
            await Task.Delay(15);
        }
        var why = Look(); string text = await f.Text(); bool later = false; while (t.ElapsedMilliseconds < 5000 && !later) { var w = Window1(); later = w != null && (want == null || want(w.Value)); await Task.Delay(15); }
        // The browser moved the focus itself and ended the word: a window would be wrong now, and there is no result. Not so when autokey took the focus.
        bool took; lock (trail) took = trail.Any(x => x.Contains(" focus ") && x.Contains("Shanjie"));
        if (f.Name.StartsWith("Chromium") && !took && Window1() == null && await Lost()) throw new Interrupted("the focus left the field and came back, and the browser ended the word (" + step + "); before: " + why.Substring(why.IndexOf("before: ") + 8));
        Check(f, "the candidate window, " + step, false, why + ", the field is " + (text != "" ? "not " : "") + "empty, " + (later ? "it came after " + t.ElapsedMilliseconds + " ms" : "it did not come in 5 s")); return null;
    }
    void Shot(string name) {
        if (shots == null) return;
        Front();
        using (var b = new Bitmap(Width, Height + 160)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(Left, Top, 0, 0, new Size(Width, Height)); b.Save(Path.Combine(shots, name + ".png")); }
    }

    /// Nothing open, then nothing in the field. Esc alone does nothing in any of these fields.
    async Task Reset(Field f) { for (int i = 0; i < 3 && (await Candidates(false, 60) != null || i == 0); i++) await Key(0x1B); await f.Clear(); }

    /// `--quick`: right after an upgrade, does the first program that is opened take Zhuyin, and which text service did it load? No wait for idle.
    async Task Quick(Field f) {
        await f.Focus(); await Reset(f);
        var t = Stopwatch.StartNew(); string s; int tries = 0;
        // What is wrong is written down while it is: it may be gone a second later.
        do { await Type("a"); s = await Until(f, x => x != ""); if (s != "ㄇ") await State(f, "at try " + ++tries + ", " + t.ElapsedMilliseconds + " ms, got " + Show(s)); await Key(0x1B); await Reset(f); } while (s != "ㄇ" && t.ElapsedMilliseconds < 8000);
        Check(f, "Zhuyin after " + t.ElapsedMilliseconds + " ms", s == "ㄇ", Show(s));
        await State(f, "at the end");
        if (s != "ㄇ") {
            await Type("he"); Console.WriteLine("candidates in that state: " + (await Candidates(true) != null)); await Key(0x1B); await Reset(f);
            Guid c = Clsid, p = ProfileId; // each remedy alone, the mildest first
            mgr.ActivateProfile(1, 0x0404, ref c, ref p, IntPtr.Zero, 0x20000004); await Task.Delay(400); await Tried(f, "the profile activated again");
            ActiveControl = box; await Task.Delay(200); await f.Focus(); await Task.Delay(200); await Tried(f, "the focus moved away and back");
            await Event(0x10, 0); await Event(0x10, 2); await Task.Delay(200); await Tried(f, "one Shift");
            await Event(0x10, 0); await Event(0x10, 2); await Task.Delay(200); await Tried(f, "a second Shift");
        }
        foreach (var p in Process.GetProcesses().Where(p => p.Id == Process.GetCurrentProcess().Id || p.ProcessName == "msedgewebview2"))
            try { foreach (ProcessModule m in p.Modules) if (m.ModuleName.StartsWith("shanjie_tip")) Console.WriteLine("loaded in " + p.ProcessName + " " + p.Id + ": " + m.FileName); } catch (Exception) { }
    }

    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    static IntPtr FocusWindow() { var g = new Gui { size = Marshal.SizeOf(typeof(Gui)) }; GetGUIThreadInfo(0, ref g); return g.focus; }
    static uint FocusLanguage() { uint pid; return (uint)GetKeyboardLayout(Native.GetWindowThreadProcessId(FocusWindow(), out pid)).ToInt64() & 0xFFFF; }
    /// `--other-language`: the field's thread is given another loaded layout, as Windows does after a permission prompt; with the takeover on the
    /// host brings autokey back. Changes nothing outside this window. Skipped where only one language is loaded.
    async Task OtherLanguage(Field f) {
        await f.Focus(); await Reset(f); await Type("a"); await Until(f, x => x == "ㄇ"); await Key(0x1B); await Reset(f);
        var other = InputLanguage.InstalledInputLanguages.Cast<InputLanguage>().Select(l => l.Handle).FirstOrDefault(h => (h.ToInt64() & 0xFFFF) != 0x0404);
        if (other == IntPtr.Zero) { Console.WriteLine("skipped: one language is loaded"); return; }
        for (int i = 0; i < 3; i++) {
            PostMessage(FocusWindow(), 0x50, IntPtr.Zero, other); var t = Stopwatch.StartNew(); bool left = false;
            while (t.ElapsedMilliseconds < 6000) { if (FocusLanguage() != 0x0404) left = true; else if (left) break; await Task.Delay(10); }
            var ms = t.ElapsedMilliseconds; await Type("a"); var s = await Until(f, x => x == "ㄇ"); await Key(0x1B); await Reset(f);
            Check(f, "autokey is back after another language (left " + left + ", " + ms + " ms)", s == "ㄇ" && left, Show(s));
        }
    }

    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    /// To the front again long after this program was started, when Windows no longer lets it simply ask.
    async Task Return() {
        for (int i = 0; i < 60 && Native.GetForegroundWindow() != Handle; i++) {
            uint pid, me = GetCurrentThreadId(), other = Native.GetWindowThreadProcessId(Native.GetForegroundWindow(), out pid);
            AttachThreadInput(me, other, true); WindowState = FormWindowState.Normal; TopMost = true; Native.SetForegroundWindow(Handle); AttachThreadInput(me, other, false);
            await Task.Delay(1000);
        }
        touched = false; Front(); // keys pressed while another program was in front were not meant for this one
    }
    /// `--across-upgrade=<file>`: a program that is open while autokey is upgraded. Types, waits until <file> exists, then types again in the same
    /// fields with the text service it already has: candidates, the word they send, and Shift must work without a restart.
    async Task Across(Field[] fields, string signal) {
        foreach (var f in fields) await Use(f, "before the upgrade");
        Console.WriteLine("WAITING"); Console.Out.Flush(); TopMost = false; WindowState = FormWindowState.Minimized;
        while (!File.Exists(signal)) await Task.Delay(500);
        await Return();
        foreach (var f in fields) await Use(f, "after the upgrade, never restarted");
    }
    async Task Use(Field f, string when) {
        await f.Focus(); await Reset(f); string s; var t = Stopwatch.StartNew();
        do { await Type("a"); s = await Until(f, x => x == "ㄇ"); await Key(0x1B); await Reset(f); } while (s != "ㄇ" && t.ElapsedMilliseconds < 20000);
        Check(f, "Zhuyin " + when, s == "ㄇ", Show(s));
        await Type("aw"); var w = await Candidates(true); await Type(" "); s = await Until(f, x => Han(x) && x.Length == 2);
        Check(f, "candidates " + when, w != null && Han(s) && s.Length == 2, Show(s) + (w == null ? " no window" : "")); await Reset(f);
        await Event(0x10, 0); await Event(0x10, 2); await Task.Delay(200); await Type("a"); var en = await Until(f, x => x == "a"); await Key(0x1B); await Reset(f);
        await Event(0x10, 0); await Event(0x10, 2); await Task.Delay(200); await Type("a"); var zh = await Until(f, x => x == "ㄇ"); await Key(0x1B); await Reset(f);
        Check(f, "Shift " + when, en == "a" && zh == "ㄇ", Show(en) + " then " + Show(zh));
    }

    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
    readonly List<Tuple<string, Bitmap>> sheet = new List<Tuple<string, Bitmap>>();
    Native.Rect? Window1() { var w = Windows(); return w.Count > 0 ? w.Values.First() : (Native.Rect?)null; }
    /// The candidate window as it is on the screen, for the picture at the end.
    void Snap(string what) {
        var w = Window1(); if (w == null) { sheet.Add(Tuple.Create(what + ": no window", new Bitmap(10, 10))); return; }
        var b = new Bitmap(w.Value.r - w.Value.l, w.Value.b - w.Value.t); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(w.Value.l, w.Value.t, 0, 0, b.Size); sheet.Add(Tuple.Create(what, b));
    }
    async Task<bool> Wheel(Field f, int notches) { var w = await Row(f, "before the wheel"); if (w == null) return false; SetCursorPos((w.Value.l + w.Value.r) / 2 - 20, w.Value.t + (w.Value.b - w.Value.t) / 2); await Task.Delay(120); mouse_event(0x800, 0, 0, notches * 120, UIntPtr.Zero); return true; }
    static string At(Native.Rect? w) { return w == null ? "none" : w.Value.l + "," + w.Value.t + " " + (w.Value.r - w.Value.l) + "x" + (w.Value.b - w.Value.t); }
    static bool Same(Native.Rect? a, Native.Rect? b) { return a != null && b != null && At(a) == At(b); }
    /// `--phone=<picture.png>`: the row of the phone-style scheme with the mouse and Tab (docs/spec/mobile-scheme.md §8); `list`: the vertical list is set.
    async Task Phone(Field[] fields, Field wide, string picture, bool list) {
        foreach (var f in fields) {
            await f.Focus(); await Reset(f); var t0 = Stopwatch.StartNew(); var first1 = ""; do { await Type("a"); first1 = await Until(f, x => x == "ㄇ"); if (first1 == "ㄇ") break; await Key(0x1B); await Reset(f); } while (t0.ElapsedMilliseconds < 20000);
            if (first1 != "ㄇ") { Check(f, "Zhuyin", false, Show(first1) + " " + Look()); continue; }
            var row = await Row(f, "S1"); Snap(f.Name + " S1"); if (row == null) { await Reset(f); continue; }
            if (await Wheel(f, 1)) { await Task.Delay(350); var up = await f.Text(); Check(f, "S1, wheel up does nothing", up == "ㄇ" && Same(row, Window1()), Show(up) + " " + At(Window1())); }
            if (await Wheel(f, -1)) {
                var down = await Until(f, Han); await Row(f, "after the wheel"); Snap(f.Name + " wheel down once"); Check(f, "S1, wheel down turns the page and starts choosing", Han(down), Show(down));
                if (await Wheel(f, -1)) { var down2 = await Until(f, x => Han(x) && x != down); await Row(f, "after the wheel again"); Snap(f.Name + " wheel down twice"); Check(f, "the wheel turns on", Han(down2) && down2 != down, Show(down2)); }
            }
            await Reset(f);
            if (!list) {
                Func<Native.Rect, int> high = x => x.b - x.t; await Type("a"); var small = await Row(f, "S1 before the down arrow"); if (small == null) { await Reset(f); continue; }
                int h = high(small.Value); await Key(0x28); var byKey = await Row(f, "the grid after the down arrow", x => high(x) > h * 2); Snap(f.Name + " after the down arrow"); await Reset(f);
                await Type("a"); small = await Row(f, "S1 before the expand button"); if (small == null) { await Reset(f); continue; }
                var w = small.Value; SetCursorPos(w.r - h * 4 / 10, w.t + h / 2); await Task.Delay(150); mouse_event(2, 0, 0, 0, UIntPtr.Zero); await Task.Delay(40); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
                var byMouse = await Row(f, "the grid after the expand button", x => high(x) > h * 2); Snap(f.Name + " after the expand button"); Check(f, "the expand button is the down arrow", Same(byKey, byMouse), At(byMouse) + " by key " + At(byKey)); await Reset(f);
            }
            await Type("a"); await Row(f, "S1 before Tab"); var seen = new List<string>(); var now1 = await f.Text();
            for (int i = 1; i <= 20; i++) { var was = now1; await Key(9); now1 = await Until(f, x => x != was); seen.Add(now1); await Row(f, "Tab " + i); Snap(f.Name + " Tab " + i); }
            Check(f, "twenty Tabs go through the list", seen.Take(12).Distinct().Count() >= 11 && seen.All(x => x.Length > 0), string.Join(" ", seen)); await Reset(f);
        }
        if (!list) {
            // Near the end of a line, where a longer item wraps to the next one.
            await wide.Focus(); await Reset(wide); await Task.Delay(100);
            // How many characters fill a line, then one short of it: a single character fits, two do not.
            var full = int.Parse(await Js("{const x=t; x.value='國'; const h=x.scrollHeight; let n=1; const one=x.rows; x.rows=1; while(n<200){x.value='國'.repeat(n+1); if(x.scrollHeight>x.clientHeight+4) break; n++;} x.rows=one; x.value=''; n}"));
            foreach (var before in new[] { full - 2, full - 1, full }) {
                await Reset(wide); await Js("{const x=t; x.value='國'.repeat(" + before + "); x.setSelectionRange(x.value.length,x.value.length);}"); await Task.Delay(100);
                await Type("a"); var from = await Row(wide, "near the end of a line"); await Key(9); await Until(wide, x => Han(x)); var first = await Row(wide, "choosing near the end of a line"); var lefts = new List<string>(); var texts = new List<string>(); bool still = first != null;
                // Back at the first item nothing is highlighted, and the line is looked at again (docs/spec/mobile-scheme.md §8).
                for (int i = 0; i < 13; i++) { await Key(9); await Task.Delay(130); var w = Window1(); var now = (await wide.Text()).TrimStart('國'); if (now == "ㄇ") break; lefts.Add(At(w)); texts.Add(now); still &= w != null && w.Value.l == first.Value.l && w.Value.t == first.Value.t; }
                Check(wide, "the window stays while choosing, " + before + " characters before in a line of " + full, still && texts.Any(x => x.Length == 1) && texts.Any(x => x.Length > 1), "S1 " + At(from) + ", then " + string.Join("; ", lefts.Distinct()) + "  " + string.Join(" ", texts)); await Reset(wide);
            }
        }
        int width = Math.Max(500, sheet.Max(x => x.Item2.Width) + 20), y = 8; using (var all = new Bitmap(width, sheet.Sum(x => x.Item2.Height + 26) + 16)) using (var g = Graphics.FromImage(all)) {
            g.Clear(Color.Gray); foreach (var x in sheet) { g.DrawString(x.Item1, SystemFonts.DefaultFont, Brushes.White, 8, y); g.DrawImageUnscaled(x.Item2, 8, y + 16); y += x.Item2.Height + 26; } all.Save(picture); }
    }

    /// `--leave-english`: one Shift, then the program ends in English mode.
    async Task LeaveEnglish(Field f) {
        await f.Focus(); await Reset(f); await Type("a"); var s = await Until(f, x => x != ""); await Key(0x1B); await Reset(f);
        if (s == "ㄇ") { await Event(0x10, 0); await Event(0x10, 2); await Task.Delay(200); }
        await Type("a"); s = await Until(f, x => x != ""); await Key(0x1B); await Reset(f); Check(f, "left in English", s == "a", Show(s));
    }

    async Task Tried(Field f, string what) { await Type("a"); Console.WriteLine("after " + what + ": " + Show(await Until(f, x => x == "ㄇ"))); await Key(0x1B); await Reset(f); await State(f, "after " + what); }
    [StructLayout(LayoutKind.Sequential)] struct Gui { public int size, flags; public IntPtr active, focus, capture, menu, move, caret; public Native.Rect rc; }
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref Gui g);
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint t);
    /// The layout of the thread with the keyboard, the modifiers Windows holds down, and the last key events the page saw.
    async Task State(Field f, string when) {
        var g = new Gui { size = Marshal.SizeOf(typeof(Gui)) }; GetGUIThreadInfo(0, ref g); uint pid, t = Native.GetWindowThreadProcessId(g.focus, out pid); string name; try { name = Process.GetProcessById((int)pid).ProcessName; } catch (Exception) { name = "?"; }
        var held = string.Join(",", new[] { 0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5 }.Where(k => GetAsyncKeyState(k) < 0 || GetKeyState(k) < 0).Select(k => k.ToString("X2")));
        Profile now; var keyboard = new Guid("34745C63-B2F0-4784-8B67-5E12C8701A31"); mgr.GetActiveProfile(ref keyboard, out now);
        Console.WriteLine("state " + when + ": focus in " + name + ", layout " + GetKeyboardLayout(t).ToInt64().ToString("X") + " (default thread " + GetKeyboardLayout(0).ToInt64().ToString("X") + "), held [" + held + "], profile " + now.clsid.ToString().Substring(0, 8) + ", page saw " + await Js("(window.log||[]).slice(-6).join(' ')"));
    }

    async Task One(Field f, bool first) {
        await f.Focus(); await Reset(f);
        if (f.Password) {
            await Type("aw"); var p = await Until(f, s => s == "aw");
            Check(f, "a password field gets its keys, no candidates", p == "aw" && await Candidates(false) == null, Show(p)); await Reset(f); return;
        }
        if (first) { // the host may still be starting, and the profile change is asynchronous
            var t = Stopwatch.StartNew();
            while (t.ElapsedMilliseconds < 20000) { await Type("a"); var s = await Until(f, x => x == "ㄇ"); await Key(0x1B); await Reset(f); if (s == "ㄇ") break; if (t.ElapsedMilliseconds > 19000) throw new Stop("autokey is not answering"); }
            Console.WriteLine("ready after " + t.ElapsedMilliseconds + " ms");
        }
        await Type("aw"); var sym = await Until(f, s => s == "ㄇㄊ"); var w = await Candidates(true);
        Check(f, "the first key is not lost and candidates show", (sym == "ㄇㄊ" || f.Hidden && sym == "") && w != null, Show(sym) + (w == null ? " no window" : " window " + w.Value.l + "," + w.Value.t));
        Shot(f.Name.Replace(' ', '-'));
        await Type(" "); var a = await Until(f, s => Han(s) && s.Length == 2);
        Check(f, "Space sends the first candidate once", Han(a) && a.Length == 2 && await Candidates(false) == null, Show(a)); await Reset(f);
        await Type("au/6wu0' "); a = await Until(f, s => s == "明天"); Check(f, "full Zhuyin", a == "明天", Show(a)); await Reset(f);
        await Type("jaaw "); a = await Until(f, s => Han(s) && s.Length == 4); Check(f, "a sentence over four initials", Han(a) && a.Length == 4, Show(a)); await Reset(f);
        await Type("aw\t2"); a = await Until(f, s => Han(s) && s.Length >= 1); Check(f, "Tab and a digit pick", Han(a), Show(a)); await Reset(f);
        await Type("aw"); await Key(0xBC, true); a = await Until(f, s => s.EndsWith("，")); Check(f, "a mark sends the word, then itself", a.Length == 3 && a.EndsWith("，") && Han(a.Substring(0, 2)), Show(a)); await Reset(f);
        await Type("aw"); await Key(0x39, true); a = await Until(f, s => s.EndsWith("（")); Check(f, "a bracket follows the word", a.Length == 3 && a.EndsWith("（") && Han(a.Substring(0, 2)), Show(a)); await Reset(f);
        await Type("aw"); await Key(8); a = await Until(f, s => s == "ㄇ"); Check(f, "Backspace takes one symbol", (a == "ㄇ" || f.Hidden && a == ""), Show(a)); await Key(0x1B); a = await Until(f, s => s == ""); Check(f, "Esc clears it", a == "", Show(a)); await Reset(f);
        await Type("aw\n"); a = await Until(f, s => s == "ㄇㄊ"); await Task.Delay(100); a = await f.Text(); Check(f, "Enter sends the symbols and no line break", a == "ㄇㄊ", Show(a)); await Reset(f);
        await Type("aw "); await Until(f, s => Han(s) && s.Length == 2); await Type("au/6wu0' "); a = await Until(f, s => Han(s) && s.Length == 4); Check(f, "words one after another", Han(a) && a.EndsWith("明天"), Show(a));
        await Key(0x25); await Key(8); a = await Until(f, s => s.Length == 3); Check(f, "the app has the arrows and Backspace again", a.Length == 3 && a.EndsWith("天"), Show(a)); await Reset(f);
        await Key(0x10); await Type("tomor\t "); a = await Until(f, s => s.TrimEnd(' ', '\u00A0') == "tomorrow" && s.Length == 9); Check(f, "English: Tab and Space send the second candidate", a.Replace('\u00A0', ' ') == "tomorrow ", Show(a)); await Reset(f);
        await Type("hello "); a = await Until(f, s => s.Replace('\u00A0', ' ') == "hello "); Check(f, "English: Space sends what was typed", a.Replace('\u00A0', ' ') == "hello ", Show(a)); await Key(0x10); await Reset(f);
        for (int i = 0; i < 12; i++) await Type("aw "); a = await Until(f, s => s.Length == 24); Check(f, "36 keys in a row lose nothing", Han(a) && a.Length == 24, a.Length + " characters"); await Reset(f);
    }

    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
    /// What the page sees for Shift with each punctuation key (`--trace`): another program may have changed the keys on the way.
    async Task Trace(Field f) {
        await Js("window.log=[];for(const n of ['keydown','keyup','compositionstart','compositionend','input'])document.addEventListener(n,e=>log.push(n+':'+(e.key||e.data||'')+(e.shiftKey?'+S':'')),true)");
        foreach (var lead in new[] { "", "aw" }) foreach (var k in new ushort[] { 0xBC, 0xBE, 0xBF, 0xBA, 0xDE, 0xDB, 0xDD, 0xDC, 0x31, 0x39, 0x30, 0xBD, 0xC0 }) {
            await f.Focus(); await f.Clear(); await Type(lead); await Task.Delay(150); await Js("log.length=0");
            await Key(k, true); await Task.Delay(400);
            Console.WriteLine("Shift+" + k.ToString("X") + " after " + Show(lead) + " -> " + Show(await f.Text()) + "  held " + (GetAsyncKeyState(0x10) < 0) + "  " + await Js("log.join(' ')"));
            await Key(0x1B); await Key(0x1B);
        }
        foreach (var lead in new[] { "", "aw", "wu0" }) foreach (var k in new ushort[] { 0xDE, 0xBF, 0xDB, 0xDD, 0xDC, 0xBB, 0xC0 }) {
            await f.Focus(); await f.Clear(); await Type(lead); await Task.Delay(150); await Js("log.length=0");
            await Key(k); await Task.Delay(400);
            Console.WriteLine("plain " + k.ToString("X") + " after " + Show(lead) + " -> " + Show(await f.Text()) + "  " + await Js("log.join(' ')"));
            await Key(0x1B); await Key(0x1B);
        }
        // What a window is told of a character another program puts in.
        Application.AddMessageFilter(new Packets()); box.Focus(); await Task.Delay(150);
        foreach (var c in "（あA") { Front(); var i = new Native.Input { type = 1, vk = 0, scan = c, flags = 4 }; Native.SendInput(1, new[] { i }, 40); await Task.Delay(100); i.flags = 6; Native.SendInput(1, new[] { i }, 40); await Task.Delay(100); }
    }
    class Packets : IMessageFilter {
        [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ToUnicode(uint vk, uint scan, byte[] state, StringBuilder b, int n, uint flags);
        public bool PreFilterMessage(ref Message m) {
            if (m.Msg == 0x100 && ((long)m.WParam & 0xFFFF) == 0xE7) {
                var b = new StringBuilder(8); int n = ToUnicode(0xE7, (uint)(((long)m.LParam >> 16) & 0xFF), new byte[256], b, 8, 4);
                Console.WriteLine("packet wParam " + ((long)m.WParam).ToString("X") + " lParam " + ((long)m.LParam).ToString("X") + " ToUnicode " + n + " " + b);
            }
            return false;
        }
    }
    [StructLayout(LayoutKind.Sequential)] struct GuiThread { public int size, flags; public IntPtr active, focus, capture, menu, move, caret; public Native.Rect r; }
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint tid, ref GuiThread g);
    [DllImport("imm32.dll")] static extern IntPtr ImmGetDefaultIMEWnd(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
    [DllImport("user32.dll")] static extern short GetKeyState(int vk);
    /// WM_IME_CONTROL to the focused window's input method, as programs that switch Chinese and English from outside do it.
    static long Ime(int what, long value) {
        uint pid; var g = new GuiThread { size = Marshal.SizeOf(typeof(GuiThread)) }; var top = Native.GetForegroundWindow();
        var h = GetGUIThreadInfo(Native.GetWindowThreadProcessId(top, out pid), ref g) && g.focus != IntPtr.Zero ? g.focus : top; IntPtr result;
        return SendMessageTimeout(ImmGetDefaultIMEWnd(h), 0x283, (IntPtr)what, (IntPtr)value, 2, 500, out result) == IntPtr.Zero ? -1 : (long)result;
    }
    static Task<string> State() { return Task.Run(() => { long open = Ime(5, 0), mode = Ime(1, 0); return open < 0 ? "no answer" : open != 0 && (mode & 1) != 0 ? "Chinese" : "English (open " + open + ", mode " + mode + ")"; }); }
    static Task Switch(bool chinese) { return Task.Run(() => { if (chinese && Ime(5, 0) == 0) Ime(6, 1); long m = Ime(1, 0); Ime(2, chinese ? m | 1 : m & ~1L); }); }

    /// Chinese and English, switched by Shift, from outside, by Caps Lock (which a key remapping program may make a language key) and across a change of
    /// input method (`--modes`). `use(true)`: autokey; `use(false)`: Microsoft Bopomofo.
    async Task Modes(Field f, Action<bool> use) {
        Func<string, Task<string>> typed = async k => { await f.Clear(); await Type(k); await Task.Delay(250); var s = await f.Text(); await Key(0x1B); await Key(0x1B); await f.Clear(); return s; };
        Func<string, bool> zhuyin = s => f.Hidden ? s == "" : s == "ㄇㄊ";
        use(true); await f.Focus(); await Task.Delay(700); await f.Clear();
        var a = await typed("aw"); Check(f, "starts in Chinese", zhuyin(a), Show(a) + " " + await State());
        await Switch(false); await Task.Delay(250); a = await typed("aw "); Check(f, "switched to English from outside", a.Replace('\u00A0', ' ') == "aw ", Show(a) + " " + await State());
        await Switch(true); await Task.Delay(250); a = await typed("aw"); Check(f, "and back to Chinese", zhuyin(a), Show(a) + " " + await State());
        await Key(0x10); await Task.Delay(200); var e = await State(); Check(f, "Shift to English can be read from outside", e.StartsWith("English"), e);
        await Switch(true); await Task.Delay(250); a = await typed("aw"); Check(f, "Shift to English, Chinese from outside", zhuyin(a), Show(a) + " " + await State());
        await Switch(false); await Task.Delay(250); await Key(0x10); await Task.Delay(250); a = await typed("aw"); Check(f, "English from outside, Shift back to Chinese", zhuyin(a), Show(a) + " " + await State());
        await Switch(false); await Task.Delay(250); await Event(0x11, 0); await Key(0x20); await Event(0x11, 2); await Task.Delay(250); a = await typed("aw"); Check(f, "English from outside, Ctrl+Space back to Chinese", zhuyin(a), Show(a) + " " + await State());
        await Switch(true); await Task.Delay(200);
        bool caps = (GetKeyState(0x14) & 1) != 0; await Key(0x14); await Task.Delay(500); var c1 = await State(); a = await typed("aw "); bool now = (GetKeyState(0x14) & 1) != 0;
        Console.WriteLine("note  " + f.Name + ": Caps Lock once -> " + Show(a) + " " + c1 + " light " + now);
        await Key(0x14); await Task.Delay(500); a = await typed("aw"); Check(f, "Caps Lock twice is Chinese again", zhuyin(a) && ((GetKeyState(0x14) & 1) != 0) == caps, Show(a) + " " + await State());
        // English here, then the other input method: each must type Zhuyin.
        await Switch(true); await Task.Delay(200); await Key(0x10); await Task.Delay(250);
        use(false); await f.Focus(); await Task.Delay(900); a = await typed("su"); var m1 = await State(); Check(f, "left in English, Microsoft Bopomofo types Zhuyin", !a.Contains("s") && m1 == "Chinese", Show(a) + " " + m1);
        await Switch(false); await Task.Delay(300); e = await State();
        use(true); await f.Focus(); await Task.Delay(900); a = await typed("aw"); Check(f, "Microsoft Bopomofo left in English (" + e + "), this one types Zhuyin", zhuyin(a) && await State() == "Chinese", Show(a) + " " + await State());
        use(false); await Task.Delay(600); await Switch(true); await Task.Delay(200); use(true); await Task.Delay(600);
    }
    async Task<string> Js(string s) { return await web.CoreWebView2.ExecuteScriptAsync(s); }
    static string Unquote(string j) { var s = new System.Web.Script.Serialization.JavaScriptSerializer(); return s.Deserialize<string>(j) ?? ""; }
    Field Web(string id, string name, bool password = false) {
        string e = "document.getElementById('" + id + "')", get = e + ".isContentEditable?" + e + ".innerText.replace(/\\n$/,''):" + e + ".value";
        return new Field {
            Name = name, Password = password,
            Focus = async () => { web.Focus(); await Js(e + ".focus()"); await Task.Delay(150); },
            Clear = async () => { await Js("{let x=" + e + "; if(x.isContentEditable) x.innerHTML=''; else x.value='';}"); await Task.Delay(40); },
            Text = async () => Unquote(await Js(get)),
        };
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
    /// Not `RichTextBox.Text`: it streams the contents out, which ends the composition.
    static string WindowText(IntPtr h) { var b = new StringBuilder(4096); GetWindowText(h, b, 4096); return b.ToString(); }
    static Field Local(string name, Action focus, Action<string> set, Func<string> get, bool hidden = false) {
        return new Field { Name = name, Hidden = hidden, Focus = async () => { focus(); await Task.Delay(150); }, Clear = async () => { set(""); await Task.Delay(40); }, Text = () => Task.FromResult(get()) };
    }

    static readonly string profile = Path.Combine(Path.GetTempPath(), "autokey-webview-" + Process.GetCurrentProcess().Id);
    readonly TaskCompletionSource<bool> gone = new TaskCompletionSource<bool>();
    /// Ends this program's browser and deletes its folder, and those of earlier runs that were killed.
    async Task CloseBrowser() {
        web.Dispose(); await Task.WhenAny(gone.Task, Task.Delay(5000));
        foreach (var d in Directory.GetDirectories(Path.GetTempPath(), "autokey-webview-*")) {
            int id; if (!int.TryParse(Path.GetFileName(d).Substring(16), out id)) continue;
            bool lives = false; if (d != profile) try { lives = Process.GetProcessById(id).ProcessName == Process.GetCurrentProcess().ProcessName; } catch (ArgumentException) { }
            if (!lives) try { Directory.Delete(d, true); } catch (Exception) { }
        }
    }

    [DllImport("user32.dll", SetLastError = true)] static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr h);
    [DllImport("kernel32.dll")] static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
    /// `--environment`: is the computer fit for a run? Sends no key and opens no window. Waits a minute at most for what passes by itself; each line
    /// that is not ok says what to do. `--except=<pid>`: a test program that is open on purpose.
    static int Environment1(string except) {
        int no = 0; Action<bool, string, string> say = (ok, what, act) => { if (!ok) no++; Console.WriteLine(ok ? "ok    " + what : "NOT READY  " + act); };
        var desk = OpenInputDesktop(0, false, 1); if (desk != IntPtr.Zero) CloseDesktop(desk); // not the lock screen or a permission prompt
        say(desk != IntPtr.Zero, "the desktop is open", "the screen is locked or a permission prompt is open: unlock it or answer it");
        var others = Process.GetProcesses().Where(p => (p.ProcessName == "apps-harness" || p.ProcessName == "tsf-harness") && p.Id != Process.GetCurrentProcess().Id && p.Id.ToString() != except).Select(p => p.ProcessName + " " + p.Id).ToArray();
        say(others.Length == 0, "no other test program runs", "another test program runs: close " + string.Join(", ", others));
        var t = Stopwatch.StartNew(); uint quiet; do { var i = new LastInput { size = 8 }; GetLastInputInfo(ref i); quiet = unchecked((uint)Environment.TickCount - i.time); if (quiet < 3000) System.Threading.Thread.Sleep(200); } while (quiet < 3000 && t.ElapsedMilliseconds < 60000);
        say(quiet >= 3000, "nobody uses the keyboard or the mouse", "the keyboard or the mouse is in use: leave them alone during the test");
        t.Restart(); int busy; do {
            long i0, k0, u0, i1, k1, u1; GetSystemTimes(out i0, out k0, out u0); System.Threading.Thread.Sleep(1000); GetSystemTimes(out i1, out k1, out u1);
            busy = (int)(100 - 100 * (i1 - i0) / Math.Max(1, k1 - k0 + u1 - u0)); // the kernel's time holds the idle time
        } while (busy > 80 && t.ElapsedMilliseconds < 60000);
        say(busy <= 80, "the processor is " + busy + "% busy", "the processor is " + busy + "% busy: wait for builds and other tests to end");
        Console.WriteLine("ENVIRONMENT " + (no == 0 ? "ready" : "not ready")); return no == 0 ? 0 : 3;
    }

    async Task Run() {
        var env = await CoreWebView2Environment.CreateAsync(null, profile); // its own browser process: a second program in the same one gets keys without the text service until its focus moves
        env.BrowserProcessExited += (s, e) => gone.TrySetResult(true);
        await web.EnsureCoreWebView2Async(env);
        var done = new TaskCompletionSource<bool>(); web.NavigationCompleted += (s, e) => done.TrySetResult(true);
        // `frame`: an editor that redraws its own contents on each input, as web editors do. `search`: Enter sends, as a chat box does.
        web.NavigateToString("<meta charset=utf-8><body style='font:18px sans-serif'><input id=i size=40><br><textarea id=t cols=40 rows=2></textarea><div id=c contenteditable style='border:1px solid;min-height:28px;width:420px'></div>" +
            "<input id=chat size=40 placeholder=chat><input id=p type=password><script>window.left=window.lost=0;document.addEventListener('keydown',()=>{left=lost=0},true);document.addEventListener('focusout',()=>{left=1},true);document.addEventListener('compositionend',()=>{if(left)lost=1},true);window.log=[];for(const n of ['keydown','compositionstart','input'])document.addEventListener(n,e=>log.push(n+':'+(e.key||e.data||'')+(e.keyCode?'/'+e.keyCode:'')),true);window.sent=0;chat.onkeydown=e=>{if(e.key==='Enter'&&!e.isComposing&&e.keyCode!==229)window.sent++}</script>");
        await done.Task;
        if (!quick && !firstRow && !blink && !leave && !other && across == null && phone == null) await Idle(); Activate(); Native.SetForegroundWindow(Handle); await Task.Delay(300); if (Native.GetForegroundWindow() != Handle) await Return(); Front(); Listen(phone != null); Watch();
        Console.WriteLine("browser engine " + env.BrowserVersionString);
        mgr = (IProfileMgr)Activator.CreateInstance(System.Type.GetTypeFromCLSID(new Guid("33C53A50-F456-4884-B049-85FD643ECFED")));
        var keyboard = new Guid("34745C63-B2F0-4784-8B67-5E12C8701A31"); Profile old; mgr.GetActiveProfile(ref keyboard, out old);
        Guid c = Clsid, p = ProfileId; const uint session = 0x20000004;
        mgr.ActivateProfile(1, 0x0404, ref c, ref p, IntPtr.Zero, session);
        try {
            var chat = Web("chat", "Chromium chat box");
            var fields = new[] { Web("i", "Chromium input"), Web("t", "Chromium textarea"), Web("c", "Chromium contenteditable"), chat,
                Local("WinForms TextBox", () => box.Focus(), s => box.Text = s, () => box.Text, true), Local("RichEdit", () => rich.Focus(), s => rich.Text = s, () => WindowText(rich.Handle)),
                Local("WPF TextBox", () => { host.Focus(); wpf.Focus(); }, s => wpf.Text = s, () => wpf.Text), Web("p", "Chromium password", true) };
            if (blink) { foreach (var f in fields.Where(x => !x.Password && !x.Hidden && (only == null || x.Name.Contains(only)))) await Blink(f); return; }
            if (firstRow) { await FirstRow(fields[0]); return; }
            if (trace) { await Trace(fields[0]); return; }
            if (phone != null) { await Phone(new[] { fields[0], fields.First(x => x.Name == "RichEdit") }, fields[1], phone, list); return; }
            if (across != null) { await Across(new[] { fields[0], fields.First(x => x.Name == "RichEdit") }, across); return; }
            if (other) { foreach (var f in fields.Where(x => !x.Password && !x.Hidden && (only == null || x.Name.Contains(only)))) await OtherLanguage(f); return; }
            if (leave) { await LeaveEnglish(fields.First(x => only == null || x.Name.Contains(only))); return; }
            if (quick) { await Quick(fields.First(x => only == null || x.Name.Contains(only))); return; }
            if (modes) {
                Action<bool> use = ours => { Guid a = ours ? Clsid : new Guid("B115690A-EA02-48D5-A231-E3578D2FDF80"), b = ours ? ProfileId : new Guid("B2F9C502-1742-11D4-9790-0080C882687E"); mgr.ActivateProfile(1, 0x0404, ref a, ref b, IntPtr.Zero, session); };
                foreach (var f in fields.Where(x => !x.Password && (only == null || x.Name.Contains(only))).Where((x, i) => only != null || i == 0 || i > 3)) await Modes(f, use);
                return;
            }
            bool first = true; foreach (var f in fields.Where(x => only == null || x.Name.Contains(only))) { await One(f, first); first = false; }
            await chat.Focus(); await Js("window.sent=0"); await Type("aw\n"); await Until(chat, s => s == "ㄇㄊ"); var before = await Js("window.sent");
            await Type("\n"); await Task.Delay(100); var after = await Js("window.sent");
            Check(chat, "Enter while composing does not send the message; the next Enter does", before == "0" && after == "1", before + " then " + after);
        } finally {
            if (GetAsyncKeyState(0x10) < 0) { var up = new Native.Input { type = 1, vk = 0x10, scan = 0x2A, flags = 2 }; Native.SendInput(1, new[] { up }, 40); Console.WriteLine("Shift was left held"); }
            c = old.clsid; p = old.profile; try { mgr.ActivateProfile(old.type, old.lang, ref c, ref p, old.hkl, session); } catch (Exception x) { Console.WriteLine("the former input method was not put back: " + x.Message); bad++; } }
    }

    [STAThread]
    static int Main(string[] a) {
        if (a.Contains("--environment")) return Environment1(a.Where(x => x.StartsWith("--except=")).Select(x => x.Substring(9)).FirstOrDefault());
        Native.SetProcessDpiAwarenessContext((IntPtr)(-4)); Console.OutputEncoding = Encoding.UTF8; Application.EnableVisualStyles();
        blink = a.Contains("--focus-blink"); firstRow = a.Contains("--first-row"); trace = a.Contains("--trace"); modes = a.Contains("--modes"); quick = a.Contains("--quick"); leave = a.Contains("--leave-english"); other = a.Contains("--other-language"); list = a.Contains("--list"); phone = a.Where(x => x.StartsWith("--phone=")).Select(x => x.Substring(8)).FirstOrDefault(); across = a.Where(x => x.StartsWith("--across-upgrade=")).Select(x => x.Substring(17)).FirstOrDefault(); only = a.Where(x => x.StartsWith("--only=")).Select(x => x.Substring(7)).FirstOrDefault(); var h = new Harness(a.FirstOrDefault(x => !x.StartsWith("--"))); Application.Run(h);
        Console.WriteLine("HARNESS-DONE checks=" + h.count + " failed=" + h.bad + " interrupted=" + (h.cut ? 1 : 0)); return h.bad > 0 ? 1 : h.cut ? 3 : 0;
    }
}
