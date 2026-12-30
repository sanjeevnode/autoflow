# Run in Windows PowerShell on an interactive Windows desktop.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework
[xml]$markup = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        Title="AutoFlow inspection fixture" Width="520" Height="340"
        MinHeight="300" MinWidth="380" Background="#F0F4F8">
  <DockPanel Margin="24">
    <TextBlock DockPanel.Dock="Top" FontSize="22" Margin="0,0,0,14">Inspection fixture</TextBlock>
    <StackPanel DockPanel.Dock="Bottom">
      <CheckBox Name="Duplicate" Margin="0,8">Show duplicate Save button</CheckBox>
      <StackPanel Name="Actions" Orientation="Horizontal" HorizontalAlignment="Right">
        <Button Name="Extra" AutomationProperties.AutomationId="SaveFile"
                Width="100" Height="34" Margin="8,0">Save</Button>
        <Button Name="Save" AutomationProperties.AutomationId="SaveFile"
                Width="100" Height="34">Save</Button>
      </StackPanel>
    </StackPanel>
    <StackPanel>
      <TextBlock>File name</TextBlock>
      <TextBox Name="FileName" AutomationProperties.AutomationId="FileName" Text="example.txt" Margin="0,4,0,10"/>
      <TextBlock>Protected input (excluded)</TextBlock>
      <PasswordBox AutomationProperties.AutomationId="Protected" Margin="0,4"/>
    </StackPanel>
  </DockPanel>
</Window>
'@
$window = [Windows.Markup.XamlReader]::Load([System.Xml.XmlNodeReader]::new($markup))
$extra = $window.FindName('Extra')
$duplicate = $window.FindName('Duplicate')
$actions = $window.FindName("Actions")
$actions.Children.Remove($extra)
$duplicate.Add_Checked({ $actions.Children.Insert(0, $extra) })
$duplicate.Add_Unchecked({ $actions.Children.Remove($extra) })
if ($env:AUTOFLOW_FIXTURE_TEST -eq "1") {
    $edit = $window.FindName("FileName")
    $window.FindName("Save").Add_Click({
        if ($edit.Text -match '^trial-[0-9]+$') {
            $file = Join-Path $env:AUTOFLOW_TEST_DIR ($edit.Text + '.txt')
            [System.IO.File]::WriteAllText($file, $edit.Text)
        }
    })
    $window.Left = 10
    $window.Top = 10
    $window.Add_ContentRendered({
        [Console]::WriteLine(([Windows.Interop.WindowInteropHelper]::new($window)).Handle.ToInt64())
    })
}
$null = $window.ShowDialog()
