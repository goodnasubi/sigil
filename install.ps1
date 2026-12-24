# Sigil プレビュー版（Windows）。導入は対象の Release 公開後に有効です。
# .\install.ps1
# $env:SIGIL_VERSION = 'v0.1.0-preview.1'; .\install.ps1
# $env:SIGIL_DRY_RUN = '1'; .\install.ps1  # 取得・配置せず対象を確認
$ErrorActionPreference = 'Stop'

# エミュレーション中のプロセスではなく CPU を確認する（Win32_Processor の 9 は x64）。
if ([Environment]::OSVersion.Platform -ne 'Win32NT') { throw 'Windows 専用です。' }
$Arch = (Get-CimInstance -ClassName Win32_Processor | Select-Object -First 1).Architecture
if ($Arch -ne 9) {
    throw "未対応の環境です: Windows x86_64 が必要です ($Arch)"
}

$Version = if ($env:SIGIL_VERSION) { $env:SIGIL_VERSION } else { 'v0.1.0-preview.1' }
$Dir = if ($env:SIGIL_INSTALL_DIR) { $env:SIGIL_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'sigil\bin' }
$Exe = Join-Path $Dir 'sigil.exe'
$Target = 'x86_64-pc-windows-msvc'
$Asset = "sigil-$Target.zip"
$Base = "https://github.com/goodnasubi/sigil/releases/download/$Version"
Write-Host "対象: $Target"
Write-Host "取得元: $Base/$Asset"
Write-Host "配置先: $Exe"
if ($env:SIGIL_DRY_RUN -eq '1') { return }

$Tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $Tmp | Out-Null
try {
    $Zip = Join-Path $Tmp $Asset
    $Checksums = Join-Path $Tmp 'checksums.txt'
    Invoke-WebRequest -UseBasicParsing -Uri "$Base/$Asset" -OutFile $Zip
    Invoke-WebRequest -UseBasicParsing -Uri "$Base/checksums.txt" -OutFile $Checksums

    $Expected = @(foreach ($Line in Get-Content -LiteralPath $Checksums) {
        if ($Line -cmatch "^([0-9a-fA-F]{64})\s+$([regex]::Escape($Asset))$") {
            $Matches[1]
        }
    })
    if ($Expected.Count -ne 1) { throw "checksums.txt で $Asset の行を一意に特定できません。" }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $Zip).Hash -ne $Expected[0]) {
        throw 'チェックサムが一致しません。'
    }

    Expand-Archive -LiteralPath $Zip -DestinationPath $Tmp
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
    Copy-Item -LiteralPath (Join-Path $Tmp 'sigil.exe') -Destination $Exe -Force
    & $Exe --version
    if ($LASTEXITCODE -ne 0) { throw 'sigil --version に失敗しました。' }
    if (($env:PATH -split ';') -notcontains $Dir) {
        Write-Host "$Dir をユーザー環境変数 PATH に追加してください。"
    }
} finally {
    Remove-Item -LiteralPath $Tmp -Recurse -Force
}
