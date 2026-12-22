[CmdletBinding()]
param(
  [Parameter(Mandatory)][int] $AppProcess,
  [Parameter(Mandatory)][string] $Destination,
  [ValidateSet('.svg','.aph')][string] $Extension='.svg'
)
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows') { throw 'Runner-only dialog test' }
$rootPath=[IO.Path]::GetFullPath($env:RUNNER_TEMP).TrimEnd('\')+'\'
$full=[IO.Path]::GetFullPath($Destination)
if (-not $full.StartsWith($rootPath,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetExtension($full) -ne $Extension -or (Test-Path -LiteralPath $full)) { throw 'Test destination must be a new expected file under RUNNER_TEMP' }
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$ae=[System.Windows.Automation.AutomationElement]
$scope=[System.Windows.Automation.TreeScope]
$condition=[System.Windows.Automation.PropertyCondition]
$proc=$condition::new($ae::ProcessIdProperty,$AppProcess)
$cls=$condition::new($ae::ClassNameProperty,'#32770')
$edit=$condition::new($ae::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
$saveId=$condition::new($ae::AutomationIdProperty,'1')
$match=[System.Windows.Automation.AndCondition]::new($proc,$cls)
$target=$null
for ($i=0;$i -lt 100 -and -not $target;$i++) {
  $windows=$ae::RootElement.FindAll($scope::Children,$proc)
  foreach ($w in $windows) {
    if ($w.Current.ClassName -eq '#32770') { $target=$w;break }
    $d=$w.FindFirst($scope::Descendants,$match)
    if ($d) { $target=$d;break }
  }
  if (-not $target) { Start-Sleep -Milliseconds 150 }
}
if (-not $target) { throw 'Owned application Save dialog not observed' }
$inputBox=$null
foreach($e in $target.FindAll($scope::Descendants,$edit)) {
  if ($e.Current.AutomationId -in @('1001','1148') -and $e.Current.IsEnabled -and -not $e.Current.IsOffscreen) {
    $inputBox=$e
    break
  }
}
$save=$target.FindFirst($scope::Descendants,$saveId)
if (-not $inputBox -or -not $save) { throw 'Owned Save dialog standard filename or Save control missing' }
$value=$inputBox.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
$value.SetValue($full)
if ($value.Current.Value -ne $full) { throw 'File dialog destination not verified' }
$save.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
