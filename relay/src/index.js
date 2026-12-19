// Fingo 默认 API 中转（Cloudflare Worker）
//
// 作用：App 打开就能聊（体验模式），上游用 Cloudflare Workers AI binding
// （env.AI），部署不用任何 API Key。每台设备（X-Device-Id）免费 3 条，
// 超限返回 429，App 提示用户填自己的 Key。
//
// 可选 var：
//   UPSTREAM_MODEL     Workers AI 模型名，默认 @cf/meta/llama-3.1-8b-instruct
// 可选 var：
//   PUBLIC_MODEL       对外模型名，默认 fingo-default（App 里填的就是这个）
//   FREE_LIMIT         每设备免费条数，默认 3
//   IP_DAILY_LIMIT     每 IP 每天上限（粗限流防刷），默认 30
//   MAX_TOKENS_CAP     单次回复 max_tokens 上限，默认 1024
// KV binding：FREE_QUOTA（计数存储）

const MAX_BODY_BYTES = 64 * 1024; // 请求体大小上限
const MAX_MESSAGES = 50;
const MAX_TOTAL_CHARS = 20000;

function jsonResponse(obj, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", ...extraHeaders },
  });
}

function errorJson(message, status, extraHeaders = {}) {
  return jsonResponse({ error: { message, type: "fingo_relay_error" } }, status, extraHeaders);
}

function intVar(env, name, fallback) {
  const n = parseInt(env[name], 10);
  return Number.isFinite(n) && n > 0 ? n : fallback;
}

function publicModel(env) {
  return (env.PUBLIC_MODEL || "fingo-default").trim();
}

function upstreamModel(env) {
  return (env.UPSTREAM_MODEL || "@cf/meta/llama-3.1-8b-instruct").trim();
}

// Workers AI 流式 SSE: data: {"response":"..."} -> OpenAI delta SSE
function convertStream(aiStream, model) {
  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  let buf = "";
  const id = "chatcmpl-" + Math.random().toString(36).slice(2, 10);
  const created = Math.floor(Date.now() / 1000);
  function chunk(content, finish) {
    return `data: ${JSON.stringify({ id, object: "chat.completion.chunk", created, model, choices: [{ index: 0, delta: content ? { content } : {}, finish_reason: finish || null }] })}\n\n`;
  }
  return aiStream.pipeThrough(new TransformStream({
    transform(bytes, controller) {
      buf += decoder.decode(bytes, { stream: true });
      let idx;
      while ((idx = buf.indexOf("\n")) >= 0) {
        const line = buf.slice(0, idx).trim();
        buf = buf.slice(idx + 1);
        if (!line.startsWith("data:")) continue;
        const data = line.slice(5).trim();
        if (!data || data === "[DONE]") continue;
        try {
          const obj = JSON.parse(data);
          const text = typeof obj.response === "string" ? obj.response : "";
          if (text) controller.enqueue(encoder.encode(chunk(text)));
        } catch { /* 忽略坏行 */ }
      }
    },
    flush(controller) {
      controller.enqueue(encoder.encode(chunk("", "stop")));
      controller.enqueue(encoder.encode("data: [DONE]\n\n"));
    },
  }));
}

async function kvGetInt(kv, key) {
  const v = await kv.get(key);
  const n = parseInt(v, 10);
  return Number.isFinite(n) && n > 0 ? n : 0;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";

    if (request.method === "OPTIONS") {
      return new Response(null, {
        status: 204,
        headers: {
          "access-control-allow-origin": "*",
          "access-control-allow-methods": "GET, POST, OPTIONS",
          "access-control-allow-headers": "content-type, authorization, x-device-id",
          "access-control-expose-headers": "x-free-remaining, x-free-limit",
        },
      });
    }

    if (path === "/" && request.method === "GET") {
      return jsonResponse({ ok: true, service: "fingo-relay" });
    }

    // 默认模型列表：只有默认模型
    if (path === "/v1/models" && request.method === "GET") {
      return jsonResponse({
        object: "list",
        data: [{ id: publicModel(env), object: "model", owned_by: "fingo" }],
      });
    }

    if (path !== "/v1/chat/completions" || request.method !== "POST") {
      return errorJson("接口不存在", 404);
    }

    // ---- 配置检查 ----
    if (!env.AI || typeof env.AI.run !== "function") {
      return errorJson("中转未配置好（缺少 Workers AI binding），请联系开发者", 500);
    }
    if (!env.FREE_QUOTA) {
      return errorJson("中转未配置好（缺少 KV 计数存储），请联系开发者", 500);
    }

    // ---- 设备标识 ----
    const deviceId = (request.headers.get("x-device-id") || "").trim();
    if (!/^[A-Za-z0-9_-]{8,128}$/.test(deviceId)) {
      return errorJson("缺少设备标识，请更新 App 后重试", 400);
    }

    // ---- 请求体大小限制 ----
    const contentLength = parseInt(request.headers.get("content-length") || "0", 10);
    if (contentLength > MAX_BODY_BYTES) {
      return errorJson("请求太大了", 413);
    }
    let payload;
    try {
      const text = await request.text();
      if (text.length > MAX_BODY_BYTES) return errorJson("请求太大了", 413);
      payload = JSON.parse(text);
    } catch {
      return errorJson("请求格式不对", 400);
    }

    // ---- 只允许默认模型 ----
    if (payload.model && payload.model !== publicModel(env)) {
      return errorJson(`体验模式只能用默认模型 ${publicModel(env)}`, 400);
    }

    // ---- 消息校验 ----
    const messages = payload.messages;
    if (!Array.isArray(messages) || messages.length === 0 || messages.length > MAX_MESSAGES) {
      return errorJson("消息格式不对", 400);
    }
    let totalChars = 0;
    for (const m of messages) {
      if (!m || typeof m.role !== "string" || typeof m.content !== "string") {
        return errorJson("消息格式不对", 400);
      }
      totalChars += m.content.length;
    }
    if (totalChars > MAX_TOTAL_CHARS) {
      return errorJson("对话太长了，开个新会话再聊吧", 413);
    }

    // ---- 限流计数（设备 3 条 + IP 每日粗限流）----
    // 先占额再转发，防止并发绕过；上游失败时回滚。
    // 注意 KV 是最终一致，极端并发下可能多放一两条，体验额度可接受。
    const freeLimit = intVar(env, "FREE_LIMIT", 3);
    const ipDailyLimit = intVar(env, "IP_DAILY_LIMIT", 30);
    const deviceKey = `dev:${deviceId}`;
    const ip = request.headers.get("cf-connecting-ip") || "unknown";
    const today = new Date().toISOString().slice(0, 10);
    const ipKey = `ip:${ip}:${today}`;

    const deviceUsed = await kvGetInt(env.FREE_QUOTA, deviceKey);
    if (deviceUsed >= freeLimit) {
      return errorJson(
        "免费体验已用完，去设置里填你自己的 API 就能继续聊",
        429,
        { "x-free-remaining": "0", "x-free-limit": String(freeLimit) },
      );
    }
    const ipUsed = await kvGetInt(env.FREE_QUOTA, ipKey);
    if (ipUsed >= ipDailyLimit) {
      return errorJson(
        "今天这个网络的免费体验次数太多了，明天再来或填你自己的 API",
        429,
        { "x-free-remaining": String(Math.max(0, freeLimit - deviceUsed)), "x-free-limit": String(freeLimit) },
      );
    }

    await env.FREE_QUOTA.put(deviceKey, String(deviceUsed + 1));
    await env.FREE_QUOTA.put(ipKey, String(ipUsed + 1), { expirationTtl: 2 * 24 * 3600 });
    const remaining = Math.max(0, freeLimit - deviceUsed - 1);

    // ---- 调用 Workers AI ----
    const maxTokensCap = intVar(env, "MAX_TOKENS_CAP", 1024);
    const requested = parseInt(payload.max_tokens, 10);
    const stream = payload.stream === true;
    const aiInput = {
      messages,
      stream,
      max_tokens: Number.isFinite(requested) && requested > 0
        ? Math.min(requested, maxTokensCap)
        : maxTokensCap,
    };
    if (typeof payload.temperature === "number") {
      aiInput.temperature = Math.min(Math.max(payload.temperature, 0), 2);
    }

    let aiResult;
    try {
      aiResult = await env.AI.run(upstreamModel(env), aiInput);
    } catch (e) {
      await rollback(env, deviceKey, deviceUsed, ipKey, ipUsed);
      return errorJson(`上游接口报错: ${String(e && e.message || e).slice(0, 300)}`, 502, {
        "x-free-remaining": String(freeLimit - deviceUsed),
        "x-free-limit": String(freeLimit),
      });
    }

    const headers = {
      "x-free-remaining": String(remaining),
      "x-free-limit": String(freeLimit),
      "access-control-expose-headers": "x-free-remaining, x-free-limit",
    };
    if (stream) {
      return new Response(convertStream(aiResult, publicModel(env)), {
        status: 200,
        headers: { "content-type": "text/event-stream; charset=utf-8", ...headers },
      });
    }
    const content = typeof aiResult?.response === "string" ? aiResult.response : "";
    return jsonResponse({
      id: "chatcmpl-" + Math.random().toString(36).slice(2, 10),
      object: "chat.completion",
      created: Math.floor(Date.now() / 1000),
      model: publicModel(env),
      choices: [{ index: 0, message: { role: "assistant", content }, finish_reason: "stop" }],
      usage: aiResult?.usage || null,
    }, 200, headers);
  },
};

async function rollback(env, deviceKey, deviceUsed, ipKey, ipUsed) {
  try {
    await env.FREE_QUOTA.put(deviceKey, String(deviceUsed));
    await env.FREE_QUOTA.put(ipKey, String(ipUsed), { expirationTtl: 2 * 24 * 3600 });
  } catch {
    // 回滚失败不影响主流程
  }
}
