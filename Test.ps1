$ErrorActionPreference = 'Stop'
$compiler = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString()))
Push-Location $PSScriptRoot
try {
    $lib = "$env:UGII_BASE_DIR\NXBIN\managed"
    if (Test-Path "$lib\NXOpen.dll") {
        & $compiler /nologo /target:library "/out:$work\CncNxCheck.dll" "/lib:$lib" /r:NXOpen.dll,NXOpen.UF.dll,NXOpen.Utilities.dll CNC_Calculator.cs
        if ($LASTEXITCODE) { throw 'NX build failed' }
    }
    & $compiler /nologo /define:TEST "/out:$work\Tests.exe" CNC_Calculator.cs Tests.cs
    if ($LASTEXITCODE) { throw 'Test build failed' }
    & "$work\Tests.exe" "$work\settings.txt" "$PSScriptRoot\Scenarios.csv"
    if ($LASTEXITCODE) { throw 'Tests failed' }
} finally {
    Pop-Location
    foreach ($name in 'Tests.exe','settings.txt','CncNxCheck.dll') {
        $file = Join-Path $work.FullName $name
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    [IO.Directory]::Delete($work.FullName)
}
