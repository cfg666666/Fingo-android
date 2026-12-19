# Fingo 体验模式中转（Cloudflare Worker）

让用户打开 App 就能直接聊天：请求先到这个 Worker，Worker 用 Cloudflare
Workers AI binding（env.AI）生成回复，部署不用任何 API Key、不用设 secret。
每台设备免费 3 条，超了返回 429，App 提示填自己的 Key。
默认模型 @cf/meta/llama-3.1-8b-instruct，走账号的 Workers AI 免费额度
（每天 10,000 neurons），改模型改 wrangler.toml 的 UPSTREAM_MODEL。

## 接口
- `POST /v1/chat/completions` — OpenAI 兼容，支持 SSE 流式透传。
  请求头必须带 `X-Device-Id`（App 自动生成）。只允许默认模型
  （`PUBLIC_MODEL`，默认 `fingo-default`），`max_tokens` 封顶 1024，
  请求体 ≤64KB、消息 ≤50 条、总字数 ≤20000。
  成功响应带 `X-Free-Remaining` / `X-Free-Limit` 头。
  免费次数用完返回 429 + 中文提示 JSON。
- `GET /v1/models` — 只返回默认模型。

限流：设备维度 3 条（KV `dev:<id>`，不过期）；IP 维度每天 30 条
（KV `ip:<ip>:<日期>`，2 天过期）粗防刷。上游报错不扣次数。
注意：KV 是最终一致，极端并发可能多放一两条；设备 ID 是 App 本地生成的，
清数据/重装会换新 ID——这是体验额度的固有限制，IP 限流兜底防批量刷。

## 部署步骤（不用任何 Key）
在 `relay/` 目录下：

1. 装 wrangler 并登录 Cloudflare：
   ```bash
   npm install -g wrangler
   wrangler login
   ```
2. 建 KV 命名空间，把输出的 id 填进 `wrangler.toml` 的
   `REPLACE_WITH_YOUR_KV_NAMESPACE_ID`：
   ```bash
   wrangler kv namespace create FREE_QUOTA
   ```
3. 部署（不用设 secret）：
   ```bash
   wrangler deploy
   ```
   记下输出的地址，形如 `https://fingo-relay.<你的子域>.workers.dev`。
4. 把地址填回 App：改 `../src/core.rs` 里的常量
   `RELAY_BASE_URL` 为 `https://fingo-relay.<你的子域>.workers.dev/v1`，
   然后重新打包 App。
5. 自测（可选）：
   ```bash
   curl https://fingo-relay.<你的子域>.workers.dev/v1/models
   curl -X POST https://fingo-relay.<你的子域>.workers.dev/v1/chat/completions \
     -H 'content-type: application/json' -H 'x-device-id: test-device-1' \
     -d '{"model":"fingo-default","messages":[{"role":"user","content":"你好"}]}'
   ```
   连发 4 次，第 4 次应返回 429。

## 本地自测（不部署）
```bash
node --check src/index.js
node worker.test.mjs   # mock KV/env.AI，验证 3 条限流、429、models、SSE 转换
```

## 改额度
改 `wrangler.toml` 的 `[vars]`：`FREE_LIMIT`（每设备免费条数）、
`IP_DAILY_LIMIT`、`MAX_TOKENS_CAP`，重新 `wrangler deploy`。
App 里 UI 提示的条数在 `../src/core.rs` 的 `FREE_LIMIT`，记得同步。
