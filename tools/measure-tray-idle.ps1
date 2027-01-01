param([Parameter(Mandatory)][string]$Exe, [string]$Mode='--smoke-tray-idle', [int]$SampleMs=3000)
$ErrorActionPreference='Stop'
if ($Mode -notin @('--smoke-idle','--smoke-tray-idle')) {throw 'Only isolated smoke modes are permitted'}
$exeFile=(Resolve-Path -LiteralPath $Exe).Path
Add-Type -Namespace KSPerf -Name Window -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hWnd, int cmd);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
private delegate bool WindowEnum(IntPtr hwnd,IntPtr data);
[System.Runtime.InteropServices.DllImport("user32.dll")] private static extern bool EnumWindows(WindowEnum cb,IntPtr data);
[System.Runtime.InteropServices.DllImport("user32.dll",CharSet=System.Runtime.InteropServices.CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd,System.Text.StringBuilder name,int size);
[System.Runtime.InteropServices.DllImport("user32.dll")] private static extern bool PostMessage(IntPtr hwnd,uint msg,IntPtr wp,IntPtr lp);
public static IntPtr FindOwned(uint id,string className){IntPtr handle=IntPtr.Zero;EnumWindows((hwnd,data)=>{uint pid;GetWindowThreadProcessId(hwnd,out pid);if(pid==id){var name=new System.Text.StringBuilder(128);GetClassName(hwnd,name,128);if(name.ToString()==className){handle=hwnd;return false;}}return true;},IntPtr.Zero);return handle;} public static bool RestoreOwnTray(uint id){var handle=FindOwned(id,"KuroSenseNativeTrayWindow");return handle!=IntPtr.Zero&&PostMessage(handle,0x8000+41,IntPtr.Zero,(IntPtr)0x0202);}
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd,out uint pid);
'@
$dir=Join-Path ([System.IO.Path]::GetTempPath()) ('KuroSense-TrayQA-'+[guid]::NewGuid())
New-Item -ItemType Directory -Path $dir|Out-Null
$p=Start-Process -FilePath $exeFile -ArgumentList @($Mode) -PassThru -WorkingDirectory $dir -WindowStyle Hidden
try {
 $h=[intptr]::Zero
 for($i=0;$i -lt 100 -and !$p.HasExited;$i++){Start-Sleep -Milliseconds 50;$p.Refresh();$h=[KSPerf.Window]::FindOwned($p.Id,"Window Class");if($h -ne [intptr]::Zero){break}}
 if($h -eq [intptr]::Zero){throw 'Synthetic main window did not open'}
 [uint32]$owner=0;$tid=[KSPerf.Window]::GetWindowThreadProcessId($h,[ref]$owner)
 if($owner -ne $p.Id){throw 'Refusing to manipulate a different window'}
 Start-Sleep -Milliseconds 1300
 [void][KSPerf.Window]::ShowWindowAsync($h,7)
 if ($Mode -eq '--smoke-idle') {Start-Sleep -Milliseconds 200;[void][KSPerf.Window]::ShowWindowAsync($h,0)}
 for($i=0;$i -lt 40 -and [KSPerf.Window]::IsWindowVisible($h);$i++){Start-Sleep -Milliseconds 25}
 if([KSPerf.Window]::IsWindowVisible($h)){throw 'Synthetic window did not hide'}
 Start-Sleep -Milliseconds 350
 $p.Refresh();$before=$p.TotalProcessorTime;$clock=[Diagnostics.Stopwatch]::StartNew()
 Start-Sleep -Milliseconds $SampleMs
 $p.Refresh();$cpuMs=($p.TotalProcessorTime-$before).TotalMilliseconds;$elapsed=$clock.Elapsed.TotalMilliseconds
 Write-Host ('hidden sample {0:N0} ms: CPU {1:N3} ms; {2:N3}% of machine' -f $elapsed,$cpuMs,(100*$cpuMs/$elapsed/[Environment]::ProcessorCount))
 if([KSPerf.Window]::IsWindowVisible($h)){throw 'Unexpected native restore'}
 if ($Mode -eq '--smoke-tray-idle') {if(![KSPerf.Window]::RestoreOwnTray($owner)){throw 'Owned tray restore failed'}}else{[void][KSPerf.Window]::ShowWindowAsync($h,4)}
 for($i=0;$i -lt 40 -and ![KSPerf.Window]::IsWindowVisible($h);$i++){Start-Sleep -Milliseconds 25}
 if(![KSPerf.Window]::IsWindowVisible($h)){throw 'Restore failed'}
 if(!$p.WaitForExit(13000)){throw 'Smoke app failed to exit after restoring'}
 if($p.ExitCode -ne 0){throw "Smoke exit $($p.ExitCode)"}
 if(!(Test-Path -LiteralPath "$dir\idle-render-report.json")){throw 'No real smoke completion report'}
 $report=(Get-Content -LiteralPath "$dir\idle-render-report.json" -Raw)|ConvertFrom-Json
 if ($Mode -eq '--smoke-tray-idle' -and ($report.hidden_at_exit -or $report.hidden_ticks -lt 1)){throw 'No hidden tick or restore acknowledgement'}
 [pscustomobject]@{exe=$exeFile;pid=$owner;uiThread=$tid;mode=$Mode;sampleMs=[math]::Round($elapsed);cpuMs=$cpuMs;oneCorePercent=[math]::Round(100*$cpuMs/$elapsed,2);totalPercent=[math]::Round(100*$cpuMs/$elapsed/[Environment]::ProcessorCount,3);restored=$true;report=$report}|ConvertTo-Json
} finally {
 if(!$p.HasExited){$p.Kill();[void]$p.WaitForExit(3000)}
 $p.Dispose()
}
