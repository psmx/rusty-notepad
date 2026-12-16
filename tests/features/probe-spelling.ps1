# Read-only: query the exact language tags of the installed Notepad bundle.
$ErrorActionPreference = 'Stop'
$bundle = Get-AppxPackage -Name Microsoft.WindowsNotepad -PackageTypeFilter Bundle
$file = Join-Path $bundle.InstallLocation 'AppxMetadata\AppxBundleManifest.xml'
$xml = [xml](Get-Content $file -Raw)
$tags = $xml.Bundle.Packages.Package.Resources.Resource.Language | Where-Object { $_ } | Sort-Object -Unique
if (-not ('ProofingProbe' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[ComImport, Guid("8e018a9d-2415-4677-bf08-794ea61f94bb"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISpellCheckerFactory {
    IntPtr SupportedLanguages();
    [return: MarshalAs(UnmanagedType.Bool)]
    bool IsSupported([MarshalAs(UnmanagedType.LPWStr)] string tag);
}
public static class ProofingProbe {
    public static bool[] Query(string[] tags) {
        var type = Type.GetTypeFromCLSID(new Guid("7ab36653-1796-484b-bdfa-e74f1db7c1dc"));
        var f = (ISpellCheckerFactory)Activator.CreateInstance(type);
        try { return Array.ConvertAll(tags, f.IsSupported); }
        finally { Marshal.ReleaseComObject(f); }
    }
}
'@
}
$support = [ProofingProbe]::Query($tags)
for ($i = 0; $i -lt $tags.Count; $i++) {
    $culture = [Globalization.CultureInfo]::GetCultureInfo($tags[$i])
    [pscustomobject]@{
        tag = $culture.Name
        native_name = $culture.NativeName
        direction = if ($culture.TextInfo.IsRightToLeft) { 'rtl' } else { 'ltr' }
        supported = $support[$i]
    }
}
