# Run the native ACL fixtures on a private NTFS volume without changing a host volume.
$ErrorActionPreference = 'Stop'
$work = Join-Path $env:RUNNER_TEMP ("xyz-axi-acl-" + [Guid]::NewGuid().ToString('N'))
$image = Join-Path $work 'registry.vhd'
$diskpartScript = Join-Path $work 'volume.txt'
New-Item -ItemType Directory -Path $work | Out-Null

function Invoke-FixtureDiskPart([string[]] $Commands) {
    Set-Content -LiteralPath $diskpartScript -Encoding ascii -Value $Commands
    diskpart.exe /s $diskpartScript
    if ($LASTEXITCODE -ne 0) { throw "DiskPart failed: $LASTEXITCODE" }
}

try {
    Invoke-FixtureDiskPart @(
        "create vdisk file=`"$image`" maximum=128 type=expandable"
        "select vdisk file=`"$image`""
        'attach vdisk'
        'create partition primary'
        'format fs=ntfs quick'
        'assign'
    )
    $volume = @(Get-DiskImage -ImagePath $image | Get-Disk | Get-Partition | Get-Volume |
        Where-Object { $_.DriveLetter -and $_.FileSystem -eq 'NTFS' })
    if ($volume.Count -ne 1) { throw 'Expected one mounted NTFS fixture volume' }
    $root = "$($volume[0].DriveLetter):\"

    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User
    $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
    $acl = [Security.AccessControl.DirectorySecurity]::new()
    $acl.SetOwner($admins)
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($sid in @($user, $admins, $system)) {
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new(
            $sid, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow'))
    }
    Set-Acl -LiteralPath $root -AclObject $acl

    $env:XYZ_AXI_BINDING_TEST_ROOT = $root
    cargo test --workspace --locked
    if ($LASTEXITCODE -ne 0) { throw "Windows Rust gate failed: $LASTEXITCODE" }

    foreach ($trial in 1..10) {
        Write-Output "Binding ACL trial $trial"
        cargo test --workspace --locked --bin xyz-axi local_binding::windows_store::tests
        if ($LASTEXITCODE -ne 0) { throw "Binding ACL trial $trial failed: $LASTEXITCODE" }
    }
} finally {
    if (Test-Path -LiteralPath $image) {
        if ((Get-DiskImage -ImagePath $image).Attached) {
            Invoke-FixtureDiskPart @("select vdisk file=`"$image`"", 'detach vdisk')
        }
    }
    Remove-Item -LiteralPath $work -Recurse -Force
}
