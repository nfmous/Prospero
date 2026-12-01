Add-Type -AssemblyName System.Drawing
$sourcePath = Join-Path $PSScriptRoot '..\prospero_logo.png'
$source = [System.Drawing.Bitmap]::new($sourcePath)
try {
    foreach ($size in @(32, 64, 128)) {
        $bitmap = [System.Drawing.Bitmap]::new($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        try {
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            try {
                $graphics.Clear([System.Drawing.Color]::Transparent)
                $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
                $graphics.DrawImage($source, 0, 0, $size, $size)
            } finally { $graphics.Dispose() }
            $bitmap.Save((Join-Path $PSScriptRoot "..\src\logo_$size.png"), [System.Drawing.Imaging.ImageFormat]::Png)
            if ($size -eq 64) {
                $rgba = [byte[]]::new($size * $size * 4)
                for ($y = 0; $y -lt $size; $y++) {
                    for ($x = 0; $x -lt $size; $x++) {
                        $pixel = $bitmap.GetPixel($x, $y)
                        $offset = ($y * $size + $x) * 4
                        $rgba[$offset] = $pixel.R
                        $rgba[$offset + 1] = $pixel.G
                        $rgba[$offset + 2] = $pixel.B
                        $rgba[$offset + 3] = $pixel.A
                    }
                }
                [System.IO.File]::WriteAllBytes((Join-Path $PSScriptRoot '..\src\logo_64.rgba'), $rgba)
            }
        } finally { $bitmap.Dispose() }
    }
} finally { $source.Dispose() }

$extensionIcon = Join-Path $PSScriptRoot '..\Prospero_Chrome-main\icon_128.png'
if (Test-Path (Split-Path -Parent $extensionIcon)) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\src\logo_128.png') -Destination $extensionIcon -Force
}

$iconPath = Join-Path $PSScriptRoot '..\src\logo.ico'
$iconStream = [System.IO.File]::Create($iconPath)
try {
    $writer = [System.IO.BinaryWriter]::new($iconStream)
    try {
        $images = @(32, 64 | ForEach-Object {
            $size = $_
            [pscustomobject]@{ Size = $size; Bytes = [System.IO.File]::ReadAllBytes((Join-Path $PSScriptRoot "..\src\logo_$size.png")) }
        })
        $writer.Write([uint16]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]$images.Count)
        $offset = 6 + 16 * $images.Count
        foreach ($image in $images) {
            $writer.Write([byte]$image.Size)
            $writer.Write([byte]$image.Size)
            $writer.Write([byte]0)
            $writer.Write([byte]0)
            $writer.Write([uint16]1)
            $writer.Write([uint16]32)
            $writer.Write([uint32]$image.Bytes.Length)
            $writer.Write([uint32]$offset)
            $offset += $image.Bytes.Length
        }
        foreach ($image in $images) { $writer.Write($image.Bytes) }
    } finally { $writer.Dispose() }
} finally { $iconStream.Dispose() }
