# Android 正式签名说明（v0.1.0 起）

## 现状

- Android APK 使用**自己生成的正式 keystore**签名，不再是 debug keystore。
- keystore 文件不进入 git（`.gitignore` 已忽略 `*.keystore` / `android-keystore/` 目录不在仓库里）。
- CI 通过仓库 Secrets 注入 keystore → `.github/workflows/build.yml` 的 Android job 解码 → Gradle `signingConfigs.release` 签名。

## 仓库 Secrets（Settings → Secrets and variables → Actions）

| Secret | 值 | 说明 |
| --- | --- | --- |
| `ANDROID_KEYSTORE_B64` | `base64 -w0 android-keystore/release.keystore` | keystore 文件内容（base64） |
| `ANDROID_KEYSTORE_PASSWORD` | keystore 密码 | 24 位随机 |
| `ANDROID_KEY_ALIAS` | `gongweikongxi` | keystore 里的 key alias |
| `ANDROID_KEY_PASSWORD` | key 密码（与 keystore 密码相同） | 可省略，省略时复用 `ANDROID_KEYSTORE_PASSWORD` |

## 本地 keystore 位置（不提交）

- `android-keystore/release.keystore`
- `android-keystore/password.txt`（密码；请另行备份到安全处）
- 证书指纹 SHA256：`D1:EB:57:F0:36:33:6D:EE:E0:90:75:5D:F4:47:9F:33:23:8D:35:79:C4:3B:C9:82:4E:D4:D0:7B:32:18:19:95`

## 本地构建（可选，用同一份 keystore 签 release APK）

```bash
export ANDROID_KEYSTORE_PATH="D:/CODE/gongwei-kongxi/android-keystore/release.keystore"
export ANDROID_KEYSTORE_PASSWORD="$(cat D:/CODE/gongwei-kongxi/android-keystore/password.txt)"
export ANDROID_KEY_ALIAS="gongweikongxi"
export ANDROID_KEY_PASSWORD="$ANDROID_KEYSTORE_PASSWORD"
export JAVA_HOME="C:/Program Files/Java/jdk-17.0.18"
export ANDROID_HOME="<Android SDK>"
export NDK_HOME="<Android NDK r28c>"
env -u GRADLE_OPTS -u JAVA_TOOL_OPTIONS npx tauri android build --apk --target aarch64
```

构建日志里出现 `> Task :app:validateSigningRelease` 说明 keystore 环境变量已被 Gradle 读到。

## 校验 APK 签名

```bash
# 用 Android SDK build-tools 的 apksigner
apksigner verify --print-certs app-universal-release.apk
# 或者 keytool
keytool -printcert -jarfile app-universal-release.apk
```

证书 SHA256 应与上面的指纹一致（D1:EB:57:...）。

## 体积（预计）

- 之前 debug APK 152 MB：`libgws_lib.so` 保留调试符号（.debug_str 44 MB + .debug_info 42 MB + ...）。
- release 构建后 Rust `[profile.release] strip = true` 生效，APK 预计 20 MB 左右。

## 注意事项

- **不要丢失 keystore**：换 key 后老版本无法覆盖安装/升级，用户必须卸载重装。
- 备份 `release.keystore` 与密码到安全位置（密码管理器/离线）。
- 不上架 Google Play：免费；只有上架才需要一次性 25 美元开发者注册。
- 如果 Secrets 没配置，CI 会输出 warning 并产出未签名 APK（不能直接安装）。
