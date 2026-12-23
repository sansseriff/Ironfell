# Run from the signed-in desktop. Sample three points on the trial window only.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Probe {
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int X, Y, W, H; }
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref Point p);
    [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr w, ref Point p);
    [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr w, int flags);
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr w, out int id);
    [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr w);
    [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr w, IntPtr dc);
    [DllImport("gdi32.dll")] public static extern int GetPixel(IntPtr dc, int x, int y);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, int msg, int a, int b);
    public static string Sample(int id, bool click) {
        SetThreadDpiAwarenessContext((IntPtr)(-4));
        var w = FindWindow(null, "TD10 overlay trial");
        int owner;
        GetWindowThreadProcessId(w, out owner);
        if(owner != id) throw new Exception("trial window missing");
        Rect r;
        GetClientRect(w, out r);
        string result = r.W + "x" + r.H;
        var dc = GetDC(IntPtr.Zero);
        try {
            foreach (int k in new[]{1,5,7,2}) {
                Point p = new Point { X=r.W*k/8, Y=r.H/2 };
                ClientToScreen(w, ref p);
                var child = WindowFromPoint(p);
                if (GetAncestor(child, 2) != w) throw new Exception("trial obscured");
                if(k!=2) {
                    int c = GetPixel(dc,p.X,p.Y);
                    result += String.Format(" #{0:X2}{1:X2}{2:X2}",c&255,c>>8&255,c>>16&255);
                } else if(click) {
                    ScreenToClient(child, ref p);
                    int pos = (p.Y << 16) | p.X;
                    PostMessage(child,0x200,0,pos);
                    PostMessage(child,0x201,1,pos);
                    PostMessage(child,0x202,0,pos);
                    PostMessage(child,0x100,65,1);
                    PostMessage(child,0x101,65,1);
                }
            }
        } finally { ReleaseDC(IntPtr.Zero,dc); }
        return result;
    }
}
'@
$proc = Start-Process -PassThru -WindowStyle Hidden -FilePath "$PSScriptRoot\target\debug\overlay-trial.exe" -RedirectStandardOutput "$PSScriptRoot\native.log" -RedirectStandardError "$PSScriptRoot\err.log"
[void]$proc.Handle
try {
    foreach ($stage in 0,1,2) {
        $deadline = (Get-Date).AddSeconds(14)
        while (!(Select-String -Path native.log -Pattern "^stage $stage" -Quiet)) {
            if ($proc.HasExited -or (Get-Date) -gt $deadline) { throw "no stage $stage" }
            Start-Sleep -Milliseconds 80
        }
        Start-Sleep -Milliseconds 800
        $before = [Probe]::Sample($proc.Id,$true)
        "$stage before $before"
        if (!$before.EndsWith('#00FF00 #807F00 #0000FF')) { throw 'missing overlay' }
        Start-Sleep -Milliseconds 600
        $after = [Probe]::Sample($proc.Id,$false)
        "$stage after $after"
        if (!$after.EndsWith('#FF00FF #FF007F #0000FF')) { throw 'missing native response or overlay' }
        $log = Get-Content native.log -Raw
        if ($log -notmatch 'adapter Dx12 .* (DiscreteGpu|IntegratedGpu)') { throw 'missing hardware adapter' }
        if ($log -notmatch 'native \d+ \d+ scale ([\d.]+)') { throw 'missing native scale' }
        $scale = [double]$Matches[1]
        $width, $height = ($before -split ' ')[0] -split 'x'
        $w, $h = if ($stage -eq 0) { 480, 320 } else { 640, 400 }
        if ([math]::Abs($w*$scale-$width) -gt 1 -or [math]::Abs($h*$scale-$height) -gt 1) {
            throw 'wrong client size'
        }
        $events = ($log -split "stage $stage")[-1]
        if ($events -notmatch 'web keydown .* a true' -or $events -notmatch 'web pointerup .* true') {
            throw 'missing key or pointer release'
        }
        if ($events -notmatch 'web pointerdown \d+ \d+ ([\d.]+) ([\d.]+) ([\d.]+) +true') {
            throw 'missing pointer press'
        }
        $dpr = [double]$Matches[1]
        $zoom = if ($stage -eq 2) { 1.25 } else { 1 }
        if ([math]::Abs($dpr-$scale*$zoom) -gt 0.001 -or
            [math]::Abs($dpr*$Matches[2]-$width/4) -gt 1 -or
            [math]::Abs($dpr*$Matches[3]-$height/2) -gt 1) { throw 'wrong zoom or input coordinates' }
    }
    if (!$proc.WaitForExit(6000)) { throw "process did not close" }
    "exit " + $proc.ExitCode
    if ($proc.ExitCode -ne 0) { throw "unclean exit" }
} finally {
    if (!$proc.HasExited) { $proc.Kill() }
}
