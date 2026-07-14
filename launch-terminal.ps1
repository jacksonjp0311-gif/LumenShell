$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$chromeLog = Join-Path $env:TEMP "lumenshell-chrome-$PID.log"
function Write-ChromeLog([string]$message) {
    Add-Content -LiteralPath $chromeLog -Value ("{0:O} {1}" -f [DateTime]::Now, $message) -ErrorAction SilentlyContinue
}
trap {
    Write-ChromeLog ("fatal: {0}" -f ($_ | Out-String))
    break
}
Write-ChromeLog 'launcher started'

# Launch the existing release binary immediately. Never block the icon on
# `cargo build` — rebuilds hang (locks / long compiles) and make Lumen look dead.
# Rebuild explicitly: run.cmd, or: cargo build --release
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$releaseExe = Join-Path $root 'target\release\lumen.exe'
$debugExe = Join-Path $root 'target\debug\lumen.exe'

if (-not (Test-Path -LiteralPath $releaseExe)) {
    if (Test-Path -LiteralPath $debugExe) {
        Write-ChromeLog 'release missing — using debug lumen.exe'
        $releaseExe = $debugExe
    } else {
        Write-ChromeLog "missing binary: $releaseExe"
        throw "Lumen binary not found. From LumenShell run: cargo build --release"
    }
}
Write-ChromeLog ("using binary: {0}" -f $releaseExe)

$terminal = Get-AppxPackage Microsoft.WindowsTerminal |
    Sort-Object Version -Descending |
    Select-Object -First 1
Write-ChromeLog 'terminal package resolved'

if (-not $terminal) {
    & $releaseExe
    exit $LASTEXITCODE
}

$terminalExe = Join-Path $terminal.InstallLocation 'WindowsTerminal.exe'
$windowTitle = "LumenShell-$PID"
$terminalArgs = @(
    '--window', 'new', '--focus', '--size', '145,38',
    'new-tab', '--profile', 'LumenShell',
    '--startingDirectory', ('"' + $root + '"'),
    '--title', $windowTitle, '--suppressApplicationTitle'
)
Start-Process -FilePath $terminalExe -ArgumentList $terminalArgs | Out-Null
Write-ChromeLog 'terminal process started'

Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase
Write-ChromeLog 'WPF assemblies loaded'
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LumenWindow {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attribute, out RECT r, int size);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ReleaseCapture();
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
}
'@
Write-ChromeLog 'native window bridge loaded'

$script:terminalHwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 400 -and $script:terminalHwnd -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 75
    $terminalProcess = Get-Process WindowsTerminal -ErrorAction SilentlyContinue |
        Where-Object { $_.MainWindowTitle -eq $windowTitle } |
        Select-Object -First 1
    if ($terminalProcess -and $terminalProcess.MainWindowHandle -ne 0) {
        $script:terminalHwnd = [IntPtr]$terminalProcess.MainWindowHandle
    }
}
if ($script:terminalHwnd -eq [IntPtr]::Zero) {
    Write-ChromeLog 'timed out waiting for the Terminal window handle'
    exit 1
}
Write-ChromeLog ("terminal handle acquired: {0}" -f $script:terminalHwnd)

[xml]$xaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        WindowStyle="None" AllowsTransparency="True" Background="Transparent"
        ShowInTaskbar="False" ShowActivated="False" ResizeMode="NoResize" Topmost="True" Height="38">
  <Window.Resources>
    <Style x:Key="LumenButton" TargetType="Button">
      <Setter Property="Width" Value="34"/>
      <Setter Property="Height" Value="24"/>
      <Setter Property="Margin" Value="3,0"/>
      <Setter Property="Foreground" Value="#DCE6F0"/>
      <Setter Property="Background" Value="#182C3A"/>
      <Setter Property="BorderBrush" Value="#50646E82"/>
      <Setter Property="BorderThickness" Value="1"/>
      <Setter Property="Cursor" Value="Hand"/>
      <Setter Property="FontFamily" Value="Cascadia Mono"/>
      <Setter Property="FontSize" Value="13"/>
      <Setter Property="Template">
        <Setter.Value>
          <ControlTemplate TargetType="Button">
            <Border x:Name="Shell" Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}"
                    BorderThickness="{TemplateBinding BorderThickness}" CornerRadius="7">
              <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
            </Border>
            <ControlTemplate.Triggers>
              <Trigger Property="IsMouseOver" Value="True">
                <Setter TargetName="Shell" Property="Background" Value="#284D61"/>
                <Setter TargetName="Shell" Property="BorderBrush" Value="#00DCFF"/>
              </Trigger>
              <Trigger Property="IsPressed" Value="True">
                <Setter TargetName="Shell" Property="Opacity" Value="0.72"/>
              </Trigger>
            </ControlTemplate.Triggers>
          </ControlTemplate>
        </Setter.Value>
      </Setter>
    </Style>
  </Window.Resources>
  <Border BorderBrush="#E000DCFF" BorderThickness="1,1,1,1" CornerRadius="10,10,0,0">
    <Border.Background>
      <LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
        <GradientStop Color="#F20A1B27" Offset="0"/>
        <GradientStop Color="#F20A3548" Offset="0.55"/>
        <GradientStop Color="#F20A2232" Offset="1"/>
      </LinearGradientBrush>
    </Border.Background>
    <Grid>
      <Border Name="DragSurface" Background="Transparent" Margin="7,3,126,3" Cursor="SizeAll"/>
      <StackPanel Orientation="Horizontal" HorizontalAlignment="Left" VerticalAlignment="Center" Margin="15,0,0,0" IsHitTestVisible="False">
        <TextBlock Text="&#x2726;" Foreground="#00DCFF" FontFamily="Cascadia Mono" FontSize="14" FontWeight="Bold"/>
        <TextBlock Text="  LUMENSHELL" Foreground="#DCE6F0" FontFamily="Cascadia Mono" FontSize="11" FontWeight="SemiBold"/>
        <TextBlock Text="  /  LIGHT THROUGH THE GEOMETRY" Foreground="#7F9CAB" FontFamily="Cascadia Mono" FontSize="9" VerticalAlignment="Center"/>
      </StackPanel>
      <StackPanel Orientation="Horizontal" HorizontalAlignment="Right" VerticalAlignment="Center" Margin="0,0,8,0">
        <Button Name="MinButton" Style="{StaticResource LumenButton}" Content="&#x2014;" ToolTip="Minimize" BorderBrush="#00DCFF"/>
        <Button Name="MaxButton" Style="{StaticResource LumenButton}" Content="&#x25C7;" ToolTip="Expand / restore" BorderBrush="#508CFF"/>
        <Button Name="CloseButton" Style="{StaticResource LumenButton}" Content="&#x00D7;" ToolTip="Close" BorderBrush="#50DC8C"/>
      </StackPanel>
    </Grid>
  </Border>
</Window>
'@

$reader = New-Object System.Xml.XmlNodeReader $xaml
$overlay = [Windows.Markup.XamlReader]::Load($reader)
$close = $overlay.FindName('CloseButton')
$max = $overlay.FindName('MaxButton')
$min = $overlay.FindName('MinButton')
$drag = $overlay.FindName('DragSurface')

$close.Add_Click({
    # Close both surfaces as one unit. Posting WM_CLOSE first lets Terminal
    # finish normally; closing our owned chrome removes it without a 5s tail.
    [LumenWindow]::PostMessage($script:terminalHwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    $overlay.Close()
})
$max.Add_Click({
    $command = if ([LumenWindow]::IsZoomed($script:terminalHwnd)) { 0xF120 } else { 0xF030 }
    [LumenWindow]::PostMessage($script:terminalHwnd, 0x0112, [IntPtr]$command, [IntPtr]::Zero) | Out-Null
})
$min.Add_Click({
    [LumenWindow]::PostMessage($script:terminalHwnd, 0x0112, [IntPtr]0xF020, [IntPtr]::Zero) | Out-Null
})
$drag.Add_PreviewMouseLeftButtonDown({
    # Transfer the active mouse press from the overlay to Terminal's caption.
    # ReleaseCapture is what makes this a normal press-hold-drag interaction.
    [LumenWindow]::SetForegroundWindow($script:terminalHwnd) | Out-Null
    [LumenWindow]::ReleaseCapture() | Out-Null
    # Post instead of Send: Send blocks this overlay's dispatcher for the
    # entire native move loop, which is what allowed the bar to detach.
    [LumenWindow]::PostMessage($script:terminalHwnd, 0x00A1, [IntPtr]2, [IntPtr]::Zero) | Out-Null
})

$overlay.Add_SourceInitialized({
    $helper = New-Object System.Windows.Interop.WindowInteropHelper $overlay
    $script:overlayHwnd = $helper.Handle
    # Establish a real Win32 owner relationship so minimize, z-order and close
    # lifecycle are tied to Terminal rather than behaving as two loose windows.
    $helper.Owner = $script:terminalHwnd
})

$script:missingWindowTicks = 0
$timer = New-Object Windows.Threading.DispatcherTimer
$timer.Interval = [TimeSpan]::FromMilliseconds(16)
$overlay.Add_Closed({
    Write-ChromeLog 'overlay closed'
    $timer.Stop()
    [Windows.Threading.Dispatcher]::CurrentDispatcher.BeginInvokeShutdown([Windows.Threading.DispatcherPriority]::Background)
})
$timer.Add_Tick({
    # Windows Terminal may replace its top-level HWND while entering focus mode.
    # Reacquire it by the launcher's unique title instead of killing the chrome.
    if ([LumenWindow]::IsWindow($script:terminalHwnd)) {
        $script:missingWindowTicks = 0
    } else {
        $candidateProcess = Get-Process WindowsTerminal -ErrorAction SilentlyContinue |
            Where-Object { $_.MainWindowTitle -eq $windowTitle } |
            Select-Object -First 1
        $candidate = if ($candidateProcess) { [IntPtr]$candidateProcess.MainWindowHandle } else { [IntPtr]::Zero }
        if ($candidate -ne [IntPtr]::Zero) {
            $script:terminalHwnd = $candidate
            $script:missingWindowTicks = 0
        } else {
            $script:missingWindowTicks++
            if ($script:missingWindowTicks -gt 100) {
                Write-ChromeLog 'terminal handle missing for five seconds; closing overlay'
                $overlay.Close()
            }
            return
        }
    }
    if ([LumenWindow]::IsIconic($script:terminalHwnd)) {
        $overlay.Opacity = 0
        $overlay.IsHitTestVisible = $false
        return
    }
    $foreground = [LumenWindow]::GetForegroundWindow()
    if ($foreground -ne $script:terminalHwnd -and $foreground -ne $script:overlayHwnd) {
        # Keep the owned chrome transparent and click-through whenever another
        # application is active, so it never floats above unrelated windows.
        $overlay.Opacity = 0
        $overlay.IsHitTestVisible = $false
        return
    }
    $overlay.Opacity = 1
    $overlay.IsHitTestVisible = $true
    $rect = New-Object LumenWindow+RECT
    # DWMWA_EXTENDED_FRAME_BOUNDS (9) excludes Windows' invisible resize
    # margins, which previously made the blue bar overhang on both sides.
    $frameResult = [LumenWindow]::DwmGetWindowAttribute(
        $script:terminalHwnd, 9, [ref]$rect, 16
    )
    if ($frameResult -ne 0) {
        [LumenWindow]::GetWindowRect($script:terminalHwnd, [ref]$rect) | Out-Null
    }
    if ($rect.Right -gt $rect.Left) {
        $dpi = [LumenWindow]::GetDpiForWindow($script:terminalHwnd)
        $scale = if ($dpi -gt 0) { $dpi / 96.0 } else { 1.0 }
        $overlay.Left = $rect.Left / $scale
        $overlay.Top = $rect.Top / $scale
        $overlay.Width = ($rect.Right - $rect.Left) / $scale
    }
})
$timer.Start()
Write-ChromeLog 'showing overlay'
$overlay.Show()
[Windows.Threading.Dispatcher]::Run()
Write-ChromeLog 'dispatcher loop ended'
