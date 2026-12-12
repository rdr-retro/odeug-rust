[CmdletBinding()]
param(
  [string]$Exe = '',
  [string]$DataDir = (Join-Path $env:TEMP 'odeug-input-e2e'),
  [string]$OutputDir = (Join-Path $env:TEMP 'odeug-input-captures'),
  [switch]$ResetData,
  [switch]$SkipPersistCheck,
  [switch]$CheckImages,
  [switch]$CheckPauseMenu,
  [string]$WindowPrefix = 'odeug |'
)

$ErrorActionPreference = 'Stop'
$projectRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

if (-not ('InputE2EWin' -as [type])) {
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class InputE2EWin {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Ri,B; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref R p);
  public static void ForceForeground(IntPtr h) {
    IntPtr fg = GetForegroundWindow();
    uint fgPid; uint fgThread = GetWindowThreadProcessId(fg, out fgPid);
    uint myThread = GetCurrentThreadId();
    if (fgThread != myThread) AttachThreadInput(myThread, fgThread, true);
    BringWindowToTop(h);
    ShowWindow(h, 9);
    SetForegroundWindow(h);
    if (fgThread != myThread) AttachThreadInput(myThread, fgThread, false);
  }
  public static IntPtr Find(string prefix) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true;
      StringBuilder sb = new StringBuilder(512);
      GetWindowText(h, sb, 512);
      if (sb.ToString().StartsWith(prefix)) { found = h; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
}

Add-Type -AssemblyName System.Drawing

if ([string]::IsNullOrWhiteSpace($Exe)) {
  $cargoTarget = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $projectRoot 'target' }
  $Exe = Join-Path $cargoTarget 'debug/odeug-rust.exe'
}
if (-not (Test-Path -LiteralPath $Exe)) {
  throw "No se encontrÃ³ el ejecutable: $Exe. Compila primero o pasa -Exe."
}
if ($ResetData -and (Test-Path -LiteralPath $DataDir)) {
  Remove-Item -LiteralPath $DataDir -Recurse -Force
}
New-Item -ItemType Directory -Path $DataDir -Force | Out-Null
New-Item -ItemType Directory -Path $OutputDir -Force | Out-Null
$env:ODEUG_DATA_DIR = $DataDir
Remove-Item Env:ODEUG_PROFILE -ErrorAction SilentlyContinue

$window = [IntPtr]::Zero
$process = $null

function Start-Game {
  Get-Process odeug-rust -ErrorAction SilentlyContinue | Stop-Process -Force
  $script:stderrLog = Join-Path $OutputDir 'odeug-stderr.log'
  $stdoutLog = Join-Path $OutputDir 'odeug-stdout.log'
  $script:process = Start-Process -FilePath $Exe -WorkingDirectory $projectRoot -PassThru `
    -RedirectStandardError $script:stderrLog -RedirectStandardOutput $stdoutLog
  $script:window = [IntPtr]::Zero
  for ($i = 0; $i -lt 90; $i++) {
    Start-Sleep -Milliseconds 200
    $script:window = [InputE2EWin]::Find($WindowPrefix)
    if ($script:window -ne [IntPtr]::Zero) {
      $origin = Get-ClientOrigin
      if ($origin.W -gt 0 -and $origin.H -gt 0) { break }
    }
  }
  if ($script:window -eq [IntPtr]::Zero) { throw 'No apareciÃ³ la ventana del juego.' }
  Start-Sleep -Milliseconds 4200
  [void][InputE2EWin]::ForceForeground($script:window)
  Start-Sleep -Milliseconds 300
}

function Stop-Game {
  if ($script:process -and -not $script:process.HasExited) {
    Stop-Process -Id $script:process.Id -Force
  }
  Get-Process odeug-rust -ErrorAction SilentlyContinue | Stop-Process -Force
  if ($script:process) { $script:process.WaitForExit() }
  Start-Sleep -Milliseconds 250
}

function Get-ClientOrigin {
  $rect = New-Object InputE2EWin+R
  [void][InputE2EWin]::GetClientRect($script:window, [ref]$rect)
  $point = New-Object InputE2EWin+R
  $point.L = 0; $point.T = 0
  [void][InputE2EWin]::ClientToScreen($script:window, [ref]$point)
  @{ X = $point.L; Y = $point.T; W = $rect.Ri; H = $rect.B }
}

function Click-Ui([double]$ux, [double]$uy) {
  $origin = Get-ClientOrigin
  $x = [int]($origin.X + $ux * $origin.W / 1024.0)
  $y = [int]($origin.Y + $uy * $origin.H / 576.0)
  [void][InputE2EWin]::ForceForeground($script:window)
  [void][InputE2EWin]::SetCursorPos($x, $y)
  Start-Sleep -Milliseconds 80
  [InputE2EWin]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 40
  [InputE2EWin]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 300
}

function Press-Vk([byte]$vk) {
  [void][InputE2EWin]::ForceForeground($script:window)
  [InputE2EWin]::keybd_event($vk, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 90
  [InputE2EWin]::keybd_event($vk, 0, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 400
}

function Save-Capture([string]$name) {
  $origin = Get-ClientOrigin
  $bitmap = New-Object System.Drawing.Bitmap($origin.W, $origin.H)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $graphics.CopyFromScreen($origin.X, $origin.Y, 0, 0, (New-Object System.Drawing.Size($origin.W, $origin.H)))
  $graphics.Dispose()
  $path = Join-Path $OutputDir "$name.png"
  $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bitmap.Dispose()
  Write-Output "captured $name"
}

function Read-InputConfig([int]$TimeoutMs = 3000) {
  $path = Join-Path $DataDir 'config/input.json'
  $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
  do {
    if (Test-Path -LiteralPath $path) {
      try {
        return Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
      } catch {
        # El juego puede estar reemplazando el archivo; reintentar.
      }
    }
    Start-Sleep -Milliseconds 100
  } while ((Get-Date) -lt $deadline)
  throw "No se creó o no se pudo leer $path"
}

function Assert-ForwardBound([string]$phase) {
  $config = Read-InputConfig
  $forward = @($config.bindings.move_forward)
  $jump = @($config.bindings.jump)
  $pause = @($config.bindings.pause)
  if ($forward -notcontains 'key:81') {
    throw "${phase}: move_forward no conserva key:81 (Q): $($forward -join ', ')"
  }
  if ($jump -notcontains 'pad:0') {
    throw "${phase}: se perdiÃ³ el binding de mando de jump"
  }
  if ($pause -notcontains 'pad:7') {
    throw "${phase}: la pausa no quedÃ³ asignada a Start (pad:7): $($pause -join ', ')"
  }
  Write-Output "$phase OK: move_forward=Q, jump=pad:0 y pause=pad:7"
}

function Open-InputTab {
  Click-Ui 850 288
  # Las tarjetas se deslizan hacia su nueva posiciÃ³n; si se hace clic antes de
  # que terminen, la coordenada de Input todavÃ­a apunta a Video.
  Start-Sleep -Milliseconds 1000
  Click-Ui 915 288
  Start-Sleep -Milliseconds 500
}

function Enter-Game-And-Pause {
  Click-Ui 512 278
  Click-Ui 676 500
  Click-Ui 512 492
  Write-Output 'waiting for world build...'
  Start-Sleep -Milliseconds 6500
  Press-Vk 0x1B
  Start-Sleep -Milliseconds 650
}

function Read-ClientProperties {
  $path = Join-Path $DataDir 'config/client.properties'
  if (-not (Test-Path -LiteralPath $path)) { throw "No se creó $path" }
  $values = @{}
  foreach ($line in Get-Content -LiteralPath $path) {
    if ($line -match '^\s*([^#=]+)=(.*)$') {
      $values[$matches[1].Trim()] = $matches[2].Trim()
    }
  }
  return $values
}

function Wait-ClientProperty([string]$key, [int]$TimeoutMs = 3000) {
  $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
  do {
    try {
      $values = Read-ClientProperties
    } catch {
      $values = @{}
    }
    if ($values.ContainsKey($key)) { return $values }
    Start-Sleep -Milliseconds 100
  } while ((Get-Date) -lt $deadline)
  throw "PAUSE_MENU: la clave '$key' no apareció en client.properties"
}

function Assert-PauseScreenLog([string[]]$required) {
  $log = Get-Content -LiteralPath $script:stderrLog -ErrorAction SilentlyContinue
  $changes = @($log | Select-String '^SCREEN_CHANGE ' | ForEach-Object { $_.Line })
  foreach ($entry in $required) {
    if (-not ($changes -match [regex]::Escape($entry))) {
      throw "PAUSE_MENU: no se registró '$entry'. Cambios: $($changes -join ' | ')"
    }
  }
  Write-Output "PAUSE_MENU_SCREENS OK: $($required -join ' -> ')"
}

function Assert-MenuClickLog([string[]]$required) {
  $log = @(Get-Content -LiteralPath $script:stderrLog -ErrorAction SilentlyContinue)
  $clicks = @($log | Where-Object { $_ -like 'MENU_CLICK *' })
  foreach ($entry in $required) {
    if (-not ($clicks | Where-Object { $_.Contains($entry) })) {
      throw "PAUSE_MENU: no se registró '$entry'. Clics: $($clicks -join ' | ')"
    }
  }
  Write-Output "PAUSE_MENU_CLICKS OK: $($required.Count) botones distintos"
}

function Get-ContentSignature([string]$name) {
  $path = Join-Path $OutputDir "$name.png"
  $bitmap = [System.Drawing.Bitmap]::FromFile($path)
  $builder = New-Object System.Text.StringBuilder
  for ($y = 128; $y -lt 448; $y += 4) {
    for ($x = 272; $x -lt 812; $x += 4) {
      [void]$builder.Append($bitmap.GetPixel($x, $y).ToArgb().ToString('X8'))
    }
  }
  $bitmap.Dispose()
  return $builder.ToString()
}

try {
  Start-Game
  Enter-Game-And-Pause
  Open-InputTab

  $origin = Get-ClientOrigin
  Write-Output "client=$($origin.W)x$($origin.H) origin=$($origin.X),$($origin.Y)"

  Save-Capture 'input_page0'
  for ($page = 1; $page -lt 6; $page++) {
    Click-Ui 700 184
    Save-Capture "input_page$page"
  }

  if ($CheckImages) {
    $signatures = @()
    for ($page = 0; $page -lt 6; $page++) { $signatures += Get-ContentSignature "input_page$page" }
    $distinct = @($signatures | Select-Object -Unique).Count
    Write-Output "PAGES_DISTINCT=$distinct/6"
    if ($distinct -ne 6) { throw 'Las capturas de las pÃ¡ginas no son distintas en el Ã¡rea de contenido.' }
  }

  # De la pÃ¡gina 5 se vuelve a la 0 y despuÃ©s a Movement; la fila 1 es Forward.
  Click-Ui 700 184
  Click-Ui 700 184
  Click-Ui 700 226
  Press-Vk 0x51 # Q
  Save-Capture 'input_rebound'
  Assert-ForwardBound 'REBIND'

  if (-not $SkipPersistCheck) {
    Stop-Game
    Start-Game
    Enter-Game-And-Pause
    Open-InputTab
    # El clic derecho de la fila 1 incrementa Mouse Sensitivity y guarda el
    # archivo usando la configuraciÃ³n cargada, no los valores por defecto.
    Click-Ui 700 226
    Start-Sleep -Milliseconds 400
    Save-Capture 'input_reloaded'
    Assert-ForwardBound 'RELOAD'
    $reloaded = Read-InputConfig
    if ($reloaded.mouse_sensitivity -le 0.5) {
      throw "RELOAD: el clic en Mouse Sensitivity no guardÃ³ el valor cargado"
    }
    Write-Output "RELOAD mouse_sensitivity=$($reloaded.mouse_sensitivity)"
  }

  if ($CheckPauseMenu) {
    # En este punto estamos en Input. Done vuelve a PauseMenu porque el
    # dashboard se abrió desde la pausa.
    Click-Ui 700 392
    Start-Sleep -Milliseconds 500

    # Fila 0 de PauseMenu: Back to Game. Debe reanudar la partida.
    Click-Ui 536 145
    Start-Sleep -Milliseconds 600
    # Si se reanudó, Escape vuelve a abrir la pausa.
    Press-Vk 0x1B
    Start-Sleep -Milliseconds 500
    Save-Capture 'pause_game'

    # Navegación por teclado: bajar hasta Options y confirmar con Enter.
    Press-Vk 0x28
    Press-Vk 0x0D
    Start-Sleep -Milliseconds 500
    # Escape vuelve de Options a PauseMenu.
    Press-Vk 0x1B
    Start-Sleep -Milliseconds 400

    # Fila 1: Options (clic).
    Click-Ui 536 186
    Start-Sleep -Milliseconds 500
    Save-Capture 'pause_options'
    $beforeFov = Read-ClientProperties
    # Fila 0 de Options: FOV. Lado derecho incrementa y guarda.
    Click-Ui 700 246
    Start-Sleep -Milliseconds 350
    $afterFov = Read-ClientProperties
    if ([double]$afterFov['fovDegrees'] -le [double]$beforeFov['fovDegrees']) {
      throw "PAUSE_MENU: FOV no aumentó ($($beforeFov['fovDegrees']) -> $($afterFov['fovDegrees']))"
    }
    Write-Output "PAUSE_MENU FOV OK: $($beforeFov['fovDegrees']) -> $($afterFov['fovDegrees'])"

    # Fila 1: escala de interfaz con ratón. Como el cambio mueve la geometría,
    # las tres confirmaciones siguientes (teclado) completan el ciclo y dejan
    # la escala original para que el resto de clics siga siendo válido.
    $initialScale = $afterFov['guiScale']
    Click-Ui 700 288
    Start-Sleep -Milliseconds 350
    $afterScaleClick = Wait-ClientProperty 'guiScale'
    if ($afterScaleClick['guiScale'] -eq $initialScale) {
      throw "PAUSE_MENU: el clic en escala no cambió guiScale ($initialScale)"
    }
    for ($i = 0; $i -lt 3; $i++) {
      Press-Vk 0x0D
      Start-Sleep -Milliseconds 250
    }
    $afterScale = Read-ClientProperties
    if ($afterScale['guiScale'] -ne $initialScale) {
      throw "PAUSE_MENU: la escala no volvió a $initialScale (quedó $($afterScale['guiScale']))"
    }
    Write-Output "PAUSE_MENU GUI_SCALE OK: clic ($initialScale -> $($afterScaleClick['guiScale'])) y ciclo de vuelta a $initialScale"

    # Fila 2 de Options: Done -> PauseMenu.
    Click-Ui 700 330
    Start-Sleep -Milliseconds 500

    # Pestaña Options desde PauseMenu (tarjeta inmediata a la derecha).
    Click-Ui 850 288
    Start-Sleep -Milliseconds 500
    # Done devuelve a PauseMenu.
    Click-Ui 700 330
    Start-Sleep -Milliseconds 500

    # Pestaña Video (tarjeta derecha) -> VideoOptions.
    Click-Ui 900 288
    Start-Sleep -Milliseconds 800
    Save-Capture 'pause_video'

    # VSync y nubes; la resolución se prueba aparte porque cambia el tamaño de
    # ventana y con él la geometría del resto de clics.
    Click-Ui 700 214
    Start-Sleep -Milliseconds 250
    Click-Ui 700 322
    Start-Sleep -Milliseconds 350
    $afterClouds = Wait-ClientProperty 'showClouds'
    if ($afterClouds['showClouds'] -ne 'false') {
      throw "PAUSE_MENU: el botón Clouds no guardó showClouds=false ($($afterClouds['showClouds']))"
    }
    Write-Output 'PAUSE_MENU VSYNC/CLOUDS OK'

    # Done de Video -> Options.
    Click-Ui 700 377
    Start-Sleep -Milliseconds 500

    # Pestaña Game desde Options -> PauseMenu.
    Click-Ui 170 288
    Start-Sleep -Milliseconds 500
    # Volver a Video por pestaña y salir con Escape a Options.
    Click-Ui 900 288
    Start-Sleep -Milliseconds 500
    Press-Vk 0x1B
    Start-Sleep -Milliseconds 400

    # Pestaña Input desde Options -> InputOptions, y Done de vuelta a PauseMenu.
    Click-Ui 915 288
    Start-Sleep -Milliseconds 800
    Click-Ui 700 392
    Start-Sleep -Milliseconds 500

    # Fila 2 de PauseMenu: Quit to Title.
    Click-Ui 536 228
    Start-Sleep -Milliseconds 800
    Save-Capture 'pause_quit_title'

    Assert-PauseScreenLog @(
      'SCREEN_CHANGE from=PauseMenu to=Playing',
      'SCREEN_CHANGE from=Playing to=PauseMenu',
      'SCREEN_CHANGE from=PauseMenu to=Options',
      'SCREEN_CHANGE from=Options to=PauseMenu',
      'SCREEN_CHANGE from=PauseMenu to=VideoOptions',
      'SCREEN_CHANGE from=VideoOptions to=Options',
      'SCREEN_CHANGE from=Options to=InputOptions',
      'SCREEN_CHANGE from=InputOptions to=PauseMenu',
      'SCREEN_CHANGE from=PauseMenu to=MainMenu'
    )
    # Cada pestaña debe registrar su propio botón, no otro.
    Assert-MenuClickLog @(
      'MENU_CLICK screen=PauseMenu button=1 ',       # fila Options
      'MENU_CLICK screen=PauseMenu button=11 ',      # pestaña Options
      'MENU_CLICK screen=PauseMenu button=12 ',      # pestaña Video
      'MENU_CLICK screen=Options button=10 ',        # pestaña Game
      'MENU_CLICK screen=Options button=13 ',        # pestaña Input
      'MENU_CLICK screen=InputOptions button=105 '   # Done de Input
    )
    # Resolución: se prueba al final y desde Options del título porque cambia
    # el tamaño de ventana. Desde MainMenu -> Options -> pestaña Video.
    Click-Ui 480 415
    Start-Sleep -Milliseconds 500
    Click-Ui 850 288
    Start-Sleep -Milliseconds 800
    $beforeResolution = Get-ClientOrigin
    Click-Ui 700 268
    Start-Sleep -Milliseconds 900
    $afterResolution = Get-ClientOrigin
    if ($afterResolution.W -eq $beforeResolution.W -and $afterResolution.H -eq $beforeResolution.H) {
      throw "PAUSE_MENU: el botón Resolution no cambió la ventana ($($beforeResolution.W)x$($beforeResolution.H))"
    }
    Save-Capture 'pause_resolution'
    # Escape vuelve de Video a Options.
    Press-Vk 0x1B
    Start-Sleep -Milliseconds 400
    Write-Output "PAUSE_MENU RESOLUTION OK: $($beforeResolution.W)x$($beforeResolution.H) -> $($afterResolution.W)x$($afterResolution.H)"

    Write-Output 'PAUSE_MENU_OK'
  }

  Write-Output 'INPUT_E2E_OK'
}
finally {
  Stop-Game
}
