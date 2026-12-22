param(
  [Parameter(Mandatory)][int]$AppProcess,
  [Parameter(Mandatory)][ValidateSet('SaveAs','Save','Export')][string]$Stage,
  [string]$DialogScript,
  [string]$Destination
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or -not [Environment]::UserInteractive) { throw 'Interactive disposable Windows runner only' }
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Text;
public static class PortableFocus {
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr hwnd, EnumCallback cb, IntPtr state);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder name, int maxCount);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
 delegate bool EnumCallback(IntPtr hwnd, IntPtr state);
 public static IntPtr[] VisibleWebViews(IntPtr window) {
  var children = new List<IntPtr>();
  EnumChildWindows(window, (handle, _unused) => {
   var name = new StringBuilder(256); GetClassName(handle, name, name.Capacity);
   if (IsWindowVisible(handle) && (name.ToString().StartsWith("Chrome_") || name.ToString().StartsWith("WebView2")))
    children.Add(handle);
   return true;
  }, IntPtr.Zero);
  return children.ToArray();
 }
}
"@
$ae=[System.Windows.Automation.AutomationElement]
$scope=[System.Windows.Automation.TreeScope]
$condition=[System.Windows.Automation.PropertyCondition]
$control=[System.Windows.Automation.ControlType]
$script:main=$null
$script:step='find-main-window'

function Find-OwnedMain {
  $p=Get-Process -Id $AppProcess -ErrorAction Stop
  if($p.MainWindowHandle -ne [IntPtr]::Zero){
    $script:main=$ae::FromHandle($p.MainWindowHandle)
  }
  $script:main
}
function Wait-Ui([scriptblock]$Find,[int]$Seconds=15) {
  $limit=[DateTime]::UtcNow.AddSeconds($Seconds)
  do {
    $item = & $Find
    if($item) { return $item }
    Start-Sleep -Milliseconds 220
  } while([DateTime]::UtcNow -lt $limit)
  throw 'Expected native control was not observed'
}
function Provider-Roots {
  $script:main
  foreach($hwnd in [PortableFocus]::VisibleWebViews([IntPtr]$script:main.Current.NativeWindowHandle)) {
    try {$ae::FromHandle($hwnd)} catch [System.Windows.Automation.ElementNotAvailableException] {}
  }
}
function Find-Element([string[]]$Names,[System.Windows.Automation.ControlType]$Type) {
  foreach($name in $Names){
    $nameFilter=$condition::new($ae::NameProperty,$name)
    $filter=$nameFilter
    if($Type){$filter=[System.Windows.Automation.AndCondition]::new($nameFilter,$condition::new($ae::ControlTypeProperty,$Type))}
    foreach($root in (Provider-Roots)){
      foreach($item in $root.FindAll($scope::Descendants,$filter)){
        if($item.Current.IsEnabled -and -not $item.Current.IsOffscreen){return $item}
      }
    }
  }
}
function Invoke-Item($Item) {
  $Item.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Send-OwnedKeys($Item,[string]$Keys) {
  $p=Get-Process -Id $AppProcess -ErrorAction Stop
  $handle=$p.MainWindowHandle
  if($handle -eq [IntPtr]::Zero){throw 'Missing app window'}
  [void][PortableFocus]::SetForegroundWindow($handle)
  $Item.SetFocus()
  if([PortableFocus]::GetForegroundWindow() -ne $handle -or -not $Item.Current.HasKeyboardFocus){throw 'App control does not own native keyboard focus'}
  [System.Windows.Forms.SendKeys]::SendWait($Keys)
}
function Report-Step([string]$Name) {
  $script:step=$Name
  Write-Output "UIA stage: $Name"
}
try{
  [void](Wait-Ui { Find-OwnedMain } 20)
  $handle=[IntPtr]$script:main.Current.NativeWindowHandle
  [void][PortableFocus]::SetForegroundWindow($handle)
  if($Stage -eq 'SaveAs'){
    Report-Step 'guarded-native-save-as'
    [void](Wait-Ui { if([PortableFocus]::GetForegroundWindow() -eq $handle -and @([PortableFocus]::VisibleWebViews($handle)).Count -gt 0){ $true } } 15)
    if([PortableFocus]::GetForegroundWindow() -ne $handle){throw 'App window not in foreground'}
    [System.Windows.Forms.SendKeys]::SendWait('^+s')
    & $DialogScript -AppProcess $AppProcess -Destination $Destination -Extension '.aph'
    exit 0
  }
  Report-Step 'data-table'
  Invoke-Item (Wait-Ui {Find-Element @('Data table','Таблица') $control::Button} 20)
  if($Stage -eq 'Save'){
    Report-Step 'original-y-cell'
    $cell=Wait-Ui { Find-Element @('Y 1: 5') $control::Button }
    Send-OwnedKeys $cell '{F2}'
    Report-Step 'edit-y'
    $field=Wait-Ui { Find-Element @('Y 1') $control::Edit }
    Send-OwnedKeys $field '^a42{ENTER}'
    Report-Step 'verify-edited-cell'
    [void](Wait-Ui { Find-Element @('Y 1: 42') $control::Button })
    Report-Step 'save-project'
    Invoke-Item (Wait-Ui {Find-Element @('Save','Сохранить') $control::Button})
  }else{
    Report-Step 'reopened-y-cell'
    [void](Wait-Ui { Find-Element @('Y 1: 42') $control::Button })
    Report-Step 'export-format'
    Invoke-Item (Wait-Ui {Find-Element @('Export','Экспорт') $control::Button})
    $format=Wait-Ui {Find-Element @('Format','Формат') $control::ComboBox}
    Send-OwnedKeys $format '{END}'
    Report-Step 'save-svg'
    Invoke-Item (Wait-Ui {Find-Element @('Save image','Сохранить изображение') $control::Button})
    if(-not $DialogScript -or -not $Destination){throw 'Missing runner test arguments'}
    & $DialogScript -AppProcess $AppProcess -Destination $Destination
  }
}catch{
  $buttons=0;$edits=0;$texts=0;$documents=0;$providers=0
  try{
    foreach($root in (Provider-Roots)){
      if(-not $root){continue}
      $providers++
      $buttons+=$root.FindAll($scope::Descendants,$condition::new($ae::ControlTypeProperty,$control::Button)).Count
      $edits+=$root.FindAll($scope::Descendants,$condition::new($ae::ControlTypeProperty,$control::Edit)).Count
      $texts+=$root.FindAll($scope::Descendants,$condition::new($ae::ControlTypeProperty,$control::Text)).Count
      $documents+=$root.FindAll($scope::Descendants,$condition::new($ae::ControlTypeProperty,$control::Document)).Count
    }
  }catch{}
  Write-Output "UIA diagnostic: step=$script:step, providers=$providers, buttons=$buttons, edits=$edits, texts=$texts, documents=$documents"
  exit 1
}
