#Requires -Version 7
<#
The phone-style row right after the Windows contrast theme is switched on (docs/spec/mobile-scheme.md §8), -Times times, each with a log and a picture
in -Out. Without -Switch the theme stays as it is: the same runs for comparison. Needs apps-harness.exe (apps/run.ps1 -BuildOnly) and nobody at the
keyboard; the colours of the whole screen change. -FirstRow: only the first candidate window of a new browser, a few
seconds each. The theme and the wallpaper that were on come back at the end, also after an error.

Every run counts: a failure is not tried again. Exit code 0: all passed, 1: a failure, 3: none failed and some were interrupted.
#>
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Out, [int]$Times = 5, [int]$After = 6, [switch]$Switch, [switch]$FirstRow)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class HighContrast {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct H { public int size, flags; public IntPtr scheme; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool SystemParametersInfoW(uint what, int n, ref H h, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")] static extern bool Paper(uint what, uint n, string path, uint flags);
    public static bool Wallpaper(string path) { return Paper(0x14, 0, path, 3); }
    static H Now() { var h = new H { size = Marshal.SizeOf(typeof(H)) }; SystemParametersInfoW(0x42, h.size, ref h, 0); return h; }
    public static bool On() { return (Now().flags & 1) != 0; }
    public static bool Set(bool on) { var h = Now(); h.flags = on ? h.flags | 1 : h.flags & ~1; return SystemParametersInfoW(0x43, h.size, ref h, 3); } // 3: also in the profile, or the theme of now is not the one after the next sign-in
}
"@
$themes = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes'
function Get-Theme { "contrast=$([HighContrast]::On()) at the next sign-in=$([bool]([int](Get-ItemProperty 'HKCU:\Control Panel\Accessibility\HighContrast').Flags -band 1)) theme=$(Split-Path -Leaf (Get-ItemProperty $themes).CurrentTheme) apps=$((Get-ItemProperty "$themes\Personalize").AppsUseLightTheme) system=$((Get-ItemProperty "$themes\Personalize").SystemUsesLightTheme) wallpaper=$(Get-Wallpaper)" }
function Get-Wallpaper { (Get-ItemProperty 'HKCU:\Control Panel\Desktop').Wallpaper }
function Set-Contrast([bool]$On) {
    if (-not [HighContrast]::Set($On)) { throw 'Windows refused the contrast theme' }
    for ($i = 0; $i -lt 100 -and [HighContrast]::On() -ne $On; $i++) { Start-Sleep -Milliseconds 100 }
}
if ([HighContrast]::On()) { throw 'a contrast theme is on already; switch it off first' }
New-Item -ItemType Directory -Force $Out | Out-Null
$before = Get-Theme; $paper = Get-Wallpaper; $sum = @{ 0 = 0; 1 = 0; 3 = 0 }
try {
    for ($n = 1; $n -le $Times; $n++) {
        if ($Switch) { Set-Contrast $true; Start-Sleep $After }
        $name = "$($FirstRow ? 'first-' : '')$($Switch ? 'contrast' : 'plain')-$n"
        $r = @(& $Exe ($FirstRow ? '--first-row' : "--phone=$Out\$name.png") 2>&1 | ForEach-Object { "$_" }); $code = $LASTEXITCODE
        $r | Set-Content "$Out\$name.log" -Encoding utf8
        $sum[$code -in 0, 3 ? $code : 1]++
        "$name  $(@('passed', 'FAILED', '', 'interrupted')[$code -in 0, 3 ? $code : 1])  $($r[-1])"; $r -match '^FAIL|^INTERRUPTED' | ForEach-Object { "      $_" }
        if ($Switch) { Set-Contrast $false; Start-Sleep $After }
        if ($code -eq 3) { break } # somebody is at the computer
    }
} finally {
    if ([HighContrast]::On()) { Set-Contrast $false; Start-Sleep $After }
    if ((Get-Wallpaper) -ne $paper) { $null = [HighContrast]::Wallpaper($paper) } # a contrast theme can drop it
}
$now = Get-Theme; "theme as before: $($now -eq $before)$($now -eq $before ? '' : "  was $before, is $now")"
"$($sum[0] + $sum[1] + $sum[3]) runs: $($sum[0]) passed, $($sum[1]) failed, $($sum[3]) interrupted"
exit ($sum[1] ? 1 : $sum[3] ? 3 : 0)
