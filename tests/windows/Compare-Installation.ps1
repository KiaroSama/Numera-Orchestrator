#Requires -Version 7.2
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Original,
    [Parameter(Mandatory)][string] $Candidate,
    [switch] $IncludeGui
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'This comparison requires Windows.' }

$utf8 = [System.Text.UTF8Encoding]::new($false, $true)
$receiptPath = 'skills/orchestrator/installation.json'
$skillPath = 'skills/orchestrator/SKILL.md'
$policyPath = 'skills/orchestrator/agents/openai.yaml'
$managedPaths = @(
    'agents/orchestrator.toml', 'agents/orch_executor.toml', 'agents/orch_light.toml',
    'agents/orch_review.toml', $policyPath, $skillPath
)

function Assert-True([bool] $Condition, [string] $Message) {
    if (!$Condition) { throw $Message }
}

function Write-Fixture([string] $Folder, [string] $Name, [string] $Value) {
    $path = Join-Path $Folder $Name
    [void] [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, $Value, $utf8)
}

function Get-Snapshot([string] $Folder) {
    $snapshot = [Collections.Generic.Dictionary[string, string]]::new([StringComparer]::Ordinal)
    if (Test-Path -LiteralPath $Folder -PathType Container) {
        foreach ($file in Get-ChildItem -LiteralPath $Folder -Recurse -Force -File) {
            $name = [IO.Path]::GetRelativePath($Folder, $file.FullName).Replace('\', '/')
            $snapshot[$name] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
        }
    }
    return ,$snapshot
}

function Assert-Snapshot($Expected, $Actual, [string] $Label) {
    Assert-True ($Actual.Count -eq $Expected.Count) "$Label changed the file inventory. Expected $($Expected.Count), got $($Actual.Count)."
    foreach ($name in $Expected.Keys) {
        Assert-True ($Actual.ContainsKey($name) -and $Actual[$name] -ceq $Expected[$name]) "$Label changed $name."
    }
}

function New-EditorProcess([string] $Executable, [string] $HomePath, [switch] $InstallDefaults) {
    $info = [Diagnostics.ProcessStartInfo]::new($Executable)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $InstallDefaults.IsPresent
    $info.WindowStyle = [Diagnostics.ProcessWindowStyle]::Minimized
    $info.WorkingDirectory = [IO.Path]::GetDirectoryName($Executable)
    $info.Environment['CODEX_HOME'] = $HomePath
    $info.Environment['DOTNET_BUNDLE_EXTRACT_BASE_DIR'] = Join-Path $runRoot 'bundle'
    if ($InstallDefaults) { $info.ArgumentList.Add('--install-defaults') }
    return [Diagnostics.Process]::Start($info)
}

function Wait-Installer($Process) {
    if (!$Process.WaitForExit(15000)) {
        $Process.Kill($true)
        $Process.WaitForExit()
        throw 'The unattended installer did not exit within 15 seconds.'
    }
    return $Process.ExitCode
}

function Invoke-Installer([string] $Executable, [string] $HomePath, [int] $Expected) {
    $process = New-EditorProcess $Executable $HomePath -InstallDefaults
    try {
        $exitCode = Wait-Installer $process
        Assert-True ($exitCode -eq $Expected) "$HomePath returned $exitCode. Expected $Expected."
    } finally {
        $process.Dispose()
    }
}

function Get-VerifiedReceipt([string] $HomePath, $Before, [string[]] $Models, [string[]] $Efforts,
    [switch] $Automatic, [switch] $AutoSize) {
    $snapshot = Get-Snapshot $HomePath
    $raw = $utf8.GetString([IO.File]::ReadAllBytes((Join-Path $HomePath $receiptPath)))
    $receipt = ConvertFrom-Json -InputObject $raw -AsHashtable
    Assert-True ($snapshot.Count -eq ($Before.Count + $managedPaths.Count + 1)) "$HomePath has an unexpected file inventory."
    foreach ($name in $Before.Keys) {
        Assert-True ($snapshot.ContainsKey($name) -and $snapshot[$name] -ceq $Before[$name]) "$HomePath changed fixture $name."
    }
    Assert-True ($receipt.Version -eq 2 -and $receipt.Version -is [ValueType]) "$HomePath has an invalid receipt version."
    $revision = [Guid]::Empty
    Assert-True (([Guid]::TryParseExact($receipt.Revision, 'D', [ref] $revision)) -and ($revision -ne [Guid]::Empty)) "$HomePath has an invalid revision."
    Assert-True ($receipt.Settings.Automatic -is [bool] -and $receipt.Settings.Automatic -eq $Automatic.IsPresent -and
        $receipt.Settings.AutoSize -is [bool] -and $receipt.Settings.AutoSize -eq $AutoSize.IsPresent -and
        $receipt.Settings.MaxConcurrent -eq 1) "$HomePath has incorrect activation or pool settings."
    Assert-True ($receipt.Settings.Roles.Count -eq 4) "$HomePath has an unexpected role count."
    for ($i = 0; $i -lt $Models.Count; $i++) {
        $role = $receipt.Settings.Roles[$i]
        Assert-True ($role.Model -ceq $Models[$i] -and $role.Effort -ceq $Efforts[$i]) "$HomePath chose unexpected defaults for $($managedPaths[$i])."
    }
    Assert-True ($receipt.Hashes.Count -eq $managedPaths.Count) "$HomePath has unexpected managed receipt paths."
    foreach ($name in $managedPaths) {
        $bytes = [IO.File]::ReadAllBytes((Join-Path $HomePath $name))
        $contents = $utf8.GetString($bytes)
        Assert-True ($contents.Length -gt 0 -and $contents[0] -ne [char]0xFEFF) "$HomePath emitted empty or BOM-prefixed text for $name."
        Assert-True ($receipt.Hashes.Contains($name) -and $receipt.Hashes[$name] -ceq $snapshot[$name]) "$HomePath did not record the exact uppercase digest for $name."
    }
    $skill = $utf8.GetString([IO.File]::ReadAllBytes((Join-Path $HomePath $skillPath)))
    Assert-True ($skill.Contains(('Planner {0} orchestrator' -f [char]0x2192))) "$HomePath did not emit a UTF-8 routing arrow."
    $policy = $utf8.GetString([IO.File]::ReadAllBytes((Join-Path $HomePath $policyPath)))
    $allowImplicit = $Automatic.IsPresent.ToString().ToLowerInvariant()
    Assert-True ($policy.Contains("allow_implicit_invocation: $allowImplicit")) "$HomePath installed the wrong activation policy."
    # The revision is the only generated receipt value that differs across identical installations.
    return $raw.Replace($receipt.Revision, [Guid]::Empty.ToString('D'))
}

function Test-InstallPair($Case) {
    $results = foreach ($label in $editors.Keys) {
        $homePath = Join-Path $runRoot "$($Case.Name) $label"
        Write-Fixture $homePath 'config.toml' "# unrelated $([char]0x03A9)`r`n"
        Write-Fixture $homePath 'agents/unrelated.toml' "name = `"unrelated`"`r`n"
        if ($null -ne $Case.Cache) { Write-Fixture $homePath 'models_cache.json' $Case.Cache }
        $before = Get-Snapshot $homePath
        Invoke-Installer $editors[$label] $homePath 0
        $receipt = Get-VerifiedReceipt $homePath $before $Case.Models $Case.Efforts
        $snapshot = Get-Snapshot $homePath
        Invoke-Installer $editors[$label] $homePath 1
        Assert-Snapshot $snapshot (Get-Snapshot $homePath) "Repeat install ($label, $($Case.Name))"
        $receiptDigest = $snapshot[$receiptPath]
        [void] $snapshot.Remove($receiptPath)
        [pscustomobject] @{ HomePath = $homePath; Snapshot = $snapshot; Receipt = $receipt; ReceiptDigest = $receiptDigest; Before = $before }
    }
    Assert-Snapshot $results[0].Snapshot $results[1].Snapshot $Case.Name
    Assert-True ($results[0].Receipt -ceq $results[1].Receipt) "$($Case.Name) generated different receipt bytes after normalizing the revision."
    Write-Host "PASS  $($Case.Name), exact files, receipt and repeat protection"
    return $results
}

function ConvertTo-LegacyFixture([string] $Folder) {
    $receipt = Get-Content -LiteralPath (Join-Path $Folder $receiptPath) -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable
    $receipt.Version = 1
    $receipt.Settings.Remove('AutoSize')
    $receipt.Settings.Remove('MaxConcurrent')
    Write-Fixture $Folder $receiptPath (ConvertTo-Json -InputObject $receipt -Depth 15)
}

function Test-Refusals([string] $Executable, [string] $Label, [string] $FreshHome) {
    $cases = [ordered] @{
        'unowned file' = { param($folder) Write-Fixture $folder 'agents/orch_executor.toml' 'custom profile' }
        'occupied directory' = { param($folder) [void] [IO.Directory]::CreateDirectory((Join-Path $folder 'agents/orch_executor.toml')) }
        'damaged receipt' = { param($folder) Write-Fixture $folder $receiptPath '{' }
        'locally edited install' = {
            param($folder)
            Copy-Item (Join-Path $FreshHome '*') -Destination $folder -Recurse
            Write-Fixture $folder 'agents/orch_executor.toml' 'custom edit'
        }
        'legacy receipt' = {
            param($folder)
            Copy-Item (Join-Path $FreshHome '*') -Destination $folder -Recurse
            ConvertTo-LegacyFixture $folder
        }
    }
    foreach ($caseName in $cases.Keys) {
        $folder = Join-Path $runRoot "$Label $caseName"
        Write-Fixture $folder 'config.toml' '# preserved'
        $prepare = $cases[$caseName]
        & $prepare $folder
        $before = Get-Snapshot $folder
        Invoke-Installer $Executable $folder 1
        Assert-Snapshot $before (Get-Snapshot $folder) "$Label $caseName"
    }
    $absent = Join-Path $runRoot "$Label missing home"
    Invoke-Installer $Executable $absent 1
    Assert-True (!(Test-Path -LiteralPath $absent)) "$Label created the missing Codex home."
    $relative = 'relative home'
    $relativeFolder = Join-Path ([IO.Path]::GetDirectoryName($Executable)) $relative
    Write-Fixture $relativeFolder 'config.toml' '# preserved'
    $before = Get-Snapshot $relativeFolder
    Invoke-Installer $Executable $relative 1
    Assert-Snapshot $before (Get-Snapshot $relativeFolder) "$Label relative home"

    $folder = Join-Path $runRoot "$Label linked target"
    $external = Join-Path $runRoot "$Label outside home"
    Write-Fixture $folder 'config.toml' '# preserved'
    Write-Fixture $external 'unrelated.toml' '# preserve linked data'
    $before = Get-Snapshot $external
    $link = Join-Path $folder 'agents'
    $junctionCreated = $false
    try {
        [void] (New-Item -ItemType Junction -Path $link -Target $external)
        $junctionCreated = $true
        Invoke-Installer $Executable $folder 1
        Assert-Snapshot $before (Get-Snapshot $external) "$Label linked target"
        Assert-True (!(Test-Path -LiteralPath (Join-Path $folder $receiptPath))) "$Label published a receipt through a blocked path."
    } finally {
        if ($junctionCreated) { [IO.Directory]::Delete($link) }
    }
    Write-Host "PASS  $Label rejects occupied paths, edited files, existing receipts, missing or relative homes, and junctions"
}

function Find-Control($Window, [string] $Name) {
    $condition = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $Name)
    return $Window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
}

function Find-ActivationChoice($Window, [string] $Name) {
    $id = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty, $Name)
    $control = $Window.FindFirst([Windows.Automation.TreeScope]::Descendants, $id)
    if ($control) { return $control }
    $caption = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Skill activation')
    $kind = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Group)
    $condition = [Windows.Automation.AndCondition]::new($caption, $kind)
    $group = $Window.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
    if ($group) { return Find-Control $group $Name }
}

function Use-Control($Window, [string] $Name, [switch] $Activation) {
    $control = Wait-For {
        if ($Activation) { Find-ActivationChoice $Window $Name } else { Find-Control $Window $Name }
    } "The editor does not expose '$Name' through Windows UI Automation."
    $pattern = $null
    try {
        if ($control.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref] $pattern)) {
            $pattern.Invoke()
        } elseif ($control.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref] $pattern)) {
            if ($pattern.Current.ToggleState -ne [Windows.Automation.ToggleState]::On) { $pattern.Toggle() }
        } elseif ($control.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern, [ref] $pattern)) {
            $pattern.Select()
        } else {
            throw 'The control does not expose an executable action.'
        }
    } catch {
        throw "Could not activate '$Name' via Windows UI Automation. $($_.Exception.Message)"
    }
}

function Wait-For([scriptblock] $Condition, [string] $Message) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt 10) {
        $result = & $Condition
        if ($result) { return $result }
        Start-Sleep -Milliseconds 100
    }
    throw $Message
}

function Set-GuiActivation([string] $Executable, [string] $HomePath, [string] $Mode) {
    $process = New-EditorProcess $Executable $HomePath
    try {
        $window = Wait-For {
            $process.Refresh()
            if ($process.HasExited) { throw "The editor exited with code $($process.ExitCode)." }
            if ($process.MainWindowHandle -ne 0) {
                $element = [Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
                if ($element.Current.ProcessId -eq $process.Id -and (Find-Control $element 'Other roles & activation')) {
                    $element
                }
            }
        } "The editor window or page control was unavailable for $Executable."
        $path = Join-Path $HomePath $receiptPath
        $digest = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        $sizing = "$Mode executor count"
        if (!(Find-Control $window $sizing)) {
            $sizing = if ($Mode -eq 'Automatic') { 'Auto' } else { 'Manual' }
        }
        Use-Control $window $sizing
        Use-Control $window 'Other roles & activation'
        Use-Control $window $Mode -Activation
        $null = Wait-For {
            $apply = Find-Control $window 'Apply changes'
            $apply -and $apply.Current.IsEnabled
        } "The editor did not enable Apply changes for $Mode activation."
        Use-Control $window 'Apply changes'
        $null = Wait-For {
            (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -cne $digest
        } "The editor did not publish the $Mode activation receipt."
        Assert-True ($process.CloseMainWindow() -and $process.WaitForExit(5000) -and $process.ExitCode -eq 0) 'The editor did not close after saving.'
    } catch {
        $logFolder = Join-Path ([IO.Path]::GetDirectoryName($Executable)) 'logs'
        if (Test-Path -LiteralPath $logFolder) {
            Get-ChildItem -LiteralPath $logFolder -File -Filter '*.log' |
                Sort-Object LastWriteTime -Descending | Select-Object -First 1 | ForEach-Object {
                    Get-Content -LiteralPath $_.FullName -Tail 6 -Encoding utf8 | Write-Host
                }
        }
        throw
    } finally {
        if (!$process.HasExited) {
            $process.Kill($true)
            $process.WaitForExit()
        }
        $process.Dispose()
    }
}

function Test-GuiPair($Fresh) {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $results = foreach ($label in $editors.Keys) {
        $folder = Join-Path $runRoot "$label GUI"
        [void] [IO.Directory]::CreateDirectory($folder)
        Copy-Item (Join-Path $Fresh.HomePath '*') -Destination $folder -Recurse
        ConvertTo-LegacyFixture $folder
        foreach ($mode in @('Automatic', 'Manual')) {
            Set-GuiActivation $editors[$label] $folder $mode
            $automatic = $mode -eq 'Automatic'
            $receipt = Get-VerifiedReceipt $folder $Fresh.Before $defaultModels $high -Automatic:$automatic -AutoSize:$automatic
            $snapshot = Get-Snapshot $folder
            [void] $snapshot.Remove($receiptPath)
            [pscustomobject] @{ Mode = $mode; Snapshot = $snapshot; Receipt = $receipt }
        }
    }
    for ($i = 0; $i -lt 2; $i++) {
        Assert-Snapshot $results[$i].Snapshot $results[$i + 2].Snapshot "GUI $($results[$i].Mode)"
        Assert-True ($results[$i].Receipt -ceq $results[$i + 2].Receipt) "GUI $($results[$i].Mode) receipt differs."
    }
    Write-Host 'PASS  both editors loaded a version 1 receipt, then saved identical automatic and manual activation and sizing profiles'
}

$project = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$artifactRoot = $project
foreach ($part in @('.artifacts', 'parity')) {
    $artifactRoot = Join-Path $artifactRoot $part
    $directory = [IO.Directory]::CreateDirectory($artifactRoot)
    Assert-True (!$directory.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) "Linked test artifact directory: $artifactRoot"
}
$runRoot = Join-Path $artifactRoot "run $([Guid]::NewGuid().ToString('N'))"
[void] [IO.Directory]::CreateDirectory($runRoot)
try {
    $editors = [ordered] @{}
    foreach ($entry in ([ordered] @{ Original = $Original; Candidate = $Candidate }).GetEnumerator()) {
        $binary = (Get-Item -LiteralPath $entry.Value).FullName
        $folder = Join-Path $runRoot $entry.Key
        [void] [IO.Directory]::CreateDirectory($folder)
        $destination = Join-Path $folder 'Numera Orchestrator.exe'
        Copy-Item -LiteralPath $binary -Destination $destination
        $editors[$entry.Key] = $destination
    }

    $defaultModels = @('gpt-6.3-astra', 'gpt-6.2-sol', 'gpt-6-luna', 'gpt-6.3-astra')
    $high = @('high', 'high', 'high', 'high')
    $fresh = Test-InstallPair @{ Name = "Fresh $([char]0x03A9) home"; Cache = $null; Models = $defaultModels; Efforts = $high }
    $null = Test-InstallPair @{ Name = 'Broken JSON'; Cache = '{'; Models = $defaultModels; Efforts = $high }
    $null = Test-InstallPair @{
        Name = 'Broken cache entry'; Models = $defaultModels; Efforts = $high
        Cache = '{"models":[{"visibility":"list","slug":"partial","supported_reasoning_levels":[{"effort":"low"}]},{"visibility":"list","slug":"incomplete"}]}'
    }
    $null = Test-InstallPair @{
        Name = 'Filtered model cache'; Models = @('custom-one', 'gpt-6.2-sol', 'custom-one', 'custom-one')
        Efforts = @('low', 'xhigh', 'low', 'low')
        Cache = @'
{"models":[
  {"visibility":"hide","slug":"gpt-6.3-astra"},
  {"visibility":"list","slug":"bad input"},
  {"visibility":"list","slug":"custom-one","supported_reasoning_levels":[{"effort":"ultra"},{"effort":"low"},{"effort":"persistent"}]},
  {"visibility":"list","slug":"custom-one","supported_reasoning_levels":[{"effort":"high"}]},
  {"visibility":"list","slug":"gpt-6.2-sol","supported_reasoning_levels":[{"effort":"xhigh"}]}
]}
'@
    }

    Test-Refusals $editors.Original 'Original' $fresh[0].HomePath
    Test-Refusals $editors.Candidate 'Candidate' $fresh[0].HomePath
    Invoke-Installer $editors.Original $fresh[1].HomePath 1
    Invoke-Installer $editors.Candidate $fresh[0].HomePath 1
    foreach ($result in $fresh) {
        $snapshot = Get-Snapshot $result.HomePath
        Assert-True ($snapshot[$receiptPath] -ceq $result.ReceiptDigest) 'Cross-version repeat install changed the receipt.'
        [void] $snapshot.Remove($receiptPath)
        Assert-Snapshot $result.Snapshot $snapshot 'Cross-version repeat install'
    }
    Write-Host 'PASS  cross-version repeat installs preserve the generated files'
    if ($IncludeGui) { Test-GuiPair $fresh[0] }
} finally {
    $resolved = (Resolve-Path -LiteralPath $runRoot).Path
    Assert-True ($resolved.Equals($runRoot, [StringComparison]::OrdinalIgnoreCase) -and
        $resolved.StartsWith($artifactRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) 'Unexpected test cleanup location.'
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
