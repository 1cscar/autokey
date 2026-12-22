# Builds apps/Program.cs into -Out and runs it against the installed product. Needs the WebView2 NuGet package (restored by windows/settings-ui) and
# the C# compiler of Visual Studio Build Tools. -Shots saves a picture of the test window for each field.
param([Parameter(Mandatory)][string]$Out, [switch]$Shots, [switch]$Trace, [switch]$Modes, [switch]$Quick, [switch]$Other, [switch]$BuildOnly, [string]$Only)
$ErrorActionPreference = 'Stop'
$csc = Get-Item "C:\Program Files*\Microsoft Visual Studio\2022\*\MSBuild\Current\Bin\Roslyn\csc.exe" | Select-Object -First 1
$pkg = Get-ChildItem "$env:USERPROFILE\.nuget\packages\microsoft.web.webview2" | Sort-Object { [version]$_.Name } | Select-Object -Last 1
New-Item -ItemType Directory -Force $Out | Out-Null
$lib = Join-Path $pkg.FullName 'lib\net462'
Copy-Item "$lib\*.dll", (Join-Path $pkg.FullName 'runtimes\win-x64\native\WebView2Loader.dll') $Out -Force
$fw = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
& $csc.FullName /nologo /platform:x64 "/out:$Out\apps-harness.exe" /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll "/r:$fw\WPF\PresentationFramework.dll" "/r:$fw\WPF\PresentationCore.dll" "/r:$fw\WPF\WindowsBase.dll" "/r:$fw\WPF\WindowsFormsIntegration.dll" /r:System.Xaml.dll "/r:$Out\Microsoft.Web.WebView2.Core.dll" "/r:$Out\Microsoft.Web.WebView2.WinForms.dll" "$PSScriptRoot\Program.cs"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if ($BuildOnly) { exit 0 }
$run = @(); if ($Shots) { $run += $Out }; if ($Trace) { $run += '--trace' }; if ($Modes) { $run += '--modes' }; if ($Quick) { $run += '--quick' }; if ($Other) { $run += '--other-language' }; if ($Only) { $run += "--only=$Only" }
& "$Out\apps-harness.exe" @run
exit $LASTEXITCODE
