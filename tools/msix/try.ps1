# Sign the MSIX with a certificate that only this computer trusts, install it, open Kestrel
# and remove it. Only for a computer that is thrown away afterwards, such as GitHub's.
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'This makes the computer trust a new certificate, so it only runs on GitHub.' }
$PSNativeCommandUseErrorActionPreference = $true
New-Item -ItemType Directory -Force out/tried | Out-Null
$file = (Get-Item out/pack/*.msix).FullName
$copy = "$env:RUNNER_TEMP\kestrel.msix"; Copy-Item $file $copy
$kit = Split-Path (Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object FullName | Select-Object -Last 1)
$publisher = if ($env:KESTREL_STORE_PUBLISHER) { $env:KESTREL_STORE_PUBLISHER } else { 'CN=Kestrel Test' }
$cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
    -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
Export-Certificate -Cert $cert -FilePath "$env:RUNNER_TEMP\kestrel.cer" | Out-Null
Import-Certificate "$env:RUNNER_TEMP\kestrel.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
& "$kit\signtool.exe" sign /fd SHA256 /sha1 $cert.Thumbprint $copy
Add-AppxPackage $copy
$app = Get-AppxPackage | Where-Object InstallLocation -Like '*Kestrel*'
"Installed $($app.PackageFullName) in $($app.InstallLocation)"
$alias = "$env:LOCALAPPDATA\Microsoft\WindowsApps\kestrel-launcher.exe"
if (-not (Test-Path $alias)) { throw 'The name for shortcuts is missing.' }
Start-Process "shell:AppsFolder\$($app.PackageFamilyName)!Kestrel"
Start-Sleep 25
$open = Get-Process kestrel-launcher -ErrorAction SilentlyContinue
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
$picture.Save("$pwd\out\tried\msix.png")
if (-not $open) { throw 'Kestrel closed by itself.' }
"It is open from $($open.Path)"
$open | Stop-Process; Start-Sleep 2
# A profile that the player made has to be where every other Kestrel finds it, and stay.
$data = "$env:LOCALAPPDATA\Kestrel"
Invoke-CommandInDesktopPackage -PackageFamilyName $app.PackageFamilyName -AppId Kestrel -Command cmd.exe `
    -Args "/c mkdir `"$data\tried`"" -PreventBreakaway
Start-Sleep 5
if (-not (Test-Path "$data\tried")) { throw 'What Kestrel writes is hidden from other programs, and would be lost.' }
Remove-AppxPackage $app.PackageFullName
if (Test-Path $alias) { throw 'The name for shortcuts is still there.' }
if (-not (Test-Path "$data\tried")) { throw 'Removing Kestrel also removed what the player has.' }
'Removed. What the player has is still there.'
