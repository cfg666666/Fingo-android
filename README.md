# Fingo 安卓版

纯 Rust 极简聊天 App（Dioxus 0.7，前后端都是 Rust，没有 Web 前端代码）。
布局照搬 ChatGPT 手机 App：纯黑白灰，左上汉堡 + Fingo 胶囊，底部大圆角胶囊输入框，左侧抽屉。

## 功能（就这些）
- 聊天，SSE 流式输出（流式光标、等待三点、消息入场动画、输入框随行数长高）
- 体验模式（默认）：打开就能聊，走自建 Cloudflare Worker 中转（`relay/`），
  每台设备免费 3 条，超了弹提示引导填自己的 API；剩余次数显示在输入框上方。
  设备 ID 首次打开生成并持久化，请求带 `X-Device-Id`
- 顶部模型选择器：Fingo 胶囊旁显示当前模型 + 向下箭头，点开下拉切换并保存；
  体验模式只有默认模型，自有 API 模式显示已拉取的模型列表
- 自己的 API：Base URL / API Key / 模型（OpenAI 兼容接口），设置页可改；填好地址和 Key 点「获取模型」自动拉 GET /models 列表点选（已存 Key 时打开设置自动拉一次），拉不到可手填兜底
- 多会话本地保存：右上角新会话图标（ChatGPT 同款 compose 图标）新建，侧栏列表点条目切换、每条右侧垃圾桶删除，标题取首条消息；抽屉里也可清空当前对话
- 外观设置：强调色预设色块自选（默认白色，用于发送按钮/光标/小圆点）、深色/浅色/跟随系统，本地持久化
- 语音识别入口：输入框麦克风按钮 + RECORD_AUDIO 权限；安卓 JNI 调系统 SpeechRecognizer（检查可用性/申请权限/启动聆听已落地，识别结果回调需 Java 辅助类实现 RecognitionListener，未真机验证，见 src/voice.rs 注释）
- 配置和对话保存在本机 JSON，不上传

## 结构
- `relay/` — 体验模式中转 Worker（限流 3 条/设备、SSE 透传），部署步骤见 `relay/README.md`
- `src/main.rs` — Dioxus UI
- `src/voice.rs` — 语音识别接口层（安卓 JNI）
- `src/core.rs` — 配置/对话存储、SSE 流式请求（reqwest）
- `Dioxus.toml` — 应用与安卓打包配置（含 INTERNET、RECORD_AUDIO 权限）
- `preview.png` — 手机尺寸高保真静态预览图（按真实配色/布局绘制，非真机截图）

## 验证状态
- ✅ `cargo check --no-default-features` 通过（UI+核心逻辑全编译）
- ✅ `cargo test --no-default-features` 6 个单元测试通过（URL 拼接、模型列表解析、多会话增删切换、SSE 解析、体验模式默认值/设备 ID、错误信息解析）
- ✅ 中转 Worker 本地自测通过（`cd relay && node worker.test.mjs`：3 条放行、第 4 条 429、models、模型限制），已部署到 https://fingo-relay.djl2006111.workers.dev
- ⚠️ 桌面 feature 在云端 Linux 因缺 GTK/WebKit 系统库没验；不影响安卓构建
- ✅ 已出 APK（约 5.8MB，仅 arm64-v8a，debug 签名，见 GitHub Release）；未真机测试，真机效果、安卓数据目录（当前用工作目录相对路径）需首次真机验证；语音识别文字回填未通

## 体验模式中转部署（发布前做一次）
按 `relay/README.md` 部署 Worker（wrangler 登录 → 建 KV → deploy，不用 Key），
然后把 Worker 地址填进 `src/core.rs` 的 `RELAY_BASE_URL` 常量再打包。
不部署的话体验模式连不上，但「自己的 API」模式不受影响。

## 在 Windows 上出 APK
1. 装 Rust：https://rustup.rs
2. 装 Dioxus CLI：`cargo install dioxus-cli`
3. 装 Android Studio，SDK Manager 里装 Android SDK + NDK，设好 `ANDROID_HOME` / `NDK_HOME`
4. 加安卓 target：`rustup target add aarch64-linux-android`
5. 手机开 USB 调试连电脑，在本目录跑：`dx serve --platform android`（调试）
   或打包：`dx bundle --platform android --release`

桌面预览（可选）：`dx serve --platform desktop`
