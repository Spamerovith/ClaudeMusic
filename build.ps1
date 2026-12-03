# Сборка APK без Gradle: cargo (Rust, arm64) + javac + d8 + aapt2.
#   powershell -ExecutionPolicy Bypass -File build.ps1 -Out <путь.apk>
param([Parameter(Mandatory = $true)][string]$Out)
$ErrorActionPreference = 'Stop'

$Tools = if ($env:CLAUDEMUSIC_TOOLS) { $env:CLAUDEMUSIC_TOOLS } else { 'E:\Claude all\Tools' }
$Sdk = "$Tools\android-sdk"
$Jdk = (Get-ChildItem "$Tools\jdk" -Directory | Select-Object -First 1).FullName
$Ndk = if ($env:ANDROID_NDK_ROOT) { $env:ANDROID_NDK_ROOT } else { 'D:\Android\sdk\ndk\27.2.12479018' }
$BT = "$Sdk\build-tools\34.0.0"
$Jar = "$Sdk\platforms\android-34\android.jar"
$Llvm = "$Ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"
$Build = 'E:\BuildTools\build\claudemusic'
$env:JAVA_HOME = $Jdk

function Invoke-Checked([string]$What, [scriptblock]$Run) {
    & $Run
    if ($LASTEXITCODE -ne 0) { throw "$What failed ($LASTEXITCODE)" }
}

$env:CARGO_TARGET_DIR = 'E:\BuildTools\rust\target-claudemusic'
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$Llvm\aarch64-linux-android26-clang.cmd"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = '-C link-arg=-Wl,-z,max-page-size=16384'
Push-Location "$PSScriptRoot\core"
try { Invoke-Checked 'cargo' { cargo build --release --lib --target aarch64-linux-android } } finally { Pop-Location }

$Stage = "$Build\stage"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force "$Stage\lib\arm64-v8a", "$Stage\classes", "$Stage\gen", "$Stage\dex" | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\aarch64-linux-android\release\libclaudemusic.so" "$Stage\lib\arm64-v8a\"
# aapt2 не открывает пути с кириллицей, поэтому всё копируется во временную папку
Copy-Item -Recurse "$PSScriptRoot\android\res", "$PSScriptRoot\android\java", "$PSScriptRoot\android\AndroidManifest.xml" $Stage

Invoke-Checked 'aapt2 compile' { & "$BT\aapt2.exe" compile --dir "$Stage\res" -o "$Stage\res.zip" }
# Версия APK берётся из Cargo.toml: по ней приложение сравнивает себя с релизами на GitHub.
$Version = (Select-String "$PSScriptRoot\core\Cargo.toml" -Pattern '^version = "(\d+)\.(\d+)\.(\d+)"').Matches[0].Groups
$Name = "$($Version[1].Value).$($Version[2].Value).$($Version[3].Value)"
$Code = [int]$Version[1].Value * 10000 + [int]$Version[2].Value * 100 + [int]$Version[3].Value
Invoke-Checked 'aapt2 link' { & "$BT\aapt2.exe" link --version-name $Name --version-code $Code --replace-version -o "$Stage\unsigned.apk" --manifest "$Stage\AndroidManifest.xml" -I $Jar --java "$Stage\gen" "$Stage\res.zip" }

$sources = @(Get-ChildItem -Recurse "$Stage\java", "$Stage\gen" -Filter *.java | ForEach-Object FullName)
Invoke-Checked 'javac' { & "$Jdk\bin\javac.exe" -nowarn -encoding UTF-8 --release 11 -classpath $Jar -d "$Stage\classes" $sources }
$classes = @(Get-ChildItem -Recurse "$Stage\classes" -Filter *.class | ForEach-Object FullName)
Invoke-Checked 'd8' { & "$BT\d8.bat" --release --min-api 26 --lib $Jar --output "$Stage\dex" $classes }
Copy-Item "$Stage\dex\classes.dex" $Stage

Push-Location $Stage
try { Invoke-Checked 'aapt add' { & "$BT\aapt.exe" add unsigned.apk classes.dex lib/arm64-v8a/libclaudemusic.so | Out-Null } } finally { Pop-Location }
Invoke-Checked 'zipalign' { & "$BT\zipalign.exe" -f -p 4 "$Stage\unsigned.apk" "$Stage\aligned.apk" }

# Ключ подписи лежит вне проекта и в исходники не попадает.
$Key = "$Tools\keys\claudemusic.jks"
$PassFile = "$Tools\keys\claudemusic.pass"
if (-not (Test-Path $Key)) {
    -join ((1..24) | ForEach-Object { '{0:x}' -f (Get-Random -Maximum 16) }) | Set-Content -Encoding ascii -NoNewline $PassFile
    Invoke-Checked 'keytool' { & "$Jdk\bin\keytool.exe" -genkeypair -keystore $Key -alias claudemusic -keyalg RSA -keysize 2048 -validity 10000 -storepass:file $PassFile -keypass:file $PassFile -dname 'CN=ClaudeMusic' }
}
Invoke-Checked 'apksigner' { & "$BT\apksigner.bat" sign --ks $Key --ks-key-alias claudemusic --ks-pass "file:$PassFile" --out "$Stage\signed.apk" "$Stage\aligned.apk" }
Invoke-Checked 'verify' { & "$BT\apksigner.bat" verify "$Stage\signed.apk" }
Copy-Item -Force "$Stage\signed.apk" $Out
Write-Host "APK: $Out ($([math]::Round((Get-Item $Out).Length / 1MB, 1)) MB)"
