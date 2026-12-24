# リポジトリ直下から powershell.exe -NoProfile -File scripts/test-install.ps1
$ErrorActionPreference = 'Stop'
$Fixture = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $Fixture | Out-Null

function Invoke-WebRequest($Uri, $OutFile, [switch]$UseBasicParsing) {
    if ($env:SIGIL_DRY_RUN -eq '1') { throw 'dry-run 中の取得' }
    Copy-Item (Join-Path $Fixture ([IO.Path]::GetFileName($Uri))) $OutFile
}

function Assert-Rejected($Message) {
    try { & .\install.ps1 }
    catch {
        if (!$_.Exception.Message.Contains($Message)) { throw }
        Write-Host $_.Exception.Message
        return
    }
    throw "中止されませんでした: $Message"
}

try {
    $env:SIGIL_INSTALL_DIR = Join-Path $Fixture 'bin dir'
    $env:SIGIL_DRY_RUN = '1'
    $env:SIGIL_VERSION = $null
    $Asset = 'sigil-x86_64-pc-windows-msvc.zip'
    foreach ($Tag in 'v0.1.0-preview.1', 'v9.8.7') {
        if ($Tag -eq 'v9.8.7') { $env:SIGIL_VERSION = $Tag }
        $Output = & .\install.ps1 6>&1 | Out-String
        Write-Host $Output
        if (!$Output.Contains("https://github.com/goodnasubi/sigil/releases/download/$Tag/$Asset")) {
            throw '取得元が違います'
        }
    }
    if (Test-Path $env:SIGIL_INSTALL_DIR) { throw 'dry-run 中の配置' }
    # ARM64 の Architecture 値を模擬する。
    & {
        function Get-CimInstance($ClassName) { [pscustomobject]@{ Architecture = 12 } }
        Assert-Rejected '未対応'
    }

    $env:SIGIL_DRY_RUN = '0'
    $Dummy = Join-Path $Fixture 'sigil.exe'
    Add-Type -OutputAssembly $Dummy -OutputType ConsoleApplication -TypeDefinition @'
public class Dummy {
    public static int Main(string[] args) {
        return args.Length == 1 && args[0] == "--version" ? 0 : 1;
    }
}
'@
    $Zip = Join-Path $Fixture $Asset
    Compress-Archive -Path $Dummy -DestinationPath $Zip
    $Hash = (Get-FileHash $Zip).Hash.ToLowerInvariant()
    $Manifest = Join-Path $Fixture 'checksums.txt'
    New-Item -ItemType Directory -Path $env:SIGIL_INSTALL_DIR | Out-Null
    $Exe = Join-Path $env:SIGIL_INSTALL_DIR 'sigil.exe'
    Set-Content $Exe 'original'
    Set-Content $Manifest "$('0' * 64)  $Asset"
    Assert-Rejected '一致しません'
    Set-Content $Manifest "$Hash  other.zip"
    Assert-Rejected 'checksums.txt'
    if ((Get-Content $Exe -Raw).Trim() -ne 'original') { throw '照合失敗後に上書き' }
    Set-Content $Manifest "$Hash  $Asset"
    & .\install.ps1
    if ((Get-FileHash $Exe).Hash -ne (Get-FileHash $Dummy).Hash) { throw '配置失敗' }
} finally {
    Remove-Item -LiteralPath $Fixture -Recurse -Force
}
