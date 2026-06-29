# Idempotent: добавляет Shift+Enter -> sendSequence для pi в интегрированный терминал VS Code
$ErrorActionPreference = 'Stop'
$path = "$env:APPDATA\Code\User\keybindings.json"
if (-not (Test-Path $path)) { "[" | Out-File -Encoding utf8 $path }
$txt = Get-Content $path -Raw
if ([string]::IsNullOrWhiteSpace($txt)) { $txt = "[]" }
if ($txt -match '13;2u') { Write-Host "Уже настроено"; exit 0 }
$entry = @'
,{
  "key": "shift+enter",
  "command": "workbench.action.terminal.sendSequence",
  "args": { "text": "\u001b[13;2u" },
  "when": "terminalFocus"
}
'@
$core = $txt.TrimEnd().TrimEnd(']').TrimEnd()
if ($core -eq "[") {
  $txt = "[" + $entry.TrimStart(',') + "`n]"
} else {
  $txt = $core + $entry + "`n]"
}
Set-Content -Path $path -Value $txt -Encoding utf8
Write-Host "Добавлена привязка Shift+Enter для pi в терминале VS Code."