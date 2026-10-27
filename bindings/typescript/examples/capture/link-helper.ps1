# Asks Windows for a BLE link's connection parameters on the capture page's behalf, and reads
# them back. serve.mjs runs it, one per device, and talks to it a line at a time:
#
#   open <device name>   find the connected BLE device of that name (as Web Bluetooth names it)
#   fast                 ask for Windows' throughput-optimized parameters (a 15 ms interval)
#   default              release that request: Windows chooses again
#   read                 the link's interval, latency, supervision timeout, PHY and MTU now
#   close                release everything and exit
#
# Each command answers with one line of JSON. Windows 11 only: Windows 10 has neither the request
# nor the reads (an error says so).
#
# Why: a web page cannot ask for a connection interval, and Windows gives Chrome's links 45-60 ms.
# That caps a Shimmer3R at about 30 KiB/s and makes a Shimmer3 at 256 Hz drop samples. Asked for
# 15 ms, as the Python host asks, the same Chrome link carries about 115 KiB/s.
#
# Run with -EncodedCommand, so no execution policy applies to it.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Devices.Bluetooth.BluetoothLEDevice, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.BluetoothLEPreferredConnectionParameters, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Bluetooth.GenericAttributeProfile.GattSession, Windows.Devices.Bluetooth, ContentType = WindowsRuntime]
$null = [Windows.Devices.Enumeration.DeviceInformation, Windows.Devices.Enumeration, ContentType = WindowsRuntime]

$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
  $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
  $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1

function Await($operation, [Type]$type) {
  $task = $asTask.MakeGenericMethod($type).Invoke($null, @($operation))
  $null = $task.Wait(10000)
  $task.Result
}

$device = $null
$request = $null
$asked = 'default'
$mtu = $null

function Phy($info) {
  if ($info.IsUncoded2MPhy) { '2M' } elseif ($info.IsUncoded1MPhy) { '1M' } elseif ($info.IsCodedPhy) { 'Coded' } else { '?' }
}

function Settings {
  if ($null -eq $device) { return @{ ok = $false; error = 'no device open' } }
  if ($device.ConnectionStatus -ne [Windows.Devices.Bluetooth.BluetoothConnectionStatus]::Connected) {
    return @{ ok = $true; connected = $false; asked = $asked }
  }
  $p = $device.GetConnectionParameters()
  $phy = $device.GetConnectionPhy()
  @{
    ok = $true; connected = $true; asked = $asked
    intervalMs = $p.ConnectionInterval * 1.25; latency = $p.ConnectionLatency; timeoutMs = $p.LinkTimeout * 10
    phyTx = Phy $phy.TransmitInfo; phyRx = Phy $phy.ReceiveInfo; mtu = $mtu
  }
}

function Release {
  if ($null -ne $request) { $request.Dispose(); $script:request = $null }
  $script:asked = 'default'
}

function Run([string]$line) {
  $verb, $arg = $line.Trim() -split ' ', 2
  switch ($verb) {
    'open' {
      $selector = [Windows.Devices.Bluetooth.BluetoothLEDevice]::GetDeviceSelectorFromConnectionStatus(
        [Windows.Devices.Bluetooth.BluetoothConnectionStatus]::Connected)
      $infos = Await ([Windows.Devices.Enumeration.DeviceInformation]::FindAllAsync($selector)) ([Windows.Devices.Enumeration.DeviceInformationCollection])
      # Exactly the name first; else one name the start of the other, as Windows and the
      # advertisement can differ in a suffix.
      $info = @($infos | Where-Object { $_.Name -eq $arg }) +
        @($infos | Where-Object { $_.Name -and ($arg.StartsWith($_.Name) -or $_.Name.StartsWith($arg)) }) | Select-Object -First 1
      if ($null -eq $info) { return @{ ok = $false; error = "no connected BLE device named $arg" } }
      $script:device = Await ([Windows.Devices.Bluetooth.BluetoothLEDevice]::FromIdAsync($info.Id)) ([Windows.Devices.Bluetooth.BluetoothLEDevice])
      # The MTU from a GATT session, closed at once: one held open keeps the link up after the page
      # has let it go.
      $session = Await ([Windows.Devices.Bluetooth.GenericAttributeProfile.GattSession]::FromDeviceIdAsync($device.BluetoothDeviceId)) ([Windows.Devices.Bluetooth.GenericAttributeProfile.GattSession])
      $script:mtu = $session.MaxPduSize
      $session.Dispose()
      return Settings
    }
    'fast' {
      if ($null -eq $device) { return @{ ok = $false; error = 'no device open' } }
      Release
      $script:request = $device.RequestPreferredConnectionParameters(
        [Windows.Devices.Bluetooth.BluetoothLEPreferredConnectionParameters]::ThroughputOptimized)
      $script:asked = 'fast'
      $s = Settings
      $s.requestStatus = "$($request.Status)"
      return $s
    }
    'default' { Release; return Settings }
    'read' { return Settings }
    'close' {
      Release
      if ($null -ne $device) { $device.Dispose(); $script:device = $null }
      return @{ ok = $true; closed = $true }
    }
    default { return @{ ok = $false; error = "unknown command $verb" } }
  }
}

while ($null -ne ($line = [Console]::In.ReadLine())) {
  try { $answer = Run $line } catch { $answer = @{ ok = $false; error = $_.Exception.Message } }
  [Console]::Out.WriteLine(($answer | ConvertTo-Json -Compress))
  [Console]::Out.Flush()
  if ($answer.closed) { break }
}
Release
if ($null -ne $device) { $device.Dispose() }
