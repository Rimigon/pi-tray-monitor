Get-CimInstance Win32_Process -Filter "Name='node.exe'" | ForEach-Object {
    if ($_.CommandLine -like '*pi-coding-agent*') {
        [PSCustomObject]@{
            PID = $_.ProcessId
            CommandLine = $_.CommandLine
        }
    }
} | Format-Table -AutoSize -Wrap
