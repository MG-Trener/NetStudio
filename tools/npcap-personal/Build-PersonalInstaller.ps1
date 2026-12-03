# Owner-only local build. Never run on CI, never upload the output.
param(
  [Parameter(Mandatory=$true)][string]$NpcapInstaller,
  [Parameter(Mandatory=$true)][switch]$PersonalUseOnly
)
$ErrorActionPreference = 'Stop'
if (-not $PersonalUseOnly -or $env:CI -or $env:GITHUB_ACTIONS) { throw 'Local personal-use build only.' }
if ($env:OS -ne 'Windows_NT') { throw 'Windows build host required.' }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$source = (Resolve-Path -LiteralPath $NpcapInstaller).Path
$sig = Get-AuthenticodeSignature -LiteralPath $source
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '(?:^|,\s*)(?:CN|O)=Nmap Software LLC(?:,|$)') {
  throw 'Original Nmap Software LLC Authenticode signature required. Do not bypass signature verification.'
}
$stage = Join-Path $repo 'apps/desktop/src-tauri/.personal-npcap'
if (Test-Path -LiteralPath $stage) { throw 'Remove the existing personal staging directory yourself after reviewing its contents.' }
if ($stage -match '["$\r\n]') { throw 'Unsupported staging path characters.' }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item -LiteralPath $source -Destination (Join-Path $stage 'npcap.exe')
$copy = Join-Path $stage 'npcap.exe'
if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash) { throw 'Copy hash mismatch.' }
$hook = @'
!macro NSIS_HOOK_POSTINSTALL
  IfSilent ns_personal_npcap_done
  SetRegView 64
  ReadRegStr $0 HKLM "SYSTEM\CurrentControlSet\Services\npcap" "ImagePath"
  StrCmp $0 "" 0 ns_personal_npcap_done
  MessageBox MB_YESNO|MB_ICONQUESTION "Install the original Npcap driver for personal NetStudio use? The original installer and Windows UAC will be shown." /SD IDNO IDNO ns_personal_npcap_done
  InitPluginsDir
  SetOutPath "$PLUGINSDIR"
  File /oname=npcap.exe "@NPCAP_FILE@"
  ClearErrors
  ExecShellWait "runas" "$PLUGINSDIR\npcap.exe"
  IfErrors 0 +2
    MessageBox MB_OK|MB_ICONEXCLAMATION "Npcap installation could not be launched. NetStudio remains installed; check Npcap in Network Adaptation." /SD IDOK
  Delete "$PLUGINSDIR\npcap.exe"
  SetOutPath "$INSTDIR"
  ns_personal_npcap_done:
!macroend
'@
$hook.Replace('@NPCAP_FILE@',$copy) | Set-Content -LiteralPath (Join-Path $stage 'personal.nsh') -Encoding UTF8
$config = Get-Content -LiteralPath (Join-Path $repo 'apps/desktop/src-tauri/tauri.offline-preview.conf.json') -Raw | ConvertFrom-Json
$config.bundle.windows.nsis | Add-Member -NotePropertyName installerHooks -NotePropertyValue '.personal-npcap/personal.nsh'
$config | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath (Join-Path $stage 'personal.conf.json') -Encoding UTF8
Push-Location $repo
try {
  pnpm install --frozen-lockfile
  if ($LASTEXITCODE -ne 0) { throw 'Dependency installation failed.' }
  cargo metadata --locked --format-version 1 | Out-Null
  if ($LASTEXITCODE -ne 0) { throw 'Cargo lock verification failed.' }
  pnpm check:version
  if ($LASTEXITCODE -ne 0) { throw 'Version consistency check failed.' }
  pnpm check:ipc
  if ($LASTEXITCODE -ne 0) { throw 'IPC check failed.' }
  pnpm lint
  if ($LASTEXITCODE -ne 0) { throw 'Lint failed.' }
  pnpm typecheck
  if ($LASTEXITCODE -ne 0) { throw 'Type check failed.' }
  pnpm test
  if ($LASTEXITCODE -ne 0) { throw 'Frontend tests failed.' }
  cargo fmt --all -- --check
  if ($LASTEXITCODE -ne 0) { throw 'Formatting check failed.' }
  cargo test --workspace --locked
  if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed.' }
  cargo clippy --workspace --all-targets --locked -- -D warnings
  if ($LASTEXITCODE -ne 0) { throw 'Clippy failed.' }
  pnpm --dir apps/desktop tauri build --config src-tauri/.personal-npcap/personal.conf.json --target x86_64-pc-windows-msvc --bundles nsis
  if ($LASTEXITCODE -ne 0) { throw 'Packaging failed.' }
  Write-Host 'PERSONAL USE ONLY: target/x86_64-pc-windows-msvc/release/bundle/nsis. Do not upload or distribute.'
} finally { Pop-Location }
