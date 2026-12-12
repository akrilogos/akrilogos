param(
    [string]$InstallDir = (Join-Path $HOME '.local\bin')
)

$ErrorActionPreference = 'Stop'
$repo = 'akrilogos/akrilogos'

if (-not [Environment]::Is64BitOperatingSystem) {
    throw 'Akrilogos release binaries require 64-bit Windows.'
}

$api = "https://api.github.com/repos/$repo/releases/latest"
$release = Invoke-RestMethod -Uri $api
$tag = [string]$release.tag_name
if ($tag -notmatch '^v\d+\.\d+\.\d+$') {
    throw "Latest release has no stable version tag: $tag"
}

$package = "akrilogos-$tag-x86_64-pc-windows-msvc"
$archive = "$package.zip"
$base = "https://github.com/$repo/releases/download/$tag/$archive"
$tempDir = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tempDir | Out-Null
try {
    $archivePath = Join-Path $tempDir $archive
    $checksumPath = "$archivePath.sha256"
    Invoke-WebRequest -Uri $base -OutFile $archivePath
    Invoke-WebRequest -Uri "$base.sha256" -OutFile $checksumPath

    $expected = ((Get-Content -Raw $checksumPath).Trim() -split '\s+')[0]
    if ($expected -notmatch '^[0-9a-fA-F]{64}$') {
        throw 'Release checksum file is invalid.'
    }
    $actual = (Get-FileHash -Path $archivePath -Algorithm SHA256).Hash
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for $archive"
    }

    $unpackDir = Join-Path $tempDir 'unpacked'
    Expand-Archive -Path $archivePath -DestinationPath $unpackDir
    $binary = Join-Path (Join-Path $unpackDir $package) 'ak.exe'
    if (-not (Test-Path $binary -PathType Leaf)) {
        throw 'Release archive does not contain ak.exe.'
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item -Path $binary -Destination (Join-Path $InstallDir 'ak.exe') -Force

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $pathEntries = @($userPath -split ';' | Where-Object { $_ })
    if ($InstallDir -notin $pathEntries) {
        $newPath = (@($pathEntries) + $InstallDir) -join ';'
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
        $env:Path = "$InstallDir;$env:Path"
        Write-Output "Added $InstallDir to the user PATH. Open a new terminal to use it."
    }

    Write-Output "Installed $tag to $(Join-Path $InstallDir 'ak.exe')"
}
finally {
    Remove-Item -Path $tempDir -Recurse -Force -ErrorAction SilentlyContinue
}
