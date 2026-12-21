#Requires -Version 7.2
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$hostTriple = ((rustc -vV | Select-String '^host: ').Line -split ' ')[1]
$tools = Join-Path (rustc --print sysroot) "lib/rustlib/$hostTriple/bin"
$out = Join-Path $PWD 'target/coverage'
$null = New-Item -ItemType Directory -Force -Path $out
$artifacts = cargo rustc --locked --profile test --lib --message-format=json -- -C instrument-coverage |
    ForEach-Object { ConvertFrom-Json -InputObject $_ } |
    Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable }
$exe = @($artifacts.executable)[-1]
if (!$exe) { throw 'The test binary was not built.' }
$env:LLVM_PROFILE_FILE = Join-Path $out 'tests.profraw'
try { & $exe } finally { Remove-Item Env:LLVM_PROFILE_FILE }
$prof = Join-Path $out 'tests.profdata'
& (Join-Path $tools 'llvm-profdata') merge -sparse (Join-Path $out 'tests.profraw') -o $prof
$cov = Join-Path $tools 'llvm-cov'
$sources = @(Get-ChildItem -LiteralPath src -Recurse -Filter '*.rs' -File | ForEach-Object { $_.FullName })
$json = & $cov export -summary-only "-instr-profile=$prof" $exe $sources
$data = ($json | ConvertFrom-Json).data[0]
$data.files | ForEach-Object { '{0} {1:N2}%' -f $_.filename, $_.summary.lines.percent }
$lines = $data.totals.lines
if ($lines.count -le 0 -or $data.files.Count -lt 5) { throw 'Missing source coverage.' }
$percent = 100.0 * $lines.covered / $lines.count
$display = $percent.ToString('F2', [Globalization.CultureInfo]::InvariantCulture)
$summary = "Application test coverage $display% ($($lines.covered)/$($lines.count) lines)"
Write-Output $summary
if ($env:GITHUB_STEP_SUMMARY) { $summary >> $env:GITHUB_STEP_SUMMARY }
if ($env:GITHUB_OUTPUT) { "coverage=$display" >> $env:GITHUB_OUTPUT }
if ($percent -le 85) { throw 'Line coverage must exceed 85%.' }
