# Refect installer for Windows.
#
# PowerShell 5.1 or newer:
#   irm https://raw.githubusercontent.com/wixisse/refect/main/install.ps1 | iex
# (raw.githubusercontent.com serves text/plain; GitHub Pages serves .ps1 files as
# application/octet-stream, which Windows PowerShell 5.1 cannot pipe to iex.)
#
# Optional environment variables:
#   REFECT_VERSION        Install a specific release (for example 0.4.10 or v0.4.10)
#   REFECT_MANIFEST_URL   Use another latest.json manifest (mirrors, testing)
#   REFECT_INSTALL_DIR    Install folder (default: %LOCALAPPDATA%\Programs\Refect)
#
# Downloads the official GitHub release zip, verifies its SHA-256 checksum from
# the release manifest, and installs per-user without administrator rights.

& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    $Repo = 'wixisse/refect'
    $DefaultManifestUrl = "https://github.com/$Repo/releases/latest/download/latest.json"

    function Get-PlatformEntry($Platforms, [string]$Name) {
        $Property = $Platforms.PSObject.Properties[$Name]
        if ($Property) { return $Property.Value }
        return $null
    }

    try {
        if ($PSVersionTable.PSVersion.Major -lt 5 -or ($PSVersionTable.PSVersion.Major -eq 5 -and $PSVersionTable.PSVersion.Minor -lt 1)) {
            throw 'PowerShell 5.1 or newer is required.'
        }
        # GitHub needs TLS 1.2 or newer. Windows PowerShell 5.1 can still default to TLS 1.0.
        try {
            [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        } catch { }

        $Version = ''
        if ($env:REFECT_VERSION) { $Version = $env:REFECT_VERSION.Trim() }
        $ManifestOverride = ''
        if ($env:REFECT_MANIFEST_URL) { $ManifestOverride = $env:REFECT_MANIFEST_URL.Trim() }

        if ($ManifestOverride) {
            $ManifestUrl = $ManifestOverride
        } elseif ($Version) {
            $Tag = $Version
            if ($Tag -match '^[vV]') { $Tag = $Tag.Substring(1) }
            $Tag = "v$Tag"
            if ($Tag -notmatch '^v[0-9A-Za-z._-]+$') { throw "Invalid version: $Version" }
            $ManifestUrl = "https://github.com/$Repo/releases/download/$Tag/latest.json"
        } else {
            $ManifestUrl = $DefaultManifestUrl
        }

        # Platform key used by latest.json.
        $Arch = ''
        try {
            $Arch = [string][System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
        } catch {
            $Arch = [string]$env:PROCESSOR_ARCHITECTURE
        }
        # A 32-bit PowerShell process on 64-bit Windows reports x86; use the native architecture.
        if ($Arch -match '^(x86|i[3-6]86)$' -and $env:PROCESSOR_ARCHITEW6432) {
            $Arch = [string]$env:PROCESSOR_ARCHITEW6432
        }
        switch ($Arch.ToUpperInvariant()) {
            'X64'   { $Platform = 'windows-x86_64' }
            'AMD64' { $Platform = 'windows-x86_64' }
            'ARM64' { $Platform = 'windows-aarch64' }
            default { throw "Unsupported Windows architecture: $Arch" }
        }

        $TempDir = Join-Path ([IO.Path]::GetTempPath()) ('refect-install-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Path $TempDir -Force | Out-Null
        try {
            $ManifestPath = Join-Path $TempDir 'latest.json'
            try {
                Invoke-WebRequest -Uri $ManifestUrl -OutFile $ManifestPath -UseBasicParsing
            } catch {
                throw "Could not download the release manifest from $ManifestUrl ($($_.Exception.Message))"
            }
            $Manifest = Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json
            if (-not $Manifest.version -or -not $Manifest.platforms) { throw 'The release manifest is incomplete.' }
            $ReleaseVersion = [string]$Manifest.version
            if ($ReleaseVersion -notmatch '^[0-9A-Za-z._-]+$') { throw "The release manifest has an invalid version: $ReleaseVersion" }

            $Entry = Get-PlatformEntry $Manifest.platforms $Platform
            if (-not $Entry -and $Platform -eq 'windows-aarch64') {
                # The manifest may spell the ARM64 key either way.
                $Entry = Get-PlatformEntry $Manifest.platforms 'windows-arm64'
            }
            if (-not $Entry -and $Platform -eq 'windows-aarch64') {
                # Older releases have no native Windows ARM64 build; x64 runs under Windows emulation.
                $Platform = 'windows-x86_64'
                $Entry = Get-PlatformEntry $Manifest.platforms $Platform
                if ($Entry) { Write-Host 'Note: this release has no native Windows ARM64 build; installing the x64 build (runs under emulation).' }
            }
            if (-not $Entry) { throw "Release $ReleaseVersion has no build for $Platform." }
            $Url = [string]$Entry.url
            $Sha = [string]$Entry.sha256
            if (-not $Url) { throw "Release $ReleaseVersion has no download URL for $Platform." }
            if ($Url -notmatch '^https://' -and -not $ManifestOverride) { throw "Refusing to download from a non-HTTPS address: $Url" }
            if ($Sha -notmatch '^[0-9a-fA-F]{64}$') { throw "Release $ReleaseVersion has an invalid checksum for $Platform." }
            if ($Url -notmatch '\.zip$') { throw "Unexpected release archive format for ${Platform}: $Url" }

            Write-Host "Installing Refect $ReleaseVersion ($Platform) for Windows"
            Write-Host '  Downloading archive...'
            $ZipPath = Join-Path $TempDir 'Refect.zip'
            try {
                Invoke-WebRequest -Uri $Url -OutFile $ZipPath -UseBasicParsing
            } catch {
                throw "Could not download the Refect archive ($($_.Exception.Message))"
            }
            Write-Host '  Verifying SHA-256...'
            $Actual = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($Actual -ne $Sha.ToLowerInvariant()) {
                throw 'Checksum mismatch. The download was not installed.'
            }

            $ExtractDir = Join-Path $TempDir 'extract'
            Expand-Archive -LiteralPath $ZipPath -DestinationPath $ExtractDir -Force
            $Staged = Join-Path $ExtractDir 'Refect'
            if (-not (Test-Path -LiteralPath (Join-Path $Staged 'Refect.exe'))) {
                throw 'The archive did not contain Refect.exe.'
            }

            if ($env:REFECT_INSTALL_DIR) {
                $InstallDir = $env:REFECT_INSTALL_DIR.Trim()
            } else {
                $LocalAppData = [Environment]::GetFolderPath('LocalApplicationData')
                if (-not $LocalAppData) { $LocalAppData = $env:LOCALAPPDATA }
                if (-not $LocalAppData) { throw 'Could not find the Local AppData folder.' }
                $InstallDir = Join-Path (Join-Path $LocalAppData 'Programs') 'Refect'
            }
            if (-not $InstallDir) { throw 'The install folder is empty.' }

            # Refuse to replace a running copy: a forced stop can leave Windows audio muted.
            $ExePath = Join-Path $InstallDir 'Refect.exe'
            if (Test-Path -LiteralPath $ExePath) {
                $Running = Get-Process -Name 'Refect' -ErrorAction SilentlyContinue
                $InUse = $false
                foreach ($Process in $Running) {
                    try {
                        if ($Process.Path -and ([IO.Path]::GetFullPath($Process.Path) -ieq [IO.Path]::GetFullPath($ExePath))) { $InUse = $true }
                    } catch { }
                }
                if ($InUse) {
                    throw 'Refect is running. Quit Refect from the tray, then run the installer again.'
                }
            }

            $Parent = Split-Path -Parent $InstallDir
            if ($Parent -and -not (Test-Path -LiteralPath $Parent)) {
                New-Item -ItemType Directory -Path $Parent -Force | Out-Null
            }
            $BackupDir = $null
            if (Test-Path -LiteralPath $InstallDir) {
                $BackupDir = $InstallDir + '.old-' + [Guid]::NewGuid().ToString('N').Substring(0, 8)
                try {
                    Move-Item -LiteralPath $InstallDir -Destination $BackupDir
                } catch {
                    throw "Could not replace the existing install in $InstallDir. Close programs using it and try again. ($($_.Exception.Message))"
                }
            }
            try {
                Write-Host "  Installing to $InstallDir ..."
                Move-Item -LiteralPath $Staged -Destination $InstallDir
            } catch {
                if ($BackupDir -and (Test-Path -LiteralPath $BackupDir) -and -not (Test-Path -LiteralPath $InstallDir)) {
                    try { Move-Item -LiteralPath $BackupDir -Destination $InstallDir } catch { }
                }
                throw "Could not move Refect into $InstallDir ($($_.Exception.Message))"
            }
            if ($BackupDir -and (Test-Path -LiteralPath $BackupDir)) {
                Remove-Item -LiteralPath $BackupDir -Recurse -Force -ErrorAction SilentlyContinue
            }

            # Remove Mark-of-the-Web from extracted files so Windows does not warn on every launch.
            try {
                Get-ChildItem -LiteralPath $InstallDir -Recurse -File -ErrorAction SilentlyContinue | Unblock-File -ErrorAction SilentlyContinue
            } catch { }

            # Per-user Start menu shortcut.
            $ShortcutPath = $null
            try {
                $Programs = [Environment]::GetFolderPath('Programs')
                if ($Programs) {
                    $ShortcutPath = Join-Path $Programs 'Refect.lnk'
                    $Shell = New-Object -ComObject WScript.Shell
                    $Link = $Shell.CreateShortcut($ShortcutPath)
                    $Link.TargetPath = $ExePath
                    $Link.WorkingDirectory = $InstallDir
                    $Link.IconLocation = "$ExePath,0"
                    $Link.Description = 'Refect - 10-band parametric equalizer'
                    $Link.Save()
                }
            } catch {
                Write-Host "warning: could not create the Start menu shortcut ($($_.Exception.Message))" -ForegroundColor Yellow
                $ShortcutPath = $null
            }

            Write-Host ''
            Write-Host "Refect $ReleaseVersion is installed."
            Write-Host "  App:        $ExePath"
            if ($ShortcutPath) { Write-Host "  Start menu: $ShortcutPath" }
            Write-Host "  Launch:     $ExePath"
            Write-Host 'Refect needs at least two audio outputs on Windows. It captures the default'
            Write-Host 'output and plays the equalized audio to the second output.'
        } finally {
            if (Test-Path -LiteralPath $TempDir) {
                Remove-Item -LiteralPath $TempDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    } catch {
        throw "Refect install failed: $($_.Exception.Message)"
    }
}
