// 本地自测：mock KV 和 env.AI，验证 3 条限流 / 429 / models / 模型限制 / SSE 转换。
// 运行：node worker.test.mjs
import worker from "./src/index.js";

const kvData = new Map();
const env = {
  UPSTREAM_MODEL: "@cf/meta/llama-3.1-8b-instruct",
  PUBLIC_MODEL: "fingo-default",
  FREE_LIMIT: "3",
  FREE_QUOTA: {
    async get(k) { return kvData.has(k) ? kvData.get(k) : null; },
    async put(k, v) { kvData.set(k, v); },
  },
};

let upstreamCalls = 0;
env.AI = {
  async run(model, input) {
    upstreamCalls++;
    if (model !== "@cf/meta/llama-3.1-8b-instruct") throw new Error("上游模型不对");
    if (input.max_tokens > 1024) throw new Error("max_tokens 没封顶");
    if (input.stream) {
      return new Response('data: {"response":"你"}\n\ndata: {"response":"好"}\n\ndata: [DONE]\n\n').body;
    }
    return { response: "你好呀", usage: { total_tokens: 10 } };
  },
};

function chatReq(deviceId, model = "fingo-default") {
  return new Request("https://relay.example.com/v1/chat/completions", {
    method: "POST",
    headers: { "content-type": "application/json", "x-device-id": deviceId, "cf-connecting-ip": "1.2.3.4" },
    body: JSON.stringify({ model, stream: true, max_tokens: 99999, messages: [{ role: "user", content: "你好" }] }),
  });
}

function assert(cond, msg) {
  if (!cond) { console.error("FAIL:", msg); process.exit(1); }
  console.log("ok:", msg);
}

// models 只有默认模型
let resp = await worker.fetch(new Request("https://relay.example.com/v1/models"), env);
let data = await resp.json();
assert(resp.status === 200 && data.data.length === 1 && data.data[0].id === "fingo-default", "GET /v1/models 只返回默认模型");

// 前 3 条放行，剩余次数递减
for (const expect of ["2", "1", "0"]) {
  resp = await worker.fetch(chatReq("device-aaa"), env);
  assert(resp.status === 200, `免费条放行，剩余应为 ${expect}`);
  assert(resp.headers.get("x-free-remaining") === expect, `X-Free-Remaining = ${expect}`);
  await resp.text();
}
assert(upstreamCalls === 3, "上游被调 3 次");

// 流式已转成 OpenAI delta 格式
resp = await worker.fetch(chatReq("device-stream"), env);
let streamText = await resp.text();
assert(streamText.includes('"delta":{"content":"你"}') && streamText.includes('"delta":{"content":"好"}'), "流式转 OpenAI delta");
assert(streamText.includes("data: [DONE]"), "流式结尾 [DONE]");

// 非流式包装成 chat.completion
resp = await worker.fetch(new Request("https://relay.example.com/v1/chat/completions", {
  method: "POST",
  headers: { "content-type": "application/json", "x-device-id": "device-nonstream", "cf-connecting-ip": "1.2.3.4" },
  body: JSON.stringify({ model: "fingo-default", stream: false, messages: [{ role: "user", content: "你好" }] }),
}), env);
data = await resp.json();
assert(resp.status === 200 && data.object === "chat.completion" && data.choices[0].message.content === "你好呀", "非流式 chat.completion 格式");

// 第 4 条 429 中文提示，不调上游
resp = await worker.fetch(chatReq("device-aaa"), env);
data = await resp.json();
assert(resp.status === 429, "第 4 条返回 429");
assert(data.error.message.includes("免费体验已用完"), "429 带中文提示");
assert(resp.headers.get("x-free-remaining") === "0", "429 带剩余 0");
assert(upstreamCalls === 5, "超限不再调上游");

// 另一台设备不受影响
resp = await worker.fetch(chatReq("device-bbb"), env);
assert(resp.status === 200, "另一台设备还能聊");
await resp.text();

// 非默认模型被拒
resp = await worker.fetch(chatReq("device-ccc", "gpt-4o"), env);
assert(resp.status === 400, "非默认模型被拒");

// 缺设备标识被拒
resp = await worker.fetch(new Request("https://relay.example.com/v1/chat/completions", {
  method: "POST",
  headers: { "content-type": "application/json" },
  body: JSON.stringify({ model: "fingo-default", messages: [{ role: "user", content: "hi" }] }),
}), env);
assert(resp.status === 400, "缺 X-Device-Id 被拒");

console.log("全部通过");
