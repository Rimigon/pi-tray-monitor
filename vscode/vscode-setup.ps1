# Idempotent: добавляет Shift+Enter -> sendSequence для pi в интегрированный терминал VS Code
$ErrorActionPreference = 'Stop'
$path = "$env:APPDATA\Code\User\keybindings.json"
if (-not (Test-Path $path)) { "[" | Out-File -Encoding utf8 $path }
$txt = Get-Content $path -Raw
if ($txt -match '13;2u') { Write-Host "Already configured"; exit 0 }
$entry = @'
,{
  "key": "shift+enter",
  "command": "workbench.action.terminal.sendSequence",
  "args": { "text": "\u001b[13;2u" },
  "when": "terminalFocus"
}
'@
if ($txt.TrimEnd() -match '\]\s*$') {
  $txt = $txt.TrimEnd().TrimEnd(']').TrimEnd() + $entry + "`n]"
} else {
  $txt = "[" + $entry.TrimStart(',') + "`n]"
}
Set-Content -Path $path -Value $txt -Encoding utf8
Write-Host "VS Code keybinding for pi Shift+Enter added."